// Account CLIs run outside the document directory. No shell, CLI history,
// inherited API credentials or document names in the command line.
mod install;
use crate::trial_ai::Provider;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, &'static str>;

fn find(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
}

fn program(p: Provider) -> Result<Command> {
    let name = match p {
        Provider::Codex => "codex",
        Provider::ClaudeCode => "claude",
        Provider::Google => "node",
        _ => return Err("invalid_input"),
    };
    let managed = install::installed(p);
    let exe = managed
        .clone()
        .or_else(|| find(&format!("{name}{}", env::consts::EXE_SUFFIX)))
        .ok_or("cli_missing")?;
    let mut cmd = clean(exe);
    if p == Provider::Google {
        let entry = if let Some(node) = managed {
            node.parent()
                .and_then(|d| d.parent())
                .ok_or("cli_missing")?
                .join("package.json")
        } else {
            let cli = find(if cfg!(windows) {
                "gemini.cmd"
            } else {
                "gemini"
            })
            .ok_or("cli_missing")?;
            if cfg!(windows) {
                cli.with_file_name("node_modules")
                    .join("@google/gemini-cli/dist/index.js")
            } else {
                cli.canonicalize().map_err(|_| "cli_missing")?
            }
        };
        if !entry.is_file() {
            return Err("cli_missing");
        }
        cmd.args(["--input-type=module", "--eval", include_str!("google.mjs")])
            .arg(entry);
    }
    Ok(cmd)
}

fn clean(exe: PathBuf) -> Command {
    let mut cmd = Command::new(exe);
    cmd.env_clear();
    for key in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "APPDATA",
        "LOCALAPPDATA",
        "USERPROFILE",
        "HOME",
        "TEMP",
        "TMP",
        "LANG",
    ] {
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
struct Operation;
impl Drop for Operation {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

#[tauri::command]
pub fn account_cancel(win: tauri::WebviewWindow) -> Result<()> {
    crate::trial::authorize(&win)?;
    CANCEL.store(true, Ordering::Release);
    Ok(())
}

#[tauri::command]
pub async fn account_action(
    win: tauri::WebviewWindow,
    provider: Provider,
    action: String,
) -> Result<()> {
    crate::trial::authorize(&win)?;
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("busy");
    }
    let guard = Operation;
    CANCEL.store(false, Ordering::Release);
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        if action == "install" {
            return install::install(provider);
        }
        let mut cmd = program(provider)?;
        let args: &[&str] = match (provider, action.as_str()) {
            (Provider::Codex, "login") => &["login"],
            (Provider::Codex, "logout") => &["logout"],
            (Provider::ClaudeCode, "login") => &["auth", "login"],
            (Provider::ClaudeCode, "logout") => &["auth", "logout"],
            (Provider::Google, "login") => &["login"],
            (Provider::Google, "logout") => &["logout"],
            _ => return Err("invalid_input"),
        };
        let dir = tempfile::tempdir().map_err(|_| "storage_error")?;
        let login = action == "login";
        quiet(
            cmd.args(args),
            dir.path(),
            if login { 300 } else { 30 },
            login,
        )
    })
    .await
    .map_err(|_| "cli_failed")?
}

// Do not pipe authentication URLs, codes or installer output to the app.
fn quiet(cmd: &mut Command, dir: &std::path::Path, seconds: u64, cancellable: bool) -> Result<()> {
    let mut child = cmd
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "cli_missing")?;
    let start = Instant::now();
    loop {
        let cancel = cancellable && CANCEL.load(Ordering::Acquire);
        if cancel || start.elapsed() >= Duration::from_secs(seconds) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancel {
                "login_cancelled"
            } else {
                "cli_timeout"
            });
        }
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(_)) => return Err("cli_failed"),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("cli_failed");
            }
            Ok(None) => thread::sleep(Duration::from_millis(100)),
        }
    }
}

#[tauri::command]
pub fn account_installed(win: tauri::WebviewWindow, provider: Provider) -> Result<bool> {
    crate::trial::authorize(&win)?;
    Ok(program(provider).is_ok())
}

fn run(mut cmd: Command, input: &str, seconds: u64, max: usize) -> Result<String> {
    let dir = tempfile::tempdir().map_err(|_| "storage_error")?;
    let mut child = cmd
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "cli_missing")?;
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let check = input.is_empty();
    let input = input.to_owned();
    let write = thread::spawn(move || stdin.write_all(input.as_bytes()));
    let read = move |mut pipe: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            pipe.by_ref()
                .take(max as u64 + 1)
                .read_to_end(&mut buf)
                .map_err(|_| "cli_failed")?;
            if buf.len() > max {
                return Err("invalid_response");
            }
            String::from_utf8(buf).map_err(|_| "invalid_response")
        })
    };
    let out = read(Box::new(stdout));
    let err = read(Box::new(stderr));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < Duration::from_secs(seconds) => {
                thread::sleep(Duration::from_millis(40))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("cli_timeout");
            }
        }
    };
    if !status.success() {
        return Err("cli_failed");
    }
    write
        .join()
        .map_err(|_| "cli_failed")?
        .map_err(|_| "cli_failed")?;
    let output = out.join().map_err(|_| "cli_failed")??;
    // Codex login status writes to stderr.
    if output.trim().is_empty() && check {
        return err.join().map_err(|_| "cli_failed")?;
    }
    Ok(output)
}

pub fn verify(p: Provider) -> Result<()> {
    let mut cmd = program(p)?;
    match p {
        Provider::Codex => {
            cmd.args(["login", "status"]);
        }
        Provider::ClaudeCode => {
            cmd.args(["auth", "status", "--json"]);
        }
        Provider::Google => {
            cmd.arg("check");
        }
        _ => return Err("invalid_input"),
    }
    let status = run(cmd, "", 12, 65536).map_err(|_| "cli_login")?;
    if authenticated(p, &status) {
        Ok(())
    } else {
        Err("cli_login")
    }
}

fn authenticated(p: Provider, status: &str) -> bool {
    match p {
        Provider::Codex => status.lines().any(|s| {
            matches!(
                s.trim(),
                "Logged in using ChatGPT" | "Logged in with ChatGPT"
            )
        }),
        Provider::ClaudeCode => serde_json::from_str::<serde_json::Value>(status).is_ok_and(|s| {
            s["loggedIn"] == true
                && s["authMethod"] == "claude.ai"
                && (s["apiProvider"].is_null() || s["apiProvider"] == "firstParty")
        }),
        Provider::Google => status.trim() == "ready",
        _ => false,
    }
}

pub fn send(
    p: Provider,
    message: &str,
    seconds: u64,
    max: usize,
    active: impl Fn() -> bool,
) -> Result<String> {
    verify(p)?;
    let mut cmd = program(p)?;
    match p {
        Provider::Codex => {
            cmd.args([
                "exec",
                "--ephemeral",
                "--ignore-user-config",
                "--ignore-rules",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "--disable",
                "shell_tool",
                "--disable",
                "unified_exec",
                "--disable",
                "plugins",
                "--disable",
                "multi_agent",
                "-c",
                "web_search=\"disabled\"",
                "-c",
                "project_doc_max_bytes=0",
                "-c",
                "forced_login_method=\"chatgpt\"",
                "-",
            ]);
        }
        Provider::ClaudeCode => {
            cmd.args([
                "-p",
                "--safe-mode",
                "--tools",
                "",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--output-format",
                "text",
            ]);
        }
        Provider::Google => {}
        _ => return Err("invalid_input"),
    }
    if !active() {
        return Err("cancelled");
    }
    let output = run(cmd, message, seconds, max)?;
    let text = output.trim();
    if text.is_empty() {
        return Err("empty_reply");
    }
    Ok(text.to_owned())
}

#[test]
fn require_account_login() {
    assert!(authenticated(Provider::Codex, "Logged in using ChatGPT"));
    assert!(!authenticated(
        Provider::Codex,
        "Logged in using an API key"
    ));
    assert!(authenticated(
        Provider::ClaudeCode,
        r#"{"loggedIn":true,"authMethod":"claude.ai"}"#
    ));
    for status in [
        r#"{"loggedIn":true,"authMethod":"api_key"}"#,
        r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"bedrock"}"#,
        "",
    ] {
        assert!(!authenticated(Provider::ClaudeCode, status));
    }
}
