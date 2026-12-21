// Official Windows x64 archives, pinned to npm dist.integrity or Node SHASUMS256.
use super::{clean, Provider, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::digest;
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const NODE: &str = "node-v22.23.5-win-x64";
const ERROR: &str = "install_failed";
struct Package {
    url: &'static str,
    hash: &'static str,
    exe: &'static str,
}

fn package(p: Provider) -> Result<Package> {
    Ok(match p {
        Provider::Codex => Package {
            url: "https://registry.npmjs.org/@openai/codex/-/codex-0.179.0-win32-x64.tgz",
            hash: "+5PWoSzczP4pq5IiBTSSyQme0kbpYBRYqKbpZ8lxkH3InEa93WlHhYEAJ/yWem1zE2/YboHeF4hgoSC8Aj+mdg==",
            exe: "package/vendor/x86_64-pc-windows-msvc/bin/codex.exe",
        },
        Provider::ClaudeCode => Package {
            url: "https://registry.npmjs.org/@anthropic-ai/claude-code-win32-x64/-/claude-code-win32-x64-2.1.353.tgz",
            hash: "vEibuwX/lH9VOGT/A4mOSTAlNSKeduY9o0vIQSnFCKbc38Gcrs6hbIuuUKfdAllH8Me6nfO2/s/+dxrBfCM8Sg==",
            exe: "package/claude.exe",
        },
        Provider::Google => Package {
            url: "https://nodejs.org/dist/v22.23.5/node-v22.23.5-win-x64.zip",
            hash: "ShkQgulwaGaDA3nVd9LMilDHdvzZQ2qNBhsGPtDZoOM=",
            exe: "node-v22.23.5-win-x64/node.exe",
        },
        _ => return Err("invalid_input"),
    })
}

fn directory(pkg: &Package) -> Result<PathBuf> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("install_platform");
    }
    let base = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or(ERROR)?);
    if !base.is_absolute() {
        return Err(ERROR);
    }
    Ok(base
        .join("Andomi/cli")
        .join(pkg.url.rsplit('/').next().unwrap()))
}

pub(super) fn installed(p: Provider) -> Option<PathBuf> {
    let pkg = package(p).ok()?;
    let exe = directory(&pkg).ok()?.join(pkg.exe);
    exe.is_file().then_some(exe)
}

fn execute(cmd: &mut Command, path: &Path) -> Result<()> {
    super::quiet(cmd, path, 300, false).map_err(|_| ERROR)
}

pub(super) fn install(p: Provider) -> Result<()> {
    let pkg = package(p)?;
    let dest = directory(&pkg)?;
    if installed(p).is_some() {
        return Ok(());
    }
    let root = dest.parent().ok_or(ERROR)?;
    fs::create_dir_all(root).map_err(|_| ERROR)?;
    let tmp = tempfile::tempdir_in(root).map_err(|_| ERROR)?;
    let dir = tmp.path();
    let mut response = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(240))
        .build()
        .map_err(|_| ERROR)?
        .get(pkg.url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| ERROR)?
        .take(512 * 1024 * 1024);
    let mut file = fs::File::create(dir.join("archive")).map_err(|_| ERROR)?;
    let mut hash = digest::Context::new(if p == Provider::Google {
        &digest::SHA256
    } else {
        &digest::SHA512
    });
    let mut buf = [0; 65536];
    loop {
        let n = response.read(&mut buf).map_err(|_| ERROR)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|_| ERROR)?;
    }
    drop(file);
    if STANDARD.encode(hash.finish()) != pkg.hash {
        return Err("install_integrity");
    }
    let tar = PathBuf::from(env::var_os("SystemRoot").ok_or(ERROR)?).join("System32/tar.exe");
    execute(clean(tar).args(["-xf", "archive"]), dir)?;
    fs::remove_file(dir.join("archive")).map_err(|_| ERROR)?;
    if !dir.join(pkg.exe).is_file() {
        return Err(ERROR);
    }
    if p == Provider::Google {
        fs::write(
            dir.join("package.json"),
            r#"{"private":true,"dependencies":{"@google/gemini-cli-core":"0.74.1"}}"#,
        )
        .map_err(|_| ERROR)?;
        fs::write(
            dir.join("package-lock.json"),
            include_bytes!("google-lock.json"),
        )
        .map_err(|_| ERROR)?;
        fs::write(dir.join("empty.npmrc"), "").map_err(|_| ERROR)?;
        execute(
            clean(dir.join(pkg.exe))
                .arg(dir.join(NODE).join("node_modules/npm/bin/npm-cli.js"))
                .env("NPM_CONFIG_USERCONFIG", dir.join("empty.npmrc"))
                .args([
                    "ci",
                    "--ignore-scripts",
                    "--no-audit",
                    "--no-fund",
                    "--registry=https://registry.npmjs.org/",
                ]),
            dir,
        )?;
        if !dir
            .join("node_modules/@google/gemini-cli-core/dist/index.js")
            .is_file()
        {
            return Err(ERROR);
        }
    }
    fs::rename(dir, dest).map_err(|_| ERROR)
}

#[test]
fn locked_sources() {
    let lock: serde_json::Value = serde_json::from_str(include_str!("google-lock.json")).unwrap();
    for (name, entry) in lock["packages"].as_object().unwrap() {
        if !name.is_empty() {
            assert!(entry["resolved"]
                .as_str()
                .unwrap()
                .starts_with("https://registry.npmjs.org/"));
            assert!(entry["integrity"].as_str().unwrap().starts_with("sha512-"));
        }
    }
}
