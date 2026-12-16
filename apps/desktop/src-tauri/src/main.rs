// Release builds must not open a console window next to the pet.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Core skeleton. Window management, HitTester, JobQueue and IPC arrive in
//! BE-11/BE-12/BE-15; the S1/S2 spike lives in `spikes/s1s2`.

mod session_key;
use session_key::{SessionKey, Status};
use tauri::Manager;

#[tauri::command]
fn exaone_key_status(state: tauri::State<'_, SessionKey>) -> Status {
    state.status()
}

#[tauri::command]
fn exaone_key_save(state: tauri::State<'_, SessionKey>, key: Option<serde_json::Value>) -> Status {
    match key {
        Some(serde_json::Value::String(value)) => state.save(value),
        _ => Err("invalid_key"),
    }
}

#[tauri::command]
fn exaone_key_delete(state: tauri::State<'_, SessionKey>) -> Status {
    state.delete()
}

/// Build channel (`dev` | `local-test` | `store`), fixed at compile time (§11.2).
pub fn channel() -> &'static str {
    option_env!("ANDOMI_CHANNEL").unwrap_or("dev")
}

#[tauri::command]
fn app_info() -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "channel": channel(),
        "api": andomi_api::JOB_API,
    })
}

/// Takes over file drops from Tauri (see `andomi_drop`) and refuses all of them until BE-15
/// adds the cards: pass the card hit test as `accepts` and a queue as `notify`.
#[cfg(windows)]
fn refuse_drops(app: &tauri::AppHandle) -> tauri::Result<()> {
    for window in app.webview_windows().values() {
        andomi_drop::install(window, |_| false, |_| {}, |_| {})?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn refuse_drops(_app: &tauri::AppHandle) -> tauri::Result<()> {
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(SessionKey::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            exaone_key_status,
            exaone_key_save,
            exaone_key_delete
        ])
        .setup(|app| {
            refuse_drops(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building andomi")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                let _ = app.state::<SessionKey>().delete();
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_channel_is_known() {
        assert!(["dev", "local-test", "store"].contains(&super::channel()));
    }
}
