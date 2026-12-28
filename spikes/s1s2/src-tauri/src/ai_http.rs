//! Fixed IPC errors. Never format transport errors, URLs or response bodies into logs.
use reqwest::blocking::{Client, Response};
use serde_json::Value;
use std::{
    io::{Read, Write},
    time::Duration,
};

pub fn builder(idle: Duration) -> reqwest::blocking::ClientBuilder {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(10))
        // Blocking reqwest applies this separately to headers and each Read.
        .timeout(idle)
}

pub fn send(request: reqwest::blocking::RequestBuilder) -> Result<Response, &'static str> {
    let started = std::time::Instant::now();
    request.send().map_err(|e| {
        if e.is_timeout() {
            timing(
                if e.is_connect() {
                    "connect_timeout"
                } else {
                    "headers_timeout"
                },
                started,
            );
        }
        transport(e)
    })
}

fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let header = |name: &str| headers.get(name)?.to_str().ok()?.trim().parse::<u64>().ok();
    header("retry-after-ms")
        .map(Duration::from_millis)
        .or_else(|| header("retry-after").map(Duration::from_secs))
        .or_else(|| {
            let date = headers.get("retry-after")?.to_str().ok()?;
            let until = jiff::fmt::rfc2822::parse(date).ok()?.timestamp();
            let seconds = until.as_second() - jiff::Timestamp::now().as_second();
            Some(Duration::from_secs(seconds.max(0) as u64))
        })
}

fn delay(server: Option<Duration>, attempt: u32) -> Duration {
    server
        .unwrap_or_default()
        // A repeated short Retry-After must not reset exponential backoff.
        .max(Duration::from_secs(2 << attempt))
}

pub enum Retry {
    Automatic(u64),
    Cooldown(Duration),
}

// Retry only HTTP rejections, never replay a started response stream.
pub fn limited(
    request: reqwest::blocking::RequestBuilder,
    provider: crate::trial_ai::Provider,
    stage: &'static str,
    active: impl Fn() -> bool,
    progress: &dyn Fn(Retry),
) -> Result<Response, &'static str> {
    use crate::trial_ai::Provider;
    let mut remaining = Duration::from_secs(15);
    let name = serde_json::to_value(provider).unwrap_or_default();
    let name = name.as_str().unwrap_or("-");
    for attempt in 0..=2 {
        if !active() {
            return Err("cancelled");
        }
        if stage != "verify" {
            provider.check_login()?;
        }
        let result = send(request.try_clone().ok_or("invalid_input")?);
        let r = match result {
            Ok(r) => r,
            Err(e) => {
                append_log(format_args!(
                    "provider={name} stage={stage} status=0 code={e} request_id=-"
                ));
                return Err(e);
            }
        };
        let h = r.headers();
        let number = |key: &str| {
            h.get(key)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
        };
        let day = number("x-day-rate-limit-remaining");
        let field = |key: &str| number(key).map_or_else(|| "-".to_owned(), |n| n.to_string());
        append_log(format_args!(
            "provider={name} stage={stage} status={} request_id={} retry-after={} retry-after-ms={} day_remaining={} day_limit={} minute_remaining={} minute_limit={} second_remaining={} second_limit={}",
            r.status().as_u16(),
            safe_field(&request_id(&r)),
            field("retry-after"),
            field("retry-after-ms"),
            field("x-day-rate-limit-remaining"),
            field("x-day-rate-limit"),
            field("x-minute-rate-limit-remaining"),
            field("x-minute-rate-limit"),
            field("x-second-rate-limit-remaining"),
            field("x-second-rate-limit"),
        ));
        if r.status().as_u16() != 429 {
            return Ok(r);
        }
        let server = retry_after(h);
        let wait = delay(server, attempt);
        let code = error_body(r);
        let quota = match provider {
            Provider::Exaone if day == Some(0) => Some("exaone_day_limit"),
            Provider::Chatgpt if code == "subscription_sharing_usage_limit_exceeded" => {
                Some("gpt_limit")
            }
            Provider::Openai if code == "insufficient_quota" => Some("openai_quota"),
            _ => None,
        };
        if quota.is_some() || attempt == 2 || wait > remaining {
            if let Some(duration) = server {
                progress(Retry::Cooldown(duration));
            }
            if let Some(error) = quota {
                return Err(error);
            }
            if provider != Provider::Chatgpt
                && matches!(
                    code.as_str(),
                    "server_overloaded"
                        | "overloaded_error"
                        | "subscription_sharing_usage_unavailable"
                        | "subscription_sharing_user_unavailable"
                )
            {
                return Err("ai_unavailable");
            }
            return Err(match provider {
                Provider::Chatgpt => "gpt_busy",
                Provider::Exaone => "exaone_limit",
                Provider::Openai => "openai_limit",
                Provider::Gemini => "gemini_limit",
                Provider::Claude => "claude_limit",
            });
        }
        remaining -= wait;
        progress(Retry::Automatic(wait.as_millis() as u64));
        let start = std::time::Instant::now();
        while let Some(left) = wait.checked_sub(start.elapsed()) {
            if !active() {
                return Err("cancelled");
            }
            std::thread::sleep(left.min(Duration::from_millis(100)));
        }
        progress(Retry::Automatic(0));
    }
    unreachable!()
}

pub fn transport(e: reqwest::Error) -> &'static str {
    let code = if e.is_timeout() {
        "ai_timeout"
    } else {
        "connection"
    };
    // No HTTP response was received.
    log(0, code, "");
    code
}
pub fn interrupted(e: std::io::Error) -> &'static str {
    if e.kind() == std::io::ErrorKind::TimedOut
        || e.get_ref()
            .and_then(|e| e.downcast_ref::<reqwest::Error>())
            .is_some_and(reqwest::Error::is_timeout)
    {
        "ai_timeout"
    } else {
        "stream_interrupted"
    }
}
pub fn status_error(status: u16) -> &'static str {
    match status {
        407 => "proxy_auth",
        408 | 504 => "ai_timeout",
        500..=599 => "ai_unavailable",
        300..=399 => "ai_redirect",
        _ => "ai_rejected",
    }
}

pub fn request_id(r: &Response) -> String {
    ["x-request-id", "request-id"]
        .iter()
        .find_map(|k| r.headers().get(*k)?.to_str().ok())
        .unwrap_or_default()
        .to_owned()
}
fn safe_field(s: &str) -> &str {
    if s.is_empty()
        || s.len() > 96
        || s.starts_with("sk-")
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        "-"
    } else {
        s
    }
}
pub fn model(slug: &str) {
    if safe_field(&slug.replace('.', "-")) != "-" {
        append_log(format_args!("model={slug}"));
    }
}
pub fn log(status: u16, code: &str, id: &str) {
    append_log(format_args!(
        "status={status} code={} request_id={}",
        safe_field(code),
        safe_field(id)
    ));
}

pub fn timing(stage: &'static str, start: std::time::Instant) {
    append_log(format_args!(
        "stage={stage} ms={}",
        start.elapsed().as_millis()
    ));
}

fn append_log(line: std::fmt::Arguments<'_>) {
    if cfg!(test) {
        return;
    }
    let Some(root) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(root).join("kr.or.auc.andomi.spike-s1s2");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("ai.log"))
    {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let _ = writeln!(file, "{time} {line}");
    }
}
pub fn error_body(r: Response) -> String {
    let status = r.status().as_u16();
    let id = request_id(&r);
    let v: Value = serde_json::from_reader(r.take(65536)).unwrap_or_default();
    let code = v["error"]["code"]
        .as_str()
        .or(v["result_code"].as_str())
        .or(v["code"].as_str())
        .or(v["error"]["type"].as_str())
        .or(v["error"].as_str().filter(|s| {
            matches!(
                *s,
                "invalid_grant" | "invalid_client" | "insufficient_scope"
            )
        }))
        .map(str::to_owned)
        .or_else(|| v["result_code"].as_i64().map(|n| n.to_string()))
        .unwrap_or_default();
    log(status, &code, &id);
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_resets_on_data_then_times_out() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = [0; 1024];
            assert!(socket.read(&mut buf).unwrap() > 0);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n")
                .unwrap();
            for _ in 0..6 {
                std::thread::sleep(Duration::from_millis(100));
                socket.write_all(b"x").unwrap();
            }
            let _ = rx.recv_timeout(Duration::from_secs(4));
        });
        let mut r = builder(Duration::from_millis(450))
            .no_proxy()
            .build()
            .unwrap()
            .get(format!("http://{addr}"))
            .send()
            .unwrap();
        let mut buf = Vec::new();
        assert_eq!(
            interrupted(r.read_to_end(&mut buf).unwrap_err()),
            "ai_timeout"
        );
        assert_eq!(buf, b"xxxxxx");
        drop(tx);
        server.join().unwrap();
    }
    #[test]
    fn retry_order_and_backoff() {
        let mut h = reqwest::header::HeaderMap::new();
        for i in 0..3 {
            assert_eq!(delay(retry_after(&h), i), Duration::from_secs(2 << i));
        }
        h.insert("retry-after", "7".parse().unwrap());
        assert_eq!(delay(retry_after(&h), 0), Duration::from_secs(7));
        h.insert("retry-after-ms", "2500".parse().unwrap());
        assert_eq!(delay(retry_after(&h), 0), Duration::from_millis(2500));
        h.insert("retry-after-ms", "1000".parse().unwrap());
        assert_eq!(delay(retry_after(&h), 1), Duration::from_secs(4));
    }
    #[test]
    fn classify_and_filter() {
        assert_eq!(status_error(503), "ai_unavailable");
        assert_eq!(status_error(400), "ai_rejected");
        assert_eq!(safe_field("req_123"), "req_123");
        for s in ["sk-secret", "Bearer abc", "a@b", "x\ny", "a.b.c"] {
            assert_eq!(safe_field(s), "-")
        }
    }
}
