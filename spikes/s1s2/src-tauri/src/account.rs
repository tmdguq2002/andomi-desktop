mod siwc;
use crate::trial_ai::{AiState, Provider};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::Manager;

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
        if provider != Provider::Chatgpt || !matches!(action.as_str(), "login" | "logout") {
            return Err("invalid_input");
        }
        let result = siwc::action(&action);
        let app = win.app_handle();
        let state = app.state::<AiState>();
        let switched = match action.as_str() {
            "login" if result.is_ok() => state.select_chatgpt(),
            // Local tokens have already been removed if server revocation failed.
            "logout" if matches!(result, Ok(()) | Err("gpt_revoke")) => result,
            _ => return result,
        };
        state.clear();
        app.state::<crate::prefs::Settings>()
            .record(|p| p.set_ai_consent(None));
        crate::docs_helper::clear(app);
        switched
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

pub(crate) fn disconnect_unreadable() -> Result<()> {
    siwc::action("disconnect_unreadable")
}

pub fn verify() -> Result<()> {
    siwc::verify()
}

pub(crate) struct Request<'a> {
    pub message: &'a [serde_json::Value],
    pub instructions: &'a str,
    pub max: usize,
    pub idle_seconds: u64,
    pub progress: &'a dyn Fn(crate::ai_http::Retry),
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
