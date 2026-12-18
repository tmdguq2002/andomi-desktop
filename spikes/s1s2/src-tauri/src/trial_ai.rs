//! Session-only personal key. Each confirmed request carries one message.
use crate::trial::authorize;
use serde_json::{json, Value};
use std::{io::Read, sync::Mutex, time::Duration};
use tauri::{Manager, State, WebviewWindow};
use zeroize::Zeroizing;

const ENDPOINT: &str = "https://api.exaone.ai/v1/chat/completions";
const PROMPT: &str = "연결 확인용입니다. 안녕하세요 라고만 답하세요.";
const MAX_REPLY: usize = 65_536;
type Reply = Result<&'static str, &'static str>;
type Chat = Result<String, &'static str>;

#[derive(Default)]
struct Session {
    key: Option<Zeroizing<String>>,
    generation: u64,
    busy: bool,
}

#[derive(Default)]
pub struct AiState(Mutex<Session>);

impl AiState {
    pub fn has_key(&self) -> bool {
        self.0.lock().is_ok_and(|session| session.key.is_some())
    }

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

    fn finish(&self, generation: u64, reply: Chat) -> Chat {
        let mut session = self.0.lock().map_err(|_| "storage_error")?;
        session.busy = false;
        if generation != session.generation {
            return Err("cancelled");
        }
        if let (Some(key), Ok(answer)) = (&session.key, &reply) {
            if answer.contains(key.as_str()) {
                return Err("invalid_response");
            }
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
    let result = state.save(key)?;
    crate::docs_helper::key_changed(win.app_handle());
    Ok(result)
}

#[tauri::command]
pub async fn exaone_key_delete(win: WebviewWindow) -> Reply {
    authorize(&win)?;
    crate::trial::lock_session(win.app_handle());
    Ok("none")
}

#[tauri::command]
pub async fn exaone_open_guide(win: WebviewWindow) -> Reply {
    authorize(&win)?;
    #[cfg(windows)]
    {
        use std::ptr::null;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                operation: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show: i32,
            ) -> *mut std::ffi::c_void;
        }
        let open: Vec<u16> = "open\0".encode_utf16().collect();
        let url: Vec<u16> = "https://docs.exaone.ai/ko/docs/overview\0"
            .encode_utf16()
            .collect();
        // SAFETY: static HTTPS destination, valid NUL-terminated UTF-16 pointers,
        // no parameters, no user-supplied paths or shell command line.
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                open.as_ptr(),
                url.as_ptr(),
                null(),
                null(),
                1,
            )
        };
        if rc as isize > 32 {
            return Ok("ok");
        }
    }
    Err("connection")
}

#[derive(Clone, Copy)]
struct Limits {
    chars: usize,
    tokens: u32,
    bytes: usize,
    seconds: u64,
}
const CHAT: Limits = Limits {
    chars: 2000,
    tokens: 2048,
    bytes: MAX_REPLY,
    seconds: 45,
};
const DOCUMENT: Limits = Limits {
    chars: 6000,
    tokens: 4096,
    bytes: 128 * 1024,
    seconds: 90,
};

#[cfg(test)]
fn payload(message: &str) -> Value {
    request_payload(message, CHAT)
}
fn request_payload(message: &str, limits: Limits) -> Value {
    json!({
        "model":"k-exaone", "stream":false, "reasoning_effort":"low", "max_tokens":limits.tokens,
        "messages":[{"role":"user","content":message}]
    })
}

#[cfg(test)]
fn check(code: u16, body: impl Read) -> Chat {
    check_reply(code, body, CHAT)
}
fn check_reply(code: u16, body: impl Read, limits: Limits) -> Chat {
    match code {
        200 => (),
        401 | 403 => return Err("authentication"),
        429 => return Err("rate_limit"),
        _ => return Err("connection"),
    }
    let mut bytes = Vec::new();
    body.take((limits.bytes + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "connection")?;
    if bytes.len() > limits.bytes {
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
    {
        return Err("invalid_response");
    }
    msg["content"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or("invalid_response")
}

#[cfg(test)]
fn validate(message: &str, key: &str) -> Result<(), &'static str> {
    validate_input(message, key, CHAT)
}
fn validate_input(message: &str, key: &str, limits: Limits) -> Result<(), &'static str> {
    if message.trim().is_empty()
        || message.chars().count() > limits.chars
        || message.contains(key)
        || message.contains('\0')
    {
        return Err("invalid_input");
    }
    Ok(())
}

fn probe(
    ai: &AiState,
    generation: u64,
    message: &str,
    limits: Limits,
    active: impl Fn() -> bool,
) -> Chat {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(limits.seconds))
        .build()
        .map_err(|_| "connection")?;
    let request = {
        let session = ai.0.lock().map_err(|_| "storage_error")?;
        if generation != session.generation {
            return Err("cancelled");
        }
        let key = session.key.as_ref().ok_or("invalid_key")?;
        validate_input(message, key, limits)?;
        client
            .post(ENDPOINT)
            .json(&request_payload(message, limits))
            .bearer_auth(key.as_str())
    };
    if !active() {
        return Err("cancelled");
    }
    let response = request.send().map_err(|_| "connection")?;
    check_reply(response.status().as_u16(), response, limits)
}

async fn send(
    win: WebviewWindow,
    state: State<'_, AiState>,
    confirmed: bool,
    message: String,
) -> Chat {
    authorize(&win)?;
    transmit(
        win.app_handle().clone(),
        &state,
        confirmed,
        message,
        CHAT,
        || true,
    )
    .await
}

pub(crate) async fn document(
    handle: tauri::AppHandle,
    message: String,
    active: impl Fn() -> bool + Send + 'static,
) -> Chat {
    let state = handle.state::<AiState>();
    transmit(handle.clone(), &state, true, message, DOCUMENT, active).await
}

async fn transmit(
    handle: tauri::AppHandle,
    state: &AiState,
    confirmed: bool,
    message: String,
    limits: Limits,
    active: impl Fn() -> bool + Send + 'static,
) -> Chat {
    let generation = state.begin(confirmed)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        probe(
            &handle.state::<AiState>(),
            generation,
            &message,
            limits,
            active,
        )
    })
    .await
    .unwrap_or(Err("connection"));
    state.finish(generation, result)
}

#[tauri::command]
pub async fn exaone_chat(
    win: WebviewWindow,
    state: State<'_, AiState>,
    message: String,
    confirmed: bool,
) -> Chat {
    send(win, state, confirmed, message).await
}

#[tauri::command]
pub async fn exaone_test(win: WebviewWindow, state: State<'_, AiState>, confirmed: bool) -> Reply {
    match send(win, state, confirmed, PROMPT.to_owned())
        .await?
        .as_str()
    {
        "안녕하세요" | "안녕하세요." | "안녕하세요!" => Ok("ok"),
        _ => Err("invalid_response"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_limits_are_separate() {
        let message = "가".repeat(6000);
        assert!(validate_input(&message, "key", DOCUMENT).is_ok());
        assert_eq!(
            validate_input(&(message.clone() + "가"), "key", DOCUMENT),
            Err("invalid_input")
        );
        assert_eq!(validate_input(&message, "key", CHAT), Err("invalid_input"));
        assert_eq!(request_payload(&message, DOCUMENT)["max_tokens"], 4096);
        assert_eq!(DOCUMENT.seconds, 90);
        assert_eq!(DOCUMENT.bytes, 131072);
    }

    #[test]
    fn only_the_confirmed_question_is_sent() {
        let key = "mock-key-736";
        for bad in [" ", "a\0b", "질문 mock-key-736 입니다", &"가".repeat(2001)] {
            assert_eq!(validate(bad, key), Err("invalid_input"));
        }
        assert!(validate(&"가".repeat(2000), key).is_ok());
        let question = "  예시 질문\n두 번째 줄  ";
        assert_eq!(
            payload(question),
            json!({
                "model":"k-exaone", "stream":false, "reasoning_effort":"low", "max_tokens":2048,
                "messages":[{"role":"user","content":question}]
            })
        );
        let state = AiState::default();
        assert!(!state.has_key());
        state.save(key.into()).unwrap();
        assert!(state.has_key());
        let ticket = state.begin(true).unwrap();
        assert_eq!(
            state.finish(ticket, Ok(format!("key={key}"))),
            Err("invalid_response")
        );
        let ticket = state.begin(true).unwrap();
        state.save("new-key".into()).unwrap();
        assert_eq!(state.finish(ticket, Ok("old".into())), Err("cancelled"));
    }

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
        assert_eq!(state.finish(ticket, Ok("ok".into())), Err("cancelled"));
        assert_eq!(state.begin(true), Err("invalid_key"));
        assert_eq!(
            payload(PROMPT)["messages"],
            json!([{"role":"user","content":PROMPT}])
        );
    }

    #[test]
    fn limited_replies() {
        let mut response = json!({"model":"k-exaone","choices":[{"finish_reason":"stop",
            "message":{"role":"assistant","content":"\n안녕하세요"}}]});
        assert_eq!(
            check(200, response.to_string().as_bytes()),
            Ok("안녕하세요".into())
        );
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
