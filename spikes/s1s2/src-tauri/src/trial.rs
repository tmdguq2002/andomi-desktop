use crate::trial_ai::AiState;
use crate::trial_store::{Request, Result, Store, View};
use crate::{logic, native, to_screen};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

#[derive(Default)]
pub struct Trial {
    store: Mutex<Option<Arc<Store>>>,
    compact: AtomicBool,
}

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
    let store = trial.store.lock().unwrap_or_else(|e| e.into_inner()).take();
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
    let mut slot = trial.store.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(store) = slot.as_mut() {
        *store = Arc::new(store.relock());
    }
}

fn position(win: &WebviewWindow) -> Result<logic::Tail> {
    let pet = win.get_webview_window("pet").ok_or("storage_error")?;
    let rect = native::window_rect(&pet).ok_or("storage_error")?;
    let monitor = pet
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| pet.primary_monitor().ok().flatten())
        .ok_or("storage_error")?;
    let compact = win.state::<Trial>().compact.load(Ordering::Relaxed);
    let (panel, tail) = logic::bubble(rect, to_screen(&monitor), compact);
    if native::window_rect(win) != Some(panel) {
        native::place(win, panel);
    }
    Ok(tail)
}

pub fn follow(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("trial") {
        if let Ok(tail) = position(&win) {
            let _ = win.emit("trial://bubble", tail);
        }
    }
}

#[tauri::command]
pub async fn trial_bubble(win: WebviewWindow, compact: bool) -> Result<logic::Tail> {
    authorize(&win)?;
    win.state::<Trial>()
        .compact
        .store(compact, Ordering::Relaxed);
    position(&win)
}

#[tauri::command]
pub async fn trial_close(win: WebviewWindow) -> Result<()> {
    authorize(&win)?;
    win.close().map_err(|_| "storage_error")
}

pub fn show(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("trial") {
        let _ = win.unminimize();
        follow(app);
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.emit("trial://home", ());
        return;
    }
    let Ok(dir) = app.path().app_local_data_dir() else {
        return;
    };
    let trial = app.state::<Trial>();
    let mut slot = trial.store.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return;
    }
    *slot = Some(Arc::new(Store::new(dir.join("trial-v1.vault"))));
    trial
        .compact
        .store(app.state::<AiState>().has_key(), Ordering::Relaxed);
    drop(slot);
    // Creating another WebView2 from a blocking Windows callback can deadlock.
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let built = WebviewWindowBuilder::new(&app, "trial", WebviewUrl::App("trial.html".into()))
            .title("안도미 · 메뉴")
            .inner_size(460., 624.)
            .visible(false)
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .always_on_top(true)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .on_navigation(local)
            .disable_drag_drop_handler()
            .build();
        if let Ok(win) = built {
            // Do not flash an unpositioned window over the desktop.
            follow(&app);
            let _ = win.show();
            let _ = win.set_focus();
            log(&app, "opened");
        } else {
            close_store(&app);
            log(&app, "open failed");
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
        .store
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
