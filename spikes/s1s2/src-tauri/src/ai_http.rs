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
        .or(v["error"].as_str())
        .or(v["code"].as_str())
        .unwrap_or_default();
    log(status, code, &id);
    code.to_owned()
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
    fn classify_and_filter() {
        assert_eq!(status_error(503), "ai_unavailable");
        assert_eq!(status_error(400), "ai_rejected");
        assert_eq!(safe_field("req_123"), "req_123");
        for s in ["sk-secret", "Bearer abc", "a@b", "x\ny", "a.b.c"] {
            assert_eq!(safe_field(s), "-")
        }
    }
}
