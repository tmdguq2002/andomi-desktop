use crate::assist::{self, Upcoming};
use crate::prefs::{Settings, REMIND_CHOICES};
use crate::trial_ai::AiState;
use crate::trial_store::{Request, Result, Store, View, Windows};
use crate::{logic, native, to_screen};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

const CHANGED: &str = "calendar://changed";

#[derive(Default)]
pub struct Trial {
    windows: Mutex<Windows>,
    compact: AtomicBool,
    /// Copy of the unlocked schedules for reminders. Emptied with the session.
    upcoming: Mutex<Vec<Upcoming>>,
    /// Reminders waiting for the bubble to pick them up.
    notices: Mutex<Vec<(String, i64)>>,
}

pub(crate) fn page(url: &tauri::Url, path: &str) -> bool {
    matches!(
        (url.scheme(), url.host_str()),
        ("http" | "https", Some("tauri.localhost")) | ("tauri", Some("localhost"))
    ) && url.path() == path
}

fn local(url: &tauri::Url) -> bool {
    page(url, "/trial.html")
}

fn calendar_local(url: &tauri::Url) -> bool {
    page(url, "/calendar.html")
}

fn authorize_calendar(win: &WebviewWindow) -> Result<()> {
    if win.label() == "calendar" && win.url().is_ok_and(|url| calendar_local(&url)) {
        Ok(())
    } else {
        Err("locked")
    }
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

fn windows(app: &AppHandle) -> MutexGuard<'_, Windows> {
    app.state::<Trial>()
        .inner()
        .windows
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn release(app: &AppHandle, label: &str) {
    let mut windows = windows(app);
    windows.release(label);
    if windows.current().is_err() {
        forget_schedules(app);
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn forget_schedules(app: &AppHandle) {
    let trial = app.state::<Trial>();
    lock(&trial.upcoming).clear();
    lock(&trial.notices).clear();
}

/// Records the schedules only while `store` is still the live session. The
/// windows guard is held while writing, and lock/clear forget again after
/// replacing the store, so a late result can never bring back a wiped copy.
fn remember(app: &AppHandle, store: &Arc<Store>, view: &View) {
    let windows = windows(app);
    if windows.check(store).is_ok() {
        *lock(&app.state::<Trial>().upcoming) = view.upcoming().unwrap_or_default();
    }
}

/// Body-less: the receiving window reads its own state with its own command.
fn changed(app: &AppHandle, label: &str) {
    if app.get_webview_window(label).is_some() {
        let _ = app.emit_to(EventTarget::webview_window(label), CHANGED, ());
    }
}

fn dismiss(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.hide();
        let _ = window.destroy();
    }
}

pub fn clear(app: &AppHandle) {
    forget_schedules(app);
    app.state::<AiState>().clear();
    crate::docs_helper::clear(app);
    windows(app).clear();
    forget_schedules(app);
    dismiss(app, "calendar");
    dismiss(app, "trial");
}

// Revocation invalidates pending vault operations and gives the still-open
// window a fresh, locked store. No old completion may republish its session.
pub fn lock_session(app: &AppHandle) {
    forget_schedules(app);
    app.state::<AiState>().clear();
    crate::docs_helper::clear(app);
    windows(app).lock_session();
    forget_schedules(app);
    dismiss(app, "calendar");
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
    let Some(store) = windows(app).open_trial(dir.join("trial-v1.vault")) else {
        return;
    };
    app.state::<Trial>()
        .compact
        .store(app.state::<AiState>().has_key(), Ordering::Relaxed);
    // Creating another WebView2 from a blocking Windows callback can deadlock.
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let built = WebviewWindowBuilder::new(&app, "trial", WebviewUrl::App("trial.html".into()))
            .title("안도미 · 메뉴")
            .inner_size(460., 660.)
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
            // Idle or quit may have disposed the session while building. The
            // `Destroyed` event of this window releases its reservation.
            if windows(&app).check(&store).is_err() {
                let _ = win.destroy();
                return;
            }
            // Do not flash an unpositioned window over the desktop.
            follow(&app);
            let _ = win.show();
            let _ = win.set_focus();
            log(&app, "opened");
        } else {
            release(&app, "trial");
            log(&app, "open failed");
        }
    });
}

pub fn cleanup(win: &tauri::Window, event: &WindowEvent) {
    if matches!(win.label(), "trial" | "calendar") && matches!(event, WindowEvent::Destroyed) {
        release(win.app_handle(), win.label());
        log(
            win.app_handle(),
            if win.label() == "trial" {
                "closed"
            } else {
                "calendar closed"
            },
        );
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
    let store = windows(win.app_handle()).current()?;
    if !locking && !win.state::<AiState>().has_key() {
        return Err("invalid_key");
    }
    let notify = matches!(
        request,
        Request::Complete(..) | Request::Add(..) | Request::Import(..)
    );
    let session = store.clone();
    let view = tauri::async_runtime::spawn_blocking(move || store.execute(request, choose))
        .await
        .map_err(|_| "storage_error")??;
    remember(win.app_handle(), &session, &view);
    if notify {
        changed(win.app_handle(), "calendar");
    }
    Ok(view)
}

#[tauri::command]
pub async fn schedule_complete(win: WebviewWindow, id: String, completed: bool) -> Result<View> {
    let request = Request::Complete(id, completed);
    if win.label() == "calendar" {
        calendar_run(win, request).await
    } else {
        run(win, request).await
    }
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

// Desktop calendar. It shares the bubble's store and never reaches the AI, the
// key or the file system.

fn place_calendar(app: &AppHandle, win: &WebviewWindow) {
    let monitor = app.get_webview_window("pet").and_then(|pet| {
        pet.current_monitor()
            .ok()
            .flatten()
            .or_else(|| pet.primary_monitor().ok().flatten())
    });
    match monitor {
        Some(monitor) => {
            let rect = logic::calendar(&to_screen(&monitor));
            // The first move may change the window's display scale and size.
            native::place(win, rect);
            native::place(win, rect);
        }
        None => {
            let _ = win.center();
        }
    }
}

#[tauri::command]
pub async fn calendar_show(win: WebviewWindow) -> Result<&'static str> {
    authorize(&win)?;
    let app = win.app_handle().clone();
    if !app.state::<AiState>().has_key() {
        return Err("invalid_key");
    }
    let store = windows(&app).current()?;
    if let Some(calendar) = app.get_webview_window("calendar") {
        store.require_unlocked()?;
        let _ = calendar.unminimize();
        let _ = calendar.show();
        let _ = calendar.set_focus();
        return Ok("ok");
    }
    windows(&app).reserve_calendar(&store)?;
    // Async commands may create windows without blocking the event loop.
    let built =
        WebviewWindowBuilder::new(&app, "calendar", WebviewUrl::App("calendar.html".into()))
            .title("안도미 · 바탕화면 달력")
            .inner_size(1000., 680.)
            .visible(false)
            .always_on_top(false)
            .resizable(true)
            .on_navigation(calendar_local)
            .disable_drag_drop_handler()
            .build();
    let Ok(calendar) = built else {
        release(&app, "calendar");
        log(&app, "calendar open failed");
        return Err("storage_error");
    };
    // A lock, key deletion, idle or quit while building replaced or removed
    // the store. The `Destroyed` event releases the reservation.
    if windows(&app).check(&store).is_err() {
        let _ = calendar.destroy();
        return Err("locked");
    }
    place_calendar(&app, &calendar);
    let _ = calendar.show();
    let _ = calendar.set_focus();
    log(&app, "calendar opened");
    Ok("ok")
}

async fn calendar_run(win: WebviewWindow, request: Request) -> Result<View> {
    authorize_calendar(&win)?;
    let store = windows(win.app_handle()).current()?;
    if !win.state::<AiState>().has_key() {
        return Err("invalid_key");
    }
    let notify = matches!(request, Request::Complete(..) | Request::Add(..));
    // Status and Add never pick a file.
    let session = store.clone();
    let view = tauri::async_runtime::spawn_blocking(move || {
        store.execute(request, |_| Err("storage_error"))
    })
    .await
    .map_err(|_| "storage_error")??
    .unlocked()?;
    remember(win.app_handle(), &session, &view);
    if notify {
        changed(win.app_handle(), "trial");
    }
    Ok(view)
}

#[tauri::command]
pub async fn calendar_status(win: WebviewWindow) -> Result<View> {
    calendar_run(win, Request::Status).await
}

#[tauri::command]
pub async fn calendar_add(win: WebviewWindow, title: String, start_at: String) -> Result<View> {
    calendar_run(win, Request::Add(title, start_at)).await
}

/// Drops the in-memory copy of the personal key (the key saved in the Windows
/// Credential Manager stays), locks the store and closes both windows so no
/// schedule stays visible in the bubble.
#[tauri::command]
pub async fn calendar_lock(win: WebviewWindow) -> Result<&'static str> {
    authorize_calendar(&win)?;
    let app = win.app_handle().clone();
    lock_session(&app);
    dismiss(&app, "trial");
    Ok("ok")
}

// Reminders. They only run while a session is unlocked, because the titles
// and times exist only inside the vault. The settings file keeps the lead time
// and hashes of reminders already shown, never a title or a time.

#[cfg(windows)]
fn toast() -> windows::core::Result<()> {
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    // SAFETY: this is the dedicated reminder thread. Release its apartment
    // after the notification objects have been dropped on this same thread.
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let result = show_toast();
    unsafe {
        RoUninitialize();
    }
    result
}
#[cfg(windows)]
fn show_toast() -> windows::core::Result<()> {
    use windows::{
        core::HSTRING,
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
    };
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(r#"<toast><visual><binding template="ToastGeneric"><text>안도미 일정 알림</text><text>말풍선에서 일정을 확인하세요.</text></binding></visual><audio src="ms-winsoundevent:Notification.Default"/></toast>"#))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
        "kr.or.auc.andomi.spike-s1s2",
    ))?
    .Show(&ToastNotification::CreateToastNotification(&xml)?)
}
/// Called by the reminder thread every few seconds.
pub fn remind(app: &AppHandle) {
    let settings = app.state::<Settings>();
    let prefs = settings.get();
    let Some(minutes) = prefs.remind_minutes else {
        return;
    };
    let trial = app.state::<Trial>();
    let items = lock(&trial.upcoming);
    let due: Vec<(Upcoming, i64)> =
        assist::due(jiff::Timestamp::now(), &items, minutes, &prefs.fired)
            .into_iter()
            .map(|(item, left)| (item.clone(), left))
            .collect();
    if due.is_empty() {
        return;
    }
    settings.record(|p| {
        for (item, _) in &due {
            p.mark_fired(assist::reminder_key(item));
        }
    });
    lock(&trial.notices).extend(due.iter().map(|(item, left)| (item.id.clone(), *left)));
    drop(items);
    #[cfg(windows)]
    if toast().is_err() {
        // SAFETY: fixed system sound, no pointers.
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0x40);
        }
    }
    log(app, "reminder");
    match app.get_webview_window("trial") {
        // Keep whatever the user is typing; the page shows the reminder on top.
        Some(win) => {
            let _ = win.unminimize();
            follow(app);
            let _ = win.show();
            let _ = win.emit("trial://reminder", ());
        }
        // The new page takes the reminders when it loads.
        None => show(app),
    }
}

#[tauri::command]
pub async fn reminder_take(win: WebviewWindow) -> Result<Vec<Value>> {
    authorize(&win)?;
    // Resolve queued IDs only against the current unlocked, incomplete set.
    let trial = win.state::<Trial>();
    let items = lock(&trial.upcoming);
    let queued = std::mem::take(&mut *lock(&trial.notices));
    let pending: std::collections::HashMap<_, _> = queued.into_iter().collect();
    Ok(items
        .iter()
        .filter_map(|item| {
            let left = pending.get(&item.id)?;
            Some(json!({"title":item.title,"startAt":item.start_at,"minutesLeft":left}))
        })
        .collect())
}

#[tauri::command]
pub async fn reminder_get(win: WebviewWindow) -> Result<Option<u32>> {
    authorize(&win)?;
    Ok(win.state::<Settings>().get().remind_minutes)
}

/// `None` turns reminders off; otherwise one of 0, 5, 10, 15, 30, 60 minutes.
#[tauri::command]
pub async fn reminder_set(win: WebviewWindow, minutes: Option<u32>) -> Result<Option<u32>> {
    authorize(&win)?;
    if minutes.is_some_and(|m| !REMIND_CHOICES.contains(&m)) {
        return Err("invalid_input");
    }
    win.state::<Settings>()
        .update(|p| p.remind_minutes = minutes)
        .map(|p| p.remind_minutes)
}
