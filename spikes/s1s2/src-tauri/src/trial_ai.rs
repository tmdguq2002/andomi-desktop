//! Session-only personal key and one explicitly confirmed, fixed connection test.
use crate::trial::authorize;
use serde_json::{json, Value};
use std::{io::Read, sync::Mutex, time::Duration};
use tauri::{State, WebviewWindow};
use zeroize::Zeroizing;

const ENDPOINT: &str = "https://api.exaone.ai/v1/chat/completions";
const PROMPT: &str = "연결 확인용입니다. 안녕하세요 라고만 답하세요.";
const MAX_REPLY: usize = 65_536;
type Reply = Result<&'static str, &'static str>;

#[derive(Default)]
struct Session {
    key: Option<Zeroizing<String>>,
    generation: u64,
    busy: bool,
}

#[derive(Default)]
pub struct AiState(Mutex<Session>);

impl AiState {
    pub fn clear(&self) {
        let mut session = self.0.lock().unwrap_or_else(|e| e.into_inner());
        session.key = None;
        session.generation = session.generation.wrapping_add(1);
    }

    fn save(&self, input: String) -> Reply {
        let input = Zeroizing::new(input);
        let key = input.trim();
        if !(1..=1024).contains(&key.len())
            || key == "PENDING_USER_INPUT"
            || !key.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err("invalid_key");
        }
        let mut session = self.0.lock().map_err(|_| "storage_error")?;
        session.key = Some(Zeroizing::new(key.to_owned()));
        session.generation = session.generation.wrapping_add(1);
        Ok("session")
    }

    fn begin(&self, confirmed: bool) -> Result<u64, &'static str> {
        if !confirmed {
            return Err("cancelled");
        }
        let mut session = self.0.lock().map_err(|_| "storage_error")?;
        if session.busy {
            return Err("busy");
        }
        if session.key.is_none() {
            return Err("invalid_key");
        }
        session.busy = true;
        Ok(session.generation)
    }

    fn finish(&self, generation: u64, reply: Reply) -> Reply {
        let mut session = self.0.lock().map_err(|_| "storage_error")?;
        session.busy = false;
        if generation != session.generation {
            return Err("cancelled");
        }
        reply
    }
}

#[tauri::command]
pub async fn exaone_key_status(win: WebviewWindow, state: State<'_, AiState>) -> Reply {
    authorize(&win)?;
    let session = state.0.lock().map_err(|_| "storage_error")?;
    Ok(if session.key.is_some() {
        "session"
    } else {
        "none"
    })
}

#[tauri::command]
pub async fn exaone_key_save(win: WebviewWindow, state: State<'_, AiState>, key: String) -> Reply {
    authorize(&win)?;
    state.save(key)
}

#[tauri::command]
pub async fn exaone_key_delete(win: WebviewWindow, state: State<'_, AiState>) -> Reply {
    authorize(&win)?;
    state.clear();
    Ok("none")
}

fn payload() -> Value {
    json!({
        "model":"k-exaone", "stream":false, "reasoning_effort":"low", "max_tokens":512,
        "messages":[{"role":"user","content":PROMPT}]
    })
}

fn check(code: u16, body: impl Read) -> Reply {
    match code {
        200 => (),
        401 | 403 => return Err("authentication"),
        429 => return Err("rate_limit"),
        _ => return Err("connection"),
    }
    let mut bytes = Vec::new();
    body.take((MAX_REPLY + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "connection")?;
    if bytes.len() > MAX_REPLY {
        return Err("invalid_response");
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid_response")?;
    let choice = &data["choices"][0];
    let msg = &choice["message"];
    if data["model"] != "k-exaone"
        || !data["error"].is_null()
        || data["choices"].as_array().map(Vec::len) != Some(1)
        || choice["finish_reason"] != "stop"
        || msg["role"] != "assistant"
        || !msg["function_call"].is_null()
        || !(msg["tool_calls"].is_null() || msg["tool_calls"].as_array().is_some_and(Vec::is_empty))
        || !matches!(
            msg["content"].as_str().map(str::trim),
            Some("안녕하세요" | "안녕하세요." | "안녕하세요!")
        )
    {
        return Err("invalid_response");
    }
    Ok("ok")
}

fn probe(ai: &AiState, generation: u64) -> Reply {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|_| "connection")?;
    let request = client.post(ENDPOINT).json(&payload());
    let request = {
        let session = ai.0.lock().map_err(|_| "storage_error")?;
        if generation != session.generation {
            return Err("cancelled");
        }
        let key = session.key.as_ref().ok_or("invalid_key")?;
        request.bearer_auth(key.as_str())
    };
    let response = request.send().map_err(|_| "connection")?;
    check(response.status().as_u16(), response)
}

#[tauri::command]
pub async fn exaone_test(win: WebviewWindow, state: State<'_, AiState>, confirmed: bool) -> Reply {
    use tauri::Manager;
    authorize(&win)?;
    let generation = state.begin(confirmed)?;
    let handle = win.app_handle().clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || probe(&handle.state::<AiState>(), generation))
            .await
            .unwrap_or(Err("connection"));
    state.finish(generation, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_session_and_confirmation() {
        let state = AiState::default();
        assert_eq!(state.begin(true), Err("invalid_key"));
        for bad in ["", " ", "PENDING_USER_INPUT", "a\nb", &"a".repeat(1025)] {
            assert_eq!(state.save(bad.to_owned()), Err("invalid_key"));
        }
        assert_eq!(state.save(" dummy ".into()), Ok("session"));
        assert_eq!(state.begin(false), Err("cancelled"));
        let ticket = state.begin(true).unwrap();
        assert_eq!(state.begin(true), Err("busy"));
        state.clear();
        assert_eq!(state.finish(ticket, Ok("ok")), Err("cancelled"));
        assert_eq!(state.begin(true), Err("invalid_key"));
        assert_eq!(
            payload()["messages"],
            json!([{"role":"user","content":PROMPT}])
        );
    }

    #[test]
    fn limited_replies() {
        let mut response = json!({"model":"k-exaone","choices":[{"finish_reason":"stop",
            "message":{"role":"assistant","content":"\n안녕하세요"}}]});
        assert_eq!(check(200, response.to_string().as_bytes()), Ok("ok"));
        response["choices"][0]["message"]["tool_calls"] = json!([{}]);
        assert_eq!(
            check(200, response.to_string().as_bytes()),
            Err("invalid_response")
        );
        assert_eq!(
            check(200, &vec![0; MAX_REPLY + 1][..]),
            Err("invalid_response")
        );
        for (status, err) in [
            (401, "authentication"),
            (403, "authentication"),
            (429, "rate_limit"),
            (302, "connection"),
            (500, "connection"),
        ] {
            assert_eq!(check(status, b"sensitive".as_slice()), Err(err));
        }
    }
}
