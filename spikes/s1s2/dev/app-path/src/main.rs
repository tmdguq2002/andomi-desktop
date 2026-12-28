//! Runs the app's own command functions from JSON lines on stdin.
//! In:  {"id":1,"win":"docpanel","cmd":"docs_chat","args":{...}}
//! Out: {"id":1,"ok":...} | {"id":1,"err":"code"} | {"event":...} | {"open":"url"}
include!(concat!(env!("OUT_DIR"), "/mods.rs"));

use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Manager, WebviewWindow};

struct Spike {
    log: logger::Logger,
}
/// The app's trial.rs without the schedule store.
mod trial {
    use super::*;
    pub(crate) fn page(url: &tauri::Url, path: &str) -> bool {
        url.host_str() == Some("tauri.localhost") && url.path() == path
    }
    pub(crate) fn authorize(win: &WebviewWindow) -> Result<(), &'static str> {
        (win.label() == "trial").then_some(()).ok_or("locked")
    }
    pub fn lock_session(app: &AppHandle) {
        app.state::<trial_ai::AiState>().clear();
        docs_helper::clear(app);
    }
}
mod native {
    pub fn place(_: &tauri::WebviewWindow, _: crate::logic::Rect) {}
}
fn to_screen(_: &tauri::Monitor) -> logic::Screen {
    unreachable!()
}

/// The login flow opens the browser through this.
#[no_mangle]
extern "system" fn ShellExecuteW(
    _: *mut std::ffi::c_void,
    _: *const u16,
    file: *const u16,
    _: *const u16,
    _: *const u16,
    _: i32,
) -> *mut std::ffi::c_void {
    // SAFETY: the app passes a NUL-terminated UTF-16 string.
    let url = unsafe {
        let n = (0..).take_while(|i| *file.add(*i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(file, n))
    };
    println!("{}", json!({"open":url}));
    33 as *mut _
}

fn out<T: Serialize>(r: Result<T, &'static str>) -> Result<Value, &'static str> {
    r.map(|v| serde_json::to_value(v).unwrap())
}
async fn call(app: AppHandle, q: Value) -> Result<Value, &'static str> {
    let win = WebviewWindow::fake(&app, q["win"].as_str().unwrap());
    let a = &q["args"];
    let s = |k: &str| a[k].as_str().unwrap_or_default().to_owned();
    let provider = || serde_json::from_value(a["provider"].clone()).unwrap();
    match q["cmd"].as_str().unwrap() {
        "docs_status" => out(docs_helper::docs_status(win).await),
        "docs_ai_consent" => out(docs_helper::docs_ai_consent(win, a["agreed"] == true).await),
        "docs_chat" => {
            out(docs_helper::docs_chat(win, s("id"), a["state"].clone(), a["text"].clone()).await)
        }
        "docs_create" => out(docs_helper::docs_create(win).await),
        "docs_check" => out(docs_helper::docs_check(win, s("data")).await),
        "docs_file_close" => {
            out(docs_helper::docs_file_close(win, a["acceptOpen"] == true).await)
        }
        "docs_live_warm" => out(docs_helper::docs_live_warm(win).await),
        "docs_draft_view" => {
            out(
                docs_helper::docs_draft_view(win, s("id"), a["after"].as_u64().unwrap_or_default())
                    .await,
            )
        }
        "docs_draft" => {
            out(docs_helper::docs_draft(win, s("id"), a["state"].clone(), a["text"].clone()).await)
        }
        "docs_ai_cancel" => out(docs_helper::docs_ai_cancel(win).await),
        "ai_provider" => out(trial_ai::ai_provider(win, app.state()).await),
        "exaone_key_status" => out(trial_ai::exaone_key_status(win, app.state()).await),
        "exaone_key_save" => out(trial_ai::exaone_key_save(win, s("key"), provider()).await),
        #[cfg(after)]
        "exaone_key_delete" => {
            let p = serde_json::from_value(a["provider"].clone()).unwrap();
            out(trial_ai::exaone_key_delete(win, app.state(), p).await)
        }
        #[cfg(not(after))]
        "exaone_key_delete" => out(trial_ai::exaone_key_delete(win, app.state()).await),
        "exaone_test" => out(trial_ai::exaone_test(win, app.state(), true).await),
        // UI tests and the schedule window (R31 signatures only).
        "docs_rules" => out(docs_helper::docs_rules(win).await),
        #[cfg(after)]
        "exaone_schedule" => {
            let settings = app.state();
            out(
                trial_ai::exaone_schedule(win, app.state(), settings, s("message"), provider())
                    .await,
            )
        }
        #[cfg(after)]
        "ai_consent_status" => out(trial_ai::ai_consent_status(win, provider(), app.state()).await),
        #[cfg(after)]
        "ai_consent_save" => {
            out(trial_ai::ai_consent_save(win, provider(), app.state(), a["agreed"] == true).await)
        }
        "account_action" => out(account::account_action(win, provider(), s("action")).await),
        "account_cancel" => out(account::account_cancel(win)),
        "chatgpt_connected" => out(account::chatgpt_connected(win)),
        "chatgpt_diagnose" => out(account::chatgpt_diagnose(win, true).await),
        _ => Err("unknown_command"),
    }
}

fn main() {
    let app = AppHandle::default();
    app.manage(docs_helper::Panel::default());
    app.manage(trial_ai::AiState::default());
    app.manage(Arc::new(Spike {
        log: logger::Logger::open(None),
    }));
    app.manage(prefs::Settings::open(Some(
        app.path()
            .app_local_data_dir()
            .unwrap()
            .join("settings.json"),
    )));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let local = tokio::task::LocalSet::new();
    local.block_on(&rt, async move {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        std::thread::spawn(move || {
            for line in std::io::stdin().lines().map_while(Result::ok) {
                let _ = tx.send(serde_json::from_str::<Value>(&line).unwrap());
            }
        });
        while let Some(q) = rx.recv().await {
            let app = app.clone();
            tokio::task::spawn_local(async move {
                let id = q["id"].clone();
                println!(
                    "{}",
                    match call(app, q).await {
                        Ok(v) => json!({"id":id,"ok":v}),
                        Err(e) => json!({"id":id,"err":e}),
                    }
                );
            });
        }
    });
    std::process::exit(0);
}
