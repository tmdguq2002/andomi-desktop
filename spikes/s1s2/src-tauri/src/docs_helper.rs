//! The panel cannot submit an arbitrary message or open arbitrary files.
//! Documents are files: (a) markdown → a new HWPX, (b) an opened HWP/HWPX
//! restyled and saved under another name (docs/design/rhwp-migration.md).
use crate::{
    trial,
    trial_ai::{self, AiState},
};
use andomi_docfmt::{
    layout::{self, Cover},
    md,
    template::{self, PreviewStore},
    DocError, DocOp, LoadedRules, RulesSource,
};
use andomi_hwpdoc::Format;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::Read,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
        Mutex, MutexGuard, OnceLock,
    },
};
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
mod file;
mod logo;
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
/// The file opened for (b). Only the bytes read once; no document object.
#[derive(Clone)]
struct Opened {
    path: PathBuf,
    name: String,
    format: Format,
    bytes: Vec<u8>,
}
#[derive(Default)]
pub struct Panel {
    opening: AtomicBool,
    lifetime: AtomicU64,
    session: AtomicU64,
    consent: Mutex<Consent>,
    opened: Mutex<Option<Opened>>,
    rules: OnceLock<LoadedRules>,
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
        *lock(&self.opened) = None;
    }
}
pub fn clear(app: &AppHandle) {
    panel(app).revoke();
    emit(app, "docs://cleared", Value::Null);
    refresh(app);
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
        refresh(app);
        return Ok("ok");
    }
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("docpanel.html".into()))
        .title("안도미 · 공문서 도우미")
        .inner_size(400., 660.)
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
    match win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten())
    {
        Some(monitor) => {
            let rect = crate::logic::docpanel(&crate::to_screen(&monitor));
            // The first move may change the window's display scale and size.
            crate::native::place(&win, rect);
            crate::native::place(&win, rect);
        }
        None => {
            let _ = win.center();
        }
    }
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
    win.destroy().map_err(|_| "save_failed")?;
    Ok("ok")
}
#[tauri::command]
pub async fn docs_drag(win: WebviewWindow) -> Result<&'static str> {
    authorize(&win)?;
    win.start_dragging().map_err(|_| "locked")?;
    Ok("ok")
}

fn status(app: &AppHandle) -> Value {
    let p = panel(app);
    let file = lock(&p.opened)
        .as_ref()
        .map(|o| json!({"name":o.name,"format":o.format.as_str()}));
    json!({"ai":if app.state::<AiState>().has_key(){"saved"}else{"none"},
        "rules":p.rules(app).source,"file":file})
}
fn refresh(app: &AppHandle) {
    if app.get_webview_window(LABEL).is_some() {
        emit(app, "docs://status", status(app))
    }
}
pub fn key_changed(app: &AppHandle) {
    lock(&panel(app).consent).cancel();
    refresh(app)
}
#[tauri::command]
pub async fn docs_status(win: WebviewWindow) -> Result<Value> {
    authorize(&win)?;
    Ok(status(win.app_handle()))
}
#[tauri::command]
pub async fn docs_rules(win: WebviewWindow) -> Result<Value> {
    let loaded = authorize(&win)?.rules(win.app_handle());
    let summary = loaded.rules.summary();
    let mut value = json!({"name":summary.name,"levels":summary.levels,
        "source":if loaded.source==RulesSource::User{"user"}else{"default"},
        "logoAvailable":loaded.rules.cover.logo.use_logo && logo::size(loaded.rules.cover.logo.width_mm).is_some()});
    if let Some(w) = loaded.warning {
        value["warning"] = json!(w)
    }
    Ok(value)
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

#[derive(Deserialize)]
pub struct CoverInput {
    title: String,
    subtitle: Option<String>,
    date: String,
    org: Option<String>,
    logo: bool,
}
/// Cover ops and the logo to place, if any.
fn cover_ops(
    loaded: &LoadedRules,
    cover: Option<CoverInput>,
) -> Result<(Vec<DocOp>, Option<andomi_hwpdoc::Logo>)> {
    let Some(c) = cover else {
        return Ok((Vec::new(), None));
    };
    let rules = &loaded.rules;
    let logo = (c.logo && rules.cover.logo.use_logo)
        .then(|| logo::load(rules.cover.logo.width_mm))
        .flatten();
    let cover = Cover {
        title: c.title,
        subtitle: c.subtitle,
        date: c.date,
        org: c.org,
        logo: logo.as_ref().map(|l| andomi_docfmt::SizeHu {
            width: l.width_hu as i32,
            height: l.height_hu as i32,
        }),
    };
    let ops = layout::cover(&cover, rules).map_err(DocError::code)?;
    Ok((ops, logo))
}
/// Runs dialogs and file work off the main thread; a lock, timeout or
/// closed window in the meantime discards the result.
async fn blocking<T: Send + 'static>(
    win: &WebviewWindow,
    job: impl FnOnce(&WebviewWindow) -> Result<T> + Send + 'static,
) -> Result<T> {
    let p = authorize(win)?;
    let session = p.session.load(SeqCst);
    let worker = win.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        if panel(worker.app_handle()).session.load(SeqCst) != session {
            return Err("locked");
        }
        job(&worker)
    })
    .await
    .map_err(|_| "save_failed")?;
    if p.session.load(SeqCst) != session {
        return Err("locked");
    }
    result
}
fn still(win: &WebviewWindow, session: u64) -> Result<()> {
    if panel(win.app_handle()).session.load(SeqCst) == session {
        Ok(())
    } else {
        Err("locked")
    }
}
#[tauri::command]
pub async fn docs_md_save(
    win: WebviewWindow,
    markdown: String,
    cover: Option<CoverInput>,
) -> Result<Value> {
    let p = authorize(&win)?;
    let loaded = p.rules(win.app_handle());
    if markdown.chars().count() > md::MAX_CHARS {
        return Err("too_large");
    }
    let parsed = md::parse(&markdown, &loaded.rules);
    if !parsed.ok() {
        return Err("invalid_markdown");
    }
    let title = parsed.blocks.iter().find_map(|b| match b {
        md::Block::Title { runs } => Some(runs.iter().map(|r| r.text.as_str()).collect::<String>()),
        _ => None,
    });
    let (mut ops, logo) = cover_ops(loaded, cover)?;
    ops.extend(layout::plan(&parsed.blocks, &loaded.rules));
    let rules = loaded.rules.clone();
    let session = p.session.load(SeqCst);
    let original = lock(&p.opened).as_ref().map(|o| o.path.clone());
    blocking(&win, move |win| {
        let name = format!(
            "{}.hwpx",
            file::sanitize(title.as_deref().unwrap_or("공문서"))
        );
        let path = file::with_ext(
            file::pick_save(win, None, &name, Format::Hwpx)?,
            Format::Hwpx,
        );
        if original.is_some_and(|o| file::same_file(&o, &path)) {
            return Err("same_file");
        }
        let built = andomi_hwpdoc::create(&ops, &rules, logo.as_ref()).map_err(|e| e.code())?;
        still(win, session)?;
        file::write(&path, &built.bytes)?;
        Ok(
            json!({"name":file::name(&path),"paragraphs":built.paragraphs,
            "tables":built.tables,"logo":built.logo}),
        )
    })
    .await
}
#[tauri::command]
pub async fn docs_file_open(win: WebviewWindow) -> Result<Value> {
    let p = authorize(&win)?;
    let rules = p.rules(win.app_handle()).rules.clone();
    let session = p.session.load(SeqCst);
    let (opened, summary) = blocking(&win, move |win| {
        let path = file::pick_open(win)?;
        let bytes = file::read(&path)?;
        let summary = andomi_hwpdoc::inspect(&bytes, &rules).map_err(|e| e.code())?;
        let opened = Opened {
            name: file::name(&path),
            format: summary.format,
            path,
            bytes,
        };
        Ok((opened, summary))
    })
    .await?;
    let value = json!({"name":opened.name,"format":summary.format.as_str(),
        "paragraphs":summary.paragraphs,"targets":summary.targets,"tables":summary.tables});
    {
        let mut slot = lock(&p.opened);
        still(&win, session)?;
        *slot = Some(opened);
    }
    refresh(win.app_handle());
    Ok(value)
}
#[tauri::command]
pub async fn docs_file_save(
    win: WebviewWindow,
    cover: Option<CoverInput>,
    format: String,
) -> Result<Value> {
    let p = authorize(&win)?;
    let format = match format.as_str() {
        "hwpx" => Format::Hwpx,
        "hwp" => Format::Hwp,
        _ => return Err("invalid_input"),
    };
    let opened = lock(&p.opened).clone().ok_or("no_file")?;
    let loaded = p.rules(win.app_handle());
    let (ops, logo) = cover_ops(loaded, cover)?;
    let rules = loaded.rules.clone();
    let session = p.session.load(SeqCst);
    blocking(&win, move |win| {
        let stem = opened
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = format!("{}_서식.{}", file::sanitize(&stem), format.as_str());
        let path = file::pick_save(win, opened.path.parent(), &name, format)?;
        let path = file::with_ext(path, format);
        if file::same_file(&opened.path, &path) {
            return Err("same_file");
        }
        let cover = (!ops.is_empty()).then_some(ops.as_slice());
        let built = andomi_hwpdoc::restyle(&opened.bytes, &rules, cover, logo.as_ref(), format)
            .map_err(|e| e.code())?;
        still(win, session)?;
        file::write(&path, &built.bytes)?;
        Ok(json!({"name":file::name(&path),"formatted":built.formatted,"logo":built.logo}))
    })
    .await
}
#[tauri::command]
pub async fn docs_file_close(win: WebviewWindow) -> Result<&'static str> {
    *lock(&authorize(&win)?.opened) = None;
    refresh(win.app_handle());
    Ok("ok")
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
) -> Result<template::Preview> {
    let p = authorize(&win)?;
    if !win.state::<AiState>().has_key() {
        return Err("invalid_key");
    }
    let mut consent = lock(&p.consent);
    consent.cancel();
    consent
        .previews
        .preview(&template_id, &fields, None)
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
    fn revocation_invalidates_opened_file_pending_and_in_flight_data() {
        let p = Panel::default();
        *lock(&p.opened) = Some(Opened {
            path: PathBuf::from("원본.hwpx"),
            name: "원본.hwpx".into(),
            format: Format::Hwpx,
            bytes: vec![1],
        });
        let epoch = lock(&p.consent).epoch;
        let token = preview(&mut lock(&p.consent).previews);
        p.revoke();
        assert!(lock(&p.opened).is_none());
        let mut consent = lock(&p.consent);
        assert_eq!(consent.current(epoch), Err("cancelled"));
        assert_eq!(
            consent.previews.take(&token.preview_id, true),
            Err(DocError::PreviewExpired)
        );
    }
}
