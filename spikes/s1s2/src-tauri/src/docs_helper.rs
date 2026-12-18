//! The panel cannot submit an arbitrary message or open arbitrary files.
use crate::{
    trial,
    trial_ai::{self, AiState},
};
use andomi_docfmt::{
    exec,
    layout::Cover,
    md,
    revert::History,
    template::{self, PreviewStore},
    DocError, HwpDriver, HwpState, HwpStatus, LoadedRules, RulesSource,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::Read,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
        Arc, Mutex, MutexGuard, OnceLock,
    },
};
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
#[cfg(windows)]
use {andomi_docfmt::HwpError, std::time::Duration};
#[cfg(windows)]
mod tracking;
type Result<T> = std::result::Result<T, &'static str>;
const LABEL: &str = "docpanel";
#[derive(Default)]
struct Consent {
    previews: PreviewStore,
    epoch: u64,
}
impl Consent {
    fn cancel(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.previews.clear();
    }
    fn current(&self, epoch: u64) -> Result<()> {
        if self.epoch == epoch {
            Ok(())
        } else {
            Err("cancelled")
        }
    }
}
#[derive(Default)]
pub struct Panel {
    opening: AtomicBool,
    expanded: AtomicBool,
    lifetime: AtomicU64,
    session: AtomicU64,
    consent: Mutex<Consent>,
    history: Mutex<Arc<Mutex<History>>>,
    rules: OnceLock<LoadedRules>,
    #[cfg(windows)]
    sta: crate::hwp_com::HwpSta,
    #[cfg(windows)]
    dock: Mutex<tracking::Dock>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn panel(app: &AppHandle) -> &Panel {
    app.state::<Panel>().inner()
}
fn local(url: &tauri::Url) -> bool {
    trial::page(url, "/docpanel.html")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}
fn allowed(label: &str, url: &tauri::Url) -> bool {
    label == LABEL && local(url)
}
fn authorize(win: &WebviewWindow) -> Result<&Panel> {
    if win.url().is_ok_and(|url| allowed(win.label(), &url)) {
        Ok(panel(win.app_handle()))
    } else {
        Err("locked")
    }
}
fn emit(app: &AppHandle, name: &str, payload: Value) {
    let _ = app.emit_to(EventTarget::webview_window(LABEL), name, payload);
}
impl Panel {
    fn rules(&self, app: &AppHandle) -> &LoadedRules {
        self.rules.get_or_init(|| {
            let contents = app.path().app_local_data_dir().ok().and_then(|dir| {
                let file = match std::fs::File::open(dir.join("docs-rules.json")) {
                    Ok(file) => file,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
                    Err(_) => return Some(String::new()),
                };
                let mut text = String::new();
                if file
                    .take(andomi_docfmt::rules::MAX_USER_RULES_BYTES as u64 + 1)
                    .read_to_string(&mut text)
                    .is_err()
                {
                    text.clear()
                }
                Some(text)
            });
            andomi_docfmt::load_rules(contents.as_deref())
        })
    }
    fn revoke(&self) {
        self.session.fetch_add(1, SeqCst);
        lock(&self.consent).cancel();
        // Never wait for a COM call while handling lock or destruction.
        *lock(&self.history) = Arc::default();
        #[cfg(windows)]
        self.sta.reset();
    }
}
pub fn clear(app: &AppHandle) {
    panel(app).revoke();
    emit(app, "docs://cleared", Value::Null);
    if app.get_webview_window(LABEL).is_some() {
        emit(
            app,
            "docs://status",
            status_payload(
                app,
                HwpStatus {
                    hwp: HwpState::NotRunning,
                    version: None,
                    security_module: false,
                },
            ),
        );
    }
}
#[tauri::command]
pub async fn docs_show(win: WebviewWindow) -> Result<&'static str> {
    trial::authorize(&win)?;
    let app = win.app_handle().clone();
    // No personal key, no panel: the bubble only offers key registration.
    if !app.state::<AiState>().has_key() {
        return Err("invalid_key");
    }
    let p = panel(&app);
    if p.opening.swap(true, SeqCst) {
        return Ok("ok");
    }
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || open(&worker))
        .await
        .unwrap_or(Err("hwp_failed"));
    p.opening.store(false, SeqCst);
    result
}
fn open(app: &AppHandle) -> Result<&'static str> {
    let p = panel(app);
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        #[cfg(windows)]
        p.sta.reset();
        refresh(app);
        return Ok("ok");
    }
    p.expanded.store(false, SeqCst);
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("docpanel.html".into()))
        .title("안도미 · 공문서 도우미")
        .inner_size(56., 440.)
        .visible(false)
        .decorations(false)
        .shadow(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .on_navigation(local)
        .disable_drag_drop_handler()
        .build()
        .map_err(|_| "hwp_failed")?;
    let handle = app.clone();
    p.lifetime.fetch_add(1, SeqCst);
    win.on_window_event(move |e| {
        if matches!(e, WindowEvent::Destroyed) {
            let p = panel(&handle);
            p.lifetime.fetch_add(1, SeqCst);
            p.revoke();
        }
    });
    let _ = win.center();
    #[cfg(windows)]
    tracking::start(&win);
    let _ = win.show();
    let _ = win.set_focus();
    Ok("ok")
}
/// Closes the panel after the key was deleted.
pub fn dismiss(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.destroy();
    }
}
#[tauri::command]
pub async fn docs_close(win: WebviewWindow) -> Result<&'static str> {
    authorize(&win)?.revoke();
    win.destroy().map_err(|_| "hwp_failed")?;
    Ok("ok")
}

fn status(app: &AppHandle) -> Result<Value> {
    let p = panel(app);
    #[cfg(windows)]
    let query = p.sta.call(Duration::from_secs(10), |d| {
        d.status().map_err(HwpError::code)
    });
    #[cfg(not(windows))]
    let query: Result<HwpStatus> = {
        let _ = p;
        Err("hwp_not_installed")
    };
    let info = query.unwrap_or_else(|code| HwpStatus {
        hwp: match code {
            "hwp_not_installed" => HwpState::NotInstalled,
            "hwp_busy" => HwpState::Busy,
            "hwp_readonly" => HwpState::Readonly,
            _ => HwpState::NotRunning,
        },
        version: None,
        security_module: false,
    });
    Ok(status_payload(app, info))
}
fn status_payload(app: &AppHandle, info: HwpStatus) -> Value {
    let p = panel(app);
    let mut value = json!({"hwp":info.hwp,"securityModule":if info.security_module{"registered"}else{"absent"},
        "mode":if p.expanded.load(SeqCst){"expanded"}else{"compact"},
        "ai":if app.state::<AiState>().has_key(){"saved"}else{"none"},
        "rules":p.rules(app).source});
    if let Some(version) = info.version {
        value["version"] = json!(version)
    }
    value
}
fn refresh(app: &AppHandle) {
    let app = app.clone();
    let p = panel(&app);
    let life = p.lifetime.load(SeqCst);
    let epoch = p.session.load(SeqCst);
    if app.get_webview_window(LABEL).is_none() {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let p = panel(&app);
        if p.lifetime.load(SeqCst) != life || p.session.load(SeqCst) != epoch {
            return;
        }
        if let Ok(s) = status(&app) {
            if p.lifetime.load(SeqCst) == life && p.session.load(SeqCst) == epoch {
                emit(&app, "docs://status", s)
            }
        }
    });
}
pub fn key_changed(app: &AppHandle) {
    lock(&panel(app).consent).cancel();
    refresh(app)
}
async fn query(win: WebviewWindow, reconnect: bool) -> Result<Value> {
    let p = authorize(&win)?;
    #[cfg(windows)]
    if reconnect {
        p.sta.reset()
    }
    #[cfg(not(windows))]
    let _ = (p, reconnect);
    tauri::async_runtime::spawn_blocking(move || status(win.app_handle()))
        .await
        .map_err(|_| "hwp_failed")?
}
#[tauri::command]
pub async fn docs_status(win: WebviewWindow) -> Result<Value> {
    query(win, false).await
}
#[tauri::command]
pub async fn docs_reconnect(win: WebviewWindow) -> Result<Value> {
    let s = query(win.clone(), true).await?;
    emit(win.app_handle(), "docs://status", s.clone());
    match s["hwp"].as_str() {
        Some("not_installed") => Err("hwp_not_installed"),
        Some("not_running") => Err("hwp_not_running"),
        _ => Ok(s),
    }
}
#[tauri::command]
pub async fn docs_layout(win: WebviewWindow, mode: String, drag: Option<bool>) -> Result<Value> {
    let p = authorize(&win)?;
    let expanded = match mode.as_str() {
        "compact" => false,
        "expanded" => true,
        _ => return Err("invalid_input"),
    };
    p.expanded.store(expanded, SeqCst);
    if drag == Some(true) {
        #[cfg(windows)]
        {
            lock(&p.dock).dragging = true;
        }
        win.start_dragging().map_err(|_| "hwp_failed")?;
    }
    #[cfg(windows)]
    let side = tracking::position(&win, true)?;
    #[cfg(not(windows))]
    let side = "inside";
    Ok(json!({"side":side}))
}
fn logo_size(_width: f64) -> Option<andomi_docfmt::SizeHu> {
    #[cfg(windows)]
    return crate::hwp_com::logo_size(_width);
    #[cfg(not(windows))]
    None
}
#[tauri::command]
pub async fn docs_rules(win: WebviewWindow) -> Result<Value> {
    let loaded = authorize(&win)?.rules(win.app_handle());
    let summary = loaded.rules.summary();
    let mut value = json!({"name":summary.name,"levels":summary.levels,
        "source":if loaded.source==RulesSource::User{"user"}else{"default"},
        "logoAvailable":loaded.rules.cover.logo.use_logo && logo_size(loaded.rules.cover.logo.width_mm).is_some()});
    if let Some(w) = loaded.warning {
        value["warning"] = json!(w)
    }
    Ok(value)
}

// Reject stale completions even if a blocking call outlives its window.
async fn run<T: Send + 'static>(
    win: &WebviewWindow,
    seconds: u64,
    edit: bool,
    job: impl FnOnce(&mut dyn HwpDriver) -> Result<T> + Send + 'static,
) -> Result<T> {
    let p = authorize(win)?;
    let session = p.session.load(SeqCst);
    let handle = win.app_handle().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let p = panel(&handle);
        if p.session.load(SeqCst) != session {
            return Err("locked");
        }
        #[cfg(windows)]
        {
            if p.sta.hwnd() == 0 {
                return Err("hwp_not_running");
            }
            let handle = handle.clone();
            p.sta.call(Duration::from_secs(seconds), move |driver| {
                if panel(&handle).session.load(SeqCst) != session {
                    return Err("locked");
                }
                if edit {
                    match driver.status().map_err(HwpError::code)?.hwp {
                        HwpState::Connected => (),
                        HwpState::Readonly => return Err("hwp_readonly"),
                        HwpState::Busy => return Err("hwp_busy"),
                        _ => return Err("hwp_not_running"),
                    }
                }
                job(driver)
            })
        }
        #[cfg(not(windows))]
        {
            let _ = (seconds, job, edit);
            Err("hwp_not_installed")
        }
    })
    .await
    .map_err(|_| "hwp_failed")?;
    if p.session.load(SeqCst) != session {
        return Err("locked");
    }
    #[cfg(windows)]
    if edit && result.is_ok() {
        tracking::focus(win, p.sta.hwnd());
    }
    if matches!(result, Err("hwp_busy" | "hwp_not_running" | "hwp_readonly")) {
        refresh(win.app_handle())
    }
    result
}
#[tauri::command]
pub async fn docs_bullet(win: WebviewWindow, level: String) -> Result<Value> {
    let rules = authorize(&win)?.rules(win.app_handle()).rules.clone();
    let count = run(&win, 10, true, move |d| {
        exec::bullet(d, &rules, &level).map_err(DocError::code)
    })
    .await?;
    Ok(json!({"paragraphs":count}))
}
#[tauri::command]
pub async fn docs_cover(
    win: WebviewWindow,
    title: String,
    subtitle: Option<String>,
    date: String,
    org: Option<String>,
    logo: bool,
    confirmed: Option<bool>,
) -> Result<Value> {
    let rules = authorize(&win)?.rules(win.app_handle()).rules.clone();
    let logo = if logo {
        logo_size(rules.cover.logo.width_mm)
    } else {
        None
    };
    let cover = Cover {
        title,
        subtitle,
        date,
        org,
        logo,
    };
    let result = run(&win, 60, true, move |d| {
        if confirmed != Some(true) && exec::same_title(d, &cover.title).map_err(DocError::code)? {
            return Err("duplicate_title");
        }
        exec::cover(d, &rules, &cover).map_err(DocError::code)
    })
    .await?;
    Ok(json!({"logo":result}))
}
fn check(win: &WebviewWindow, markdown: &str) -> Result<md::CheckResult> {
    let rules = &authorize(win)?.rules(win.app_handle()).rules;
    if markdown.chars().count() > md::MAX_CHARS {
        return Err("too_large");
    }
    Ok(md::parse(markdown, rules).check())
}
#[tauri::command]
pub async fn docs_md_check(win: WebviewWindow, markdown: String) -> Result<md::CheckResult> {
    check(&win, &markdown)
}
#[tauri::command]
pub async fn docs_md_import(win: WebviewWindow) -> Result<Value> {
    let markdown = run(&win, 10, false, |d| exec::import(d).map_err(DocError::code)).await?;
    Ok(json!({"markdown":markdown}))
}
#[tauri::command]
pub async fn docs_md_apply(
    win: WebviewWindow,
    markdown: String,
    target: String,
) -> Result<exec::Applied> {
    let p = authorize(&win)?;
    let rules = p.rules(win.app_handle()).rules.clone();
    let history = lock(&p.history).clone();
    run(&win, 60, true, move |d| {
        exec::apply(d, &rules, &mut lock(&history), &markdown, &target).map_err(DocError::code)
    })
    .await
}
#[tauri::command]
pub async fn docs_md_revert(
    win: WebviewWindow,
    write: bool,
) -> Result<andomi_docfmt::revert::Reverted> {
    let p = authorize(&win)?;
    let rules = p.rules(win.app_handle()).rules.clone();
    let history = lock(&p.history).clone();
    run(&win, 60, write, move |d| {
        exec::revert(d, &rules, &mut lock(&history), write).map_err(DocError::code)
    })
    .await
}
#[tauri::command]
pub async fn docs_templates(win: WebviewWindow) -> Result<Vec<template::Template>> {
    authorize(&win)?;
    Ok(template::templates())
}
#[tauri::command]
pub async fn docs_ai_preview(
    win: WebviewWindow,
    template_id: String,
    fields: HashMap<String, String>,
    include_selection: bool,
) -> Result<template::Preview> {
    let p = authorize(&win)?;
    if !win.state::<AiState>().has_key() {
        return Err("invalid_key");
    }
    let epoch = {
        let mut consent = lock(&p.consent);
        consent.cancel();
        consent.epoch
    };
    let selection = if include_selection {
        Some(run(&win, 10, false, |d| exec::import(d).map_err(DocError::code)).await?)
    } else {
        None
    };
    let mut consent = lock(&p.consent);
    consent.current(epoch)?;
    consent
        .previews
        .preview(&template_id, &fields, selection.as_deref())
        .map_err(DocError::code)
}
#[tauri::command]
pub async fn docs_ai_cancel(win: WebviewWindow) -> Result<&'static str> {
    lock(&authorize(&win)?.consent).cancel();
    Ok("ok")
}
#[tauri::command]
pub async fn docs_ai_send(
    win: WebviewWindow,
    preview_id: String,
    confirmed: bool,
) -> Result<Value> {
    let p = authorize(&win)?;
    let (epoch, id, message) = {
        let mut consent = lock(&p.consent);
        let (id, message) = consent
            .previews
            .take(&preview_id, confirmed)
            .map_err(DocError::code)?;
        (consent.epoch, id, message)
    };
    let app = win.app_handle().clone();
    let reply = trial_ai::document(app.clone(), message, move || {
        lock(&panel(&app).consent).current(epoch).is_ok()
    })
    .await;
    lock(&p.consent).current(epoch)?;
    let answer = reply?;
    if id == "cover-title" {
        return Ok(json!({"candidates":template::candidates(&answer).map_err(DocError::code)?}));
    }
    let markdown = template::clean_response(&answer);
    if markdown.is_empty() {
        return Err("invalid_response");
    }
    let result = check(&win, &markdown)?;
    Ok(json!({"markdown":markdown,"check":result}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_requires_label_origin_and_exact_page() {
        for url in [
            "http://tauri.localhost/docpanel.html",
            "tauri://localhost/docpanel.html",
            "https://tauri.localhost/docpanel.html",
        ] {
            let url = tauri::Url::parse(url).unwrap();
            assert!(allowed("docpanel", &url));
            for label in ["pet", "trial", "calendar", ""] {
                assert!(!allowed(label, &url));
            }
        }
        for url in [
            "http://tauri.localhost/trial.html",
            "http://tauri.localhost:9999/docpanel.html",
            "https://tauri.localhost.evil.test/docpanel.html",
            "file:///docpanel.html",
            "https://evil.test/docpanel.html",
        ] {
            assert!(!allowed("docpanel", &tauri::Url::parse(url).unwrap()));
        }
    }
    fn preview(store: &mut PreviewStore) -> template::Preview {
        store
            .preview(
                "cover-title",
                &HashMap::from([("title".into(), "검증 전용".into())]),
                None,
            )
            .unwrap()
    }
    #[test]
    fn only_a_confirmed_unused_preview_can_reach_transport() {
        let mut store = PreviewStore::default();
        let rejected = preview(&mut store);
        let mut requests = Vec::new();
        let mut send = |s: &mut PreviewStore, id: &str, confirmed: bool| -> Result<()> {
            let (_, message) = s.take(id, confirmed).map_err(DocError::code)?;
            requests.push(message);
            Ok(())
        };
        assert_eq!(
            send(&mut store, &rejected.preview_id, false),
            Err("cancelled")
        );
        assert_eq!(
            send(&mut store, &rejected.preview_id, true),
            Err("preview_expired")
        );
        let approved = preview(&mut store);
        send(&mut store, &approved.preview_id, true).unwrap();
        assert_eq!(
            send(&mut store, &approved.preview_id, true),
            Err("preview_expired")
        );
        assert_eq!(requests, vec![approved.message]);
    }
    #[test]
    fn revocation_invalidates_history_pending_and_in_flight_data() {
        let p = Panel::default();
        let old = lock(&p.history).clone();
        let epoch = lock(&p.consent).epoch;
        let token = preview(&mut lock(&p.consent).previews);
        p.revoke();
        assert!(!Arc::ptr_eq(&old, &lock(&p.history)));
        let mut consent = lock(&p.consent);
        assert_eq!(consent.current(epoch), Err("cancelled"));
        assert_eq!(
            consent.previews.take(&token.preview_id, true),
            Err(DocError::PreviewExpired)
        );
    }
}
