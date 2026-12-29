use super::*;
use andomi_hwpdoc::{self as doc, skill::chat};
use std::{io::Read, process::Stdio};
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};
use tokio_stream::StreamExt;
const MAX: usize = 20 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(5);
const IDLE: Duration = Duration::from_secs(3);
// 20 MiB at 35 KB/s. Without it, a trickle could hold an upload slot forever.
pub const TOTAL: Duration = Duration::from_secs(600);
const COOLDOWN: Duration = Duration::from_secs(30);

// The FIFO mutex covers admission through worker exit. The only account
// state shared by sessions is the queue and the last worker timeout.
type Gate = Arc<tokio::sync::Mutex<Option<Instant>>>;

#[derive(Default)]
pub struct Accounts(Mutex<HashMap<String, Gate>>);

impl Accounts {
    fn gate(&self, key: &str) -> Gate {
        self.0
            .lock()
            .unwrap()
            .entry(key.to_owned())
            .or_default()
            .clone()
    }

    pub fn clean(&self) {
        self.0.lock().unwrap().retain(|_, gate| {
            // No other reference can appear while the map is locked.
            Arc::get_mut(gate)
                .is_none_or(|lock| lock.get_mut().is_some_and(|at| at.elapsed() < COOLDOWN))
        });
    }
}

pub async fn upload(s: &Session, body: axum::body::Body, total: Duration) -> Result<Vec<u8>> {
    timeout(total, receive(s, body))
        .await
        .map_err(|_| "doc_timeout")?
}
async fn receive(s: &Session, body: axum::body::Body) -> Result<Vec<u8>> {
    let mut stream = body
        .into_data_stream()
        .filter(|chunk| !matches!(chunk, Ok(bytes) if bytes.is_empty()));
    let mut data = Vec::new();
    while let Some(chunk) = timeout(IDLE, stream.next())
        .await
        .map_err(|_| "doc_timeout")?
    {
        let bytes = chunk.map_err(|_| "invalid_file")?;
        if !s.valid() {
            return Err("signed_out");
        }
        if bytes.len() > MAX - data.len() {
            return Err("too_large");
        }
        data.extend_from_slice(&bytes);
    }
    Ok(data)
}

// Inspect HWPX inside the isolated worker. Count actual expanded bytes too:
// the ZIP directory is supplied by the uploader.
fn preflight(data: &[u8]) -> Result<()> {
    use quick_xml::{events::Event, Reader};
    use std::io::{BufReader, Cursor};
    if !data.starts_with(b"PK") {
        return Ok(()); // Binary HWP is handled by the same limited worker.
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| "invalid_file")?;
    let mut remaining = 96 * 1024 * 1024_u64;
    let mut paragraphs = 0;
    let mut buf = Vec::new();
    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(|_| "invalid_file")?;
        if file.size() > remaining {
            return Err("too_large");
        }
        let xml = file.name_raw().to_ascii_lowercase().ends_with(b".xml");
        let mut limited = file.take(remaining + 1);
        if xml {
            let mut reader = Reader::from_reader(BufReader::new(&mut limited));
            loop {
                buf.clear();
                match reader.read_event_into(&mut buf) {
                    Ok(Event::Eof) => break,
                    Ok(Event::Start(tag) | Event::Empty(tag))
                        if tag.local_name().as_ref() == "p" =>
                    {
                        paragraphs += 1;
                        if paragraphs > 100_000 {
                            return Err("too_large");
                        }
                    }
                    Err(_) => return Err("invalid_file"),
                    _ => {}
                }
            }
        } else {
            std::io::copy(&mut limited, &mut std::io::sink()).map_err(|_| "invalid_file")?;
        }
        remaining = limited.limit().checked_sub(1).ok_or("too_large")?;
    }
    Ok(())
}
fn process() -> Result<V> {
    let mut args = std::env::args().skip(2);
    let mut data = vec![];
    std::io::stdin()
        .take(MAX as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "invalid_file")?;
    if data.len() > MAX {
        return Err("too_large");
    }
    preflight(&data)?;
    match args.next().as_deref() {
        Some("check") => doc::check::check(&data)
            .map(|v| v.to_json())
            .map_err(|e| e.code()),
        Some("paragraph") => {
            let mut number = || {
                args.next()
                    .and_then(|s| s.parse().ok())
                    .ok_or("invalid_input")
            };
            let f = doc::paragraph(&data, number()?, number()?).map_err(|e| e.code())?;
            Ok(
                json!({"text":f.text,"length":f.length,"expectedBeforeSha256":f.before_sha256,"expectedFormatSha256":f.format_sha256,"expectedAdjacentContextSha256":f.adjacent_sha256}),
            )
        }
        Some("polish-targets") => {
            let mut rows = doc::polish_targets(&data).map_err(|e| e.code())?;
            rows.retain(|(_, _, s)| chat::check(&json!(s)).is_ok());
            Ok(json!(rows))
        }
        _ => Err("invalid_input"),
    }
}
pub fn worker() {
    #[cfg(target_os = "linux")]
    {
        let bytes = 768 * 1024 * 1024;
        let limit = libc::rlimit {
            rlim_cur: bytes,
            rlim_max: bytes,
        };
        // SAFETY: limit is a valid rlimit and only this child is affected.
        if unsafe { libc::setrlimit(libc::RLIMIT_AS, &limit) } != 0 {
            std::process::exit(1);
        }
    }
    let _ = serde_json::to_writer(std::io::stdout(), &process());
}
pub async fn run(
    app: &App,
    s: &Session,
    op: &str,
    params: &HashMap<String, String>,
    body: axum::body::Body,
) -> Result<V> {
    // Never queue multiple bodies for one session. Other sessions sharing
    // this key wait before taking any of the global memory or CPU slots.
    let _local = s.worker.try_acquire().map_err(|_| "busy")?;
    let gate = app.documents.gate(s.account_key());
    let mut last_timeout = timeout(WAIT, gate.lock()).await.map_err(|_| "busy")?;
    if last_timeout.is_some_and(|at| at.elapsed() < COOLDOWN) {
        return Err("busy");
    }
    let _upload = timeout(WAIT, app.uploads.acquire())
        .await
        .map_err(|_| "busy")?
        .unwrap();
    if !s.valid() {
        return Err("signed_out");
    }
    let data = upload(s, body, TOTAL).await?;
    let _job = timeout(WAIT, app.jobs.acquire())
        .await
        .map_err(|_| "busy")?
        .unwrap();
    if !s.valid() {
        return Err("signed_out");
    }
    let mut cmd = Command::new(std::env::current_exe().map_err(|_| "invalid_file")?);
    cmd.arg("doc-worker").arg(op);
    if op == "paragraph" {
        for key in ["section", "paragraph"] {
            cmd.arg(
                params
                    .get(key)
                    .and_then(|v| v.parse::<usize>().ok())
                    .ok_or("invalid_input")?
                    .to_string(),
            );
        }
    }
    let result = execute(cmd, &data, Duration::from_secs(20)).await;
    if matches!(result, Err("doc_timeout")) {
        *last_timeout = Some(Instant::now());
    }
    result
}
async fn execute(mut cmd: Command, data: &[u8], limit: Duration) -> Result<V> {
    cmd.env_clear()
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    timeout(limit, async {
        let mut child = cmd.spawn().map_err(|_| "invalid_file")?;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(data)
            .await
            .map_err(|_| "invalid_file")?;
        let out = child.wait_with_output().await.map_err(|_| "invalid_file")?;
        if !out.status.success() {
            return Err("invalid_file");
        }
        let result: std::result::Result<V, String> =
            serde_json::from_slice(&out.stdout).map_err(|_| "invalid_file")?;
        result.map_err(|e| match e.as_str() {
            "target_unsupported" => "target_unsupported",
            "too_large" => "too_large",
            _ => "invalid_file",
        })
    })
    .await
    .map_err(|_| "doc_timeout")?
}

#[cfg(test)]
#[tokio::test]
async fn child_limits() {
    let mut cmd = Command::new("/bin/sh");
    cmd.env("OPENAI_API_KEY", "TOKEN_MARK")
        .arg("-c")
        .arg(r#"test -z "$OPENAI_API_KEY" && printf '{"Ok":true}'"#);
    assert_eq!(
        execute(cmd, &[], Duration::from_secs(2)).await,
        Ok(json!(true))
    );
    let mut cmd = Command::new("/bin/sleep");
    cmd.arg("20");
    assert_eq!(
        execute(cmd, &[], Duration::from_millis(50)).await,
        Err("doc_timeout")
    );
}
