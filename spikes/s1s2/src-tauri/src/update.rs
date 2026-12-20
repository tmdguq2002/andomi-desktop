//! Manual stable-channel NSIS updates. Never accept URLs or commands from IPC.
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::blocking::{Client, Response};
use ring::{digest, signature};
use semver::Version;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    time::Duration,
};
use tauri::{Manager, WebviewWindow};

type Result<T> = std::result::Result<T, &'static str>;
const NETWORK: &str = "update_network";
const INVALID: &str = "update_signature";
const API: &str = "https://api.github.com/repos/tmdguq2002/andomi-desktop/releases/latest";
const RELEASE: &str = "https://github.com/tmdguq2002/andomi-desktop/releases/download";

fn client() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .user_agent("Andomi-Desktop")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::limited(4))
        .build()
        .map_err(|_| NETWORK)
}
fn read(response: Response, max: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    response
        .error_for_status()
        .map_err(|_| NETWORK)?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| NETWORK)?;
    if bytes.len() as u64 > max {
        return Err(INVALID);
    }
    Ok(bytes)
}
fn stable(tag: &str) -> Result<Version> {
    let version = Version::parse(tag.strip_prefix('v').ok_or(INVALID)?).map_err(|_| INVALID)?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err(INVALID);
    }
    Ok(version)
}
fn latest(c: &Client) -> Result<Option<Version>> {
    let response = c.get(API).send().map_err(|_| NETWORK)?;
    if response.status() == 404 {
        return Ok(None);
    }
    let data: Value = serde_json::from_slice(&read(response, 1024 * 1024)?).map_err(|_| NETWORK)?;
    if data["draft"] != false || data["prerelease"] != false {
        return Err(INVALID);
    }
    stable(data["tag_name"].as_str().ok_or(INVALID)?).map(Some)
}

#[tauri::command]
pub async fn update_check(win: WebviewWindow) -> Result<Value> {
    crate::trial::authorize(&win)?;
    let current = win.package_info().version.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let next = latest(&client()?)?;
        Ok(json!({
            "current": current.to_string(),
            "latest": next.as_ref().map(ToString::to_string),
            "newer": next.is_some_and(|v| v > current)
        }))
    })
    .await
    .map_err(|_| NETWORK)?
}

fn verify(public: &[u8], version: &Version, bytes: &[u8], sig: &[u8]) -> Result<()> {
    let mut message = format!("andomi-windows-x64-v{version}\n").into_bytes();
    message.extend_from_slice(digest::digest(&digest::SHA256, bytes).as_ref());
    signature::UnparsedPublicKey::new(&signature::ED25519, public)
        .verify(&message, sig)
        .map_err(|_| INVALID)
}

#[tauri::command]
pub async fn update_install(win: WebviewWindow, version: String) -> Result<()> {
    crate::trial::authorize(&win)?;
    let current = win.package_info().version.clone();
    if win.get_webview_window("docpanel").is_some() {
        return Err("update_editor");
    }
    let installer = tauri::async_runtime::spawn_blocking(move || {
        let public = STANDARD
            .decode(
                option_env!("ANDOMI_UPDATE_PUBLIC_KEY")
                    .filter(|key| !key.is_empty())
                    .ok_or("update_key")?,
            )
            .map_err(|_| INVALID)?;
        let c = client()?;
        let next = latest(&c)?.ok_or(INVALID)?;
        if next <= current || version != next.to_string() {
            return Err(INVALID);
        }
        let url = format!("{RELEASE}/v{next}/andomi-setup.exe");
        let sig = read(c.get(format!("{url}.sig")).send().map_err(|_| NETWORK)?, 64)?;
        let bytes = read(c.get(url).send().map_err(|_| NETWORK)?, 256 * 1024 * 1024)?;
        verify(&public, &next, &bytes, &sig)?;
        let mut file = tempfile::Builder::new()
            .prefix("andomi-update-")
            .suffix(".exe")
            .tempfile()
            .map_err(|_| "storage_error")?;
        file.write_all(&bytes).map_err(|_| "storage_error")?;
        Ok::<_, &'static str>(file.into_temp_path())
    })
    .await
    .map_err(|_| NETWORK)??;
    if win.get_webview_window("docpanel").is_some() {
        return Err("update_editor");
    }
    std::process::Command::new(&installer)
        .arg("/UPDATE")
        .spawn()
        .map_err(|_| "storage_error")?;
    let _ = installer.keep();
    win.app_handle().exit(0);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_stable_release_tags() {
        for tag in ["1.0.0", "v1.0.0-beta", "v1.0.0+build", "v1.2.3/other"] {
            assert!(stable(tag).is_err());
        }
        let v = stable("v1.10.0").unwrap();
        assert!(v > stable("v1.9.9").unwrap());
        assert!(verify(&[0; 32], &v, b"MZ", &[0; 64]).is_err());
    }
}
