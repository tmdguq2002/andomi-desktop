use crate::trial_ai::AiState;
use crate::trial_store::{Request, Result, Store, View};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

#[derive(Default)]
pub struct Trial(Mutex<Option<Arc<Store>>>);

fn local(url: &tauri::Url) -> bool {
    matches!(
        (url.scheme(), url.host_str()),
        ("http" | "https", Some("tauri.localhost")) | ("tauri", Some("localhost"))
    ) && url.path() == "/trial.html"
}

pub(crate) fn authorize(win: &WebviewWindow) -> Result<()> {
    if win.label() == "trial" && win.url().is_ok_and(|url| local(&url)) {
        Ok(())
    } else {
        Err("locked")
    }
}

fn log(app: &AppHandle, msg: &'static str) {
    app.state::<Arc<crate::Spike>>().log.line("trial", msg);
}

fn close_store(app: &AppHandle) {
    let trial = app.state::<Trial>();
    let store = trial.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(store) = store {
        store.close();
    }
}

pub fn clear(app: &AppHandle) {
    app.state::<AiState>().clear();
    close_store(app);
}

// Revocation invalidates pending vault operations and gives the still-open
// window a fresh, locked store. No old completion may republish its session.
pub fn lock_session(app: &AppHandle) {
    app.state::<AiState>().clear();
    let trial = app.state::<Trial>();
    let mut slot = trial.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(store) = slot.as_mut() {
        *store = Arc::new(store.relock());
    }
}

pub fn show(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("trial") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.emit("trial://home", ());
        return;
    }
    let Ok(dir) = app.path().app_local_data_dir() else {
        return;
    };
    let trial = app.state::<Trial>();
    let mut slot = trial.0.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return;
    }
    *slot = Some(Arc::new(Store::new(dir.join("trial-v1.vault"))));
    drop(slot);
    // Creating another WebView2 from a blocking Windows callback can deadlock.
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let built = WebviewWindowBuilder::new(&app, "trial", WebviewUrl::App("trial.html".into()))
            .title("안도미 · 메뉴")
            .inner_size(570., 700.)
            .min_inner_size(330., 360.)
            .center()
            .on_navigation(local)
            .disable_drag_drop_handler()
            .build();
        if built.is_err() {
            close_store(&app);
            log(&app, "open failed");
        } else {
            log(&app, "opened");
        }
    });
}

pub fn cleanup(win: &tauri::Window, event: &WindowEvent) {
    if win.label() == "trial" && matches!(event, WindowEvent::Destroyed) {
        close_store(win.app_handle());
        log(win.app_handle(), "closed");
    }
}

#[cfg(windows)]
fn choose(save: bool) -> Result<PathBuf> {
    let dialog = rfd::FileDialog::new().add_filter("안도미 백업", &["andomi"]);
    if save {
        dialog.set_file_name("Andomi.andomi").save_file()
    } else {
        dialog.pick_file()
    }
    .ok_or("cancelled")
}

#[cfg(not(windows))]
fn choose(_: bool) -> Result<PathBuf> {
    Err("storage_error")
}

async fn run(win: WebviewWindow, request: Request) -> Result<View> {
    authorize(&win)?;
    let locking = matches!(request, Request::Lock);
    if locking {
        lock_session(win.app_handle());
    }
    let store = win
        .state::<Trial>()
        .0
        .lock()
        .map_err(|_| "storage_error")?
        .clone()
        .ok_or("locked")?;
    if !locking && !win.state::<AiState>().has_key() {
        return Err("invalid_key");
    }
    tauri::async_runtime::spawn_blocking(move || store.execute(request, choose))
        .await
        .map_err(|_| "storage_error")?
}

#[tauri::command]
pub async fn trial_status(win: WebviewWindow) -> Result<View> {
    run(win, Request::Status).await
}

#[tauri::command]
pub async fn trial_lock(win: WebviewWindow) -> Result<View> {
    run(win, Request::Lock).await
}

#[tauri::command]
pub async fn trial_create(
    win: WebviewWindow,
    password: String,
    confirmation: String,
) -> Result<View> {
    run(win, Request::Create(password.into(), confirmation.into())).await
}

#[tauri::command]
pub async fn trial_unlock(win: WebviewWindow, password: String) -> Result<View> {
    run(win, Request::Unlock(password.into())).await
}

#[tauri::command]
pub async fn trial_add(win: WebviewWindow, title: String, start_at: String) -> Result<View> {
    run(win, Request::Add(title, start_at)).await
}

#[tauri::command]
pub async fn trial_export(
    win: WebviewWindow,
    password: String,
    confirmation: String,
) -> Result<View> {
    run(win, Request::Export(password.into(), confirmation.into())).await
}

#[tauri::command]
pub async fn trial_import(win: WebviewWindow, password: String, confirmed: bool) -> Result<View> {
    if !confirmed {
        return Err("cancelled");
    }
    run(win, Request::Import(password.into())).await
}
