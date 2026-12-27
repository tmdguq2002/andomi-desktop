mod siwc;
use crate::trial_ai::Provider;
use std::sync::atomic::{AtomicBool, Ordering};

type Result<T> = std::result::Result<T, &'static str>;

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
        if provider != Provider::Chatgpt {
            return Err("invalid_input");
        }
        siwc::action(&action)
    })
    .await
    .map_err(|_| "connection")?
}

#[tauri::command]
pub fn chatgpt_connected(win: tauri::WebviewWindow) -> Result<bool> {
    crate::trial::authorize(&win)?;
    match siwc::verify() {
        Ok(()) => Ok(true),
        Err("gpt_login") => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn verify() -> Result<()> {
    siwc::verify()
}

pub(crate) struct Request<'a> {
    pub message: &'a str,
    pub instructions: &'a str,
    pub max: usize,
    pub idle_seconds: u64,
    pub ask: bool,
    pub on_text: &'a mut dyn FnMut(&str),
}
pub(crate) fn send(request: Request<'_>, active: impl Fn() -> bool) -> Result<String> {
    siwc::send(request, active)
}

#[tauri::command]
pub async fn chatgpt_diagnose(
    win: tauri::WebviewWindow,
    confirmed: bool,
) -> Result<[&'static str; 3]> {
    crate::trial::authorize(&win)?;
    if !confirmed {
        return Err("invalid_input");
    }
    tauri::async_runtime::spawn_blocking(siwc::diagnose)
        .await
        .map_err(|_| "storage_error")
}
