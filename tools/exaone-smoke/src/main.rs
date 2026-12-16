use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::process::{Command, ExitCode, Stdio};

const URL: &str = "https://api.exaone.ai/v1/chat/completions";
const PROMPT: &str =
    "가상 회의가 오후 3시에 시작합니다. 30분 전 알림 시각만 HH:MM 형식으로 답하세요.";
const MODEL: &str = "k-exaone";
const MAX_BODY: usize = 65536;

#[derive(Debug, PartialEq)]
enum Error {
    Arguments,
    Key,
    Connection,
    Timeout,
    Authentication,
    RateLimit,
    Http(u16),
    InvalidResponse,
}

fn request() -> String {
    json!({
        "model":MODEL, "stream":false, "reasoning_effort":"low", "max_tokens":512,
        "messages":[{"role":"user","content":PROMPT}]
    })
    .to_string()
}

fn check(status: u16, body: &[u8]) -> Result<(), Error> {
    match status {
        200 => (),
        401 | 403 => return Err(Error::Authentication),
        429 => return Err(Error::RateLimit),
        status => return Err(Error::Http(status)),
    }
    if body.len() > MAX_BODY {
        return Err(Error::InvalidResponse);
    }
    let data: Value = serde_json::from_slice(body).map_err(|_| Error::InvalidResponse)?;
    let choice = &data["choices"][0];
    let msg = &choice["message"];
    if data["model"] != MODEL
        || !data["error"].is_null()
        || data["choices"].as_array().map(Vec::len) != Some(1)
        || choice["finish_reason"] != "stop"
        || msg["role"] != "assistant"
        || !msg["function_call"].is_null()
        || !(msg["tool_calls"].is_null() || msg["tool_calls"].as_array().is_some_and(Vec::is_empty))
        || msg["content"].as_str().map(str::trim) != Some("14:30")
    {
        return Err(Error::InvalidResponse);
    }
    Ok(())
}

type Reply = Result<(u16, Vec<u8>), Error>;

fn send(key: &str, body: &str) -> Reply {
    // Only the public, fixed JSON is in argv. No curlrc, proxy or inherited credentials.
    let mut child = Command::new("/usr/bin/curl")
        .env_clear()
        .args([
            "-q",
            "--silent",
            "--proto",
            "=https",
            "--max-redirs",
            "0",
            "--retry",
            "0",
            "--connect-timeout",
            "10",
            "--max-time",
            "45",
            "--max-filesize",
            &MAX_BODY.to_string(),
            "--header",
            "@-",
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            body,
            "--write-out",
            "%{http_code}",
            URL,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Error::Connection)?;
    let written = writeln!(child.stdin.take().unwrap(), "Authorization: Bearer {key}");
    // Keep a hard cap even if curl cannot predict the response size.
    let mut output = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take((MAX_BODY + 4) as u64)
        .read_to_end(&mut output);
    let status = child.wait().map_err(|_| Error::Connection)?;
    if output.len() > MAX_BODY + 3 || status.code() == Some(63) {
        return Err(Error::InvalidResponse);
    }
    if status.code() == Some(28) {
        return Err(Error::Timeout);
    }
    if written.is_err() || read.is_err() || !status.success() || output.len() < 3 {
        return Err(Error::Connection);
    }
    let code = output.split_off(output.len() - 3);
    let http = std::str::from_utf8(&code)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(Error::Connection)?;
    Ok((http, output))
}

fn run(
    args: &[std::ffi::OsString],
    input: impl Read,
    pipe: bool,
    transport: impl FnOnce(&str, &str) -> Reply,
) -> Result<&'static str, Error> {
    match args {
        [] => {
            println!("POST {URL}\n{PROMPT}");
            return Ok("Preview (no request)");
        }
        [arg] if arg == "--live" => (),
        _ => return Err(Error::Arguments),
    }
    if !pipe {
        return Err(Error::Key);
    }
    let mut line = String::new();
    input
        .take(4099)
        .read_to_string(&mut line)
        .map_err(|_| Error::Key)?;
    let key = line
        .strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(&line);
    if key.is_empty()
        || key.len() > 4096
        || key == "PENDING_USER_INPUT"
        || !key.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(Error::Key);
    }
    let (status, body) = transport(key, &request())?;
    check(status, &body)?;
    Ok("PASS (HTTP 200, k-exaone, expected time matched)")
}

#[cfg(target_os = "linux")]
fn stdin_pipe() -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata("/proc/self/fd/0").is_ok_and(|m| m.file_type().is_fifo())
}

#[cfg(not(target_os = "linux"))]
fn stdin_pipe() -> bool {
    false
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match run(&args, io::stdin().lock(), stdin_pipe(), send) {
        Ok(result) => {
            println!("{result}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error:?}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn success() -> Value {
        json!({"model":MODEL,"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"\n14:30 ","reasoning_content":"ignored"}}]})
    }

    #[test]
    fn consent_and_pipe_required() {
        let never = |_: &str, _: &str| -> Reply { panic!("no request allowed") };
        assert!(run(&[], io::empty(), false, never).is_ok());
        for args in [
            vec!["--cancel".into()],
            vec!["--live".into(), "extra".into()],
        ] {
            assert_eq!(
                run(&args, &b"dummy"[..], true, never),
                Err(Error::Arguments)
            );
        }
        for key in ["", " ", "PENDING_USER_INPUT\n", "a\r\nb", "a\0", "a\nb\n"] {
            assert_eq!(
                run(&["--live".into()], key.as_bytes(), true, never),
                Err(Error::Key)
            );
        }
        assert_eq!(
            run(&["--live".into()], &b"dummy"[..], false, never),
            Err(Error::Key)
        );
    }

    #[test]
    fn fixed_request_and_normal_response() {
        run(&["--live".into()],&b"dummy\r\n"[..],true,|key,body|{
            assert_eq!(key,"dummy");
            assert_eq!(serde_json::from_str::<Value>(body).unwrap(),json!({
                "messages":[{"role":"user","content":"가상 회의가 오후 3시에 시작합니다. 30분 전 알림 시각만 HH:MM 형식으로 답하세요."}],
                "model":"k-exaone","stream":false,"reasoning_effort":"low","max_tokens":512
            }));
            Ok((200,success().to_string().into_bytes()))
        }).unwrap();
    }

    #[test]
    fn failures_are_classified() {
        for (status, error) in [
            (401, Error::Authentication),
            (403, Error::Authentication),
            (429, Error::RateLimit),
            (307, Error::Http(307)),
            (500, Error::Http(500)),
        ] {
            assert_eq!(check(status, b"ignored"), Err(error));
        }
        for err in [Error::Connection, Error::Timeout] {
            let actual = run(&["--live".into()], &b"dummy"[..], true, |_, _| {
                Err(if err == Error::Timeout {
                    Error::Timeout
                } else {
                    Error::Connection
                })
            });
            assert_eq!(actual, Err(err));
        }
    }

    #[test]
    fn invalid_or_tool_response_rejected() {
        for (path, value) in [
            ("/model", json!("wrong")),
            ("/choices/0/finish_reason", json!("length")),
            ("/choices/0/message/content", json!("14:31")),
        ] {
            let mut data = success();
            *data.pointer_mut(path).unwrap() = value;
            assert_eq!(
                check(200, data.to_string().as_bytes()),
                Err(Error::InvalidResponse)
            );
        }
        for field in ["tool_calls", "function_call"] {
            let mut data = success();
            data["choices"][0]["message"][field] = json!([{}]);
            assert_eq!(
                check(200, data.to_string().as_bytes()),
                Err(Error::InvalidResponse)
            );
        }
        assert_eq!(check(200, b"{"), Err(Error::InvalidResponse));
        assert_eq!(
            check(200, &vec![0; MAX_BODY + 1]),
            Err(Error::InvalidResponse)
        );
    }
}
