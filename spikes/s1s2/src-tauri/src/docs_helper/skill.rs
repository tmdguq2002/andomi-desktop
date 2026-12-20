//! Optional, pinned auc-docs renderer. Only verified resources enter the
//! isolated import directory. Never run a command or path supplied by JS.
use super::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::digest;
use std::{
    fs,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const INSTALL: &str = "auc_install";
fn bounded(path: &Path, max: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| INSTALL)?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INSTALL)?;
    if bytes.len() as u64 > max {
        return Err("too_large");
    }
    Ok(bytes)
}

fn run(python: &Path, dir: &Path, args: &[&str]) -> Result<()> {
    let mut command = Command::new(python);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .current_dir(dir)
        .args(["-I", "-S", "-B", "-X", "utf8"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| INSTALL)?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(exit)) if exit.success() => return Ok(()),
            Ok(Some(exit)) if args[0].ends_with("check_privacy.py") && exit.code() == Some(1) => {
                return Err("auc_privacy")
            }
            Ok(Some(_)) => return Err("auc_json"),
            Ok(None) if start.elapsed() < Duration::from_secs(15) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("auc_json");
            }
        }
    }
}

pub fn render(root: &Path, python: &Path, input: &Path) -> Result<String> {
    if !python.is_absolute() || !root.is_absolute() {
        return Err(INSTALL);
    }
    let temp = tempfile::tempdir().map_err(|_| INSTALL)?;
    let dir = temp.path();
    for name in ["scripts", "templates"] {
        fs::create_dir(dir.join(name)).map_err(|_| INSTALL)?;
    }
    for line in include_str!("auc.sha256").lines() {
        let (expected, name) = line.split_once("  ").ok_or(INSTALL)?;
        let data = bounded(&root.join(name), 8 * 1024 * 1024)?;
        let hash = digest::digest(&digest::SHA256, &data);
        let hex = hash
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        if hex != expected {
            return Err(INSTALL);
        }
        fs::write(dir.join(name), data).map_err(|_| INSTALL)?;
    }
    let data = bounded(input, 256 * 1024)?;
    let spec: serde_json::Value = serde_json::from_slice(&data).map_err(|_| "auc_json")?;
    if !matches!(spec["type"].as_str(), Some("yoji" | "report" | "gongmun")) {
        return Err("auc_json");
    }
    fs::write(dir.join("input.json"), data).map_err(|_| INSTALL)?;
    run(python, dir, &["scripts/check_privacy.py", "input.json"])?;
    run(
        python,
        dir,
        &["scripts/build_hwpx.py", "input.json", "result.hwpx"],
    )?;
    run(python, dir, &["scripts/check_privacy.py", "result.hwpx"])?;
    Ok(STANDARD.encode(bounded(
        &dir.join("result.hwpx"),
        andomi_hwpdoc::MAX_BYTES as u64,
    )?))
}
