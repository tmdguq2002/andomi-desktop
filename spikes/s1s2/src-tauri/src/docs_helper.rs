//! Document editor. Only Rust holds paths and issues one-use AI previews.
use base64::{engine::general_purpose::STANDARD, Engine};
pub mod studio;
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
#[cfg(windows)]
mod skill;

#[tauri::command]
pub async fn docs_auc_import(win: WebviewWindow) -> Result<String> {
    blocking(&win, |window| {
        #[cfg(windows)]
        {
            let configured = |name| {
                std::env::var_os(name)
                    .map(PathBuf::from)
                    .ok_or("auc_install")
            };
            let root = configured("ANDOMI_AUC_DOCS")?;
            let python = configured("ANDOMI_PYTHON")?;
            let input = rfd::FileDialog::new()
                .set_parent(window)
                .add_filter("auc-docs JSON", &["json"])
                .pick_file()
                .ok_or("cancelled")?;
            skill::render(&root, &python, &input)
        }
        #[cfg(not(windows))]
        {
            let _ = window;
            Err("auc_install")
        }
    })
    .await
}
mod logo;
type Result<T> = std::result::Result<T, &'static str>;
const LABEL: &str = "docpanel";
#[derive(Default)]
struct Consent {
    provider: trial_ai::Provider,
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
/// Snapshot used to detect external edits before overwriting a file.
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
    session: AtomicU64,
    consent: Mutex<Consent>,
    host_key: Mutex<Option<String>>,
    pending: Mutex<Option<Opened>>,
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
        *lock(&self.pending) = None;
        *lock(&self.opened) = None;
    }
}
pub fn clear(app: &AppHandle) {
    let p = panel(app);
    p.session.fetch_add(1, SeqCst);
    lock(&p.consent).cancel();
    *lock(&p.pending) = None;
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
    let key = uuid::Uuid::new_v4().to_string();
    *lock(&p.host_key) = Some(key.clone());
    let init = format!(
        r#"
      if (self === top && location.origin === 'http://tauri.localhost'
          && location.pathname === '/docpanel.html') {{
        Object.defineProperty(window, '__DOC_HOST__', {{value: '{key}'}});
      }}
    "#
    );
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("docpanel.html".into()))
        .title("안도미 · 공문서 도우미")
        .inner_size(1100., 760.)
        .min_inner_size(960., 600.)
        .visible(false)
        .initialization_script(init)
        .initialization_script_for_all_frames(include_str!("docs_helper/studio-init.js"))
        .on_navigation(local)
        .disable_drag_drop_handler()
        .build()
        .map_err(|_| "hwp_failed")?;
    let handle = app.clone();
    win.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            emit(&handle, "docs://close", Value::Null);
        }
        if matches!(e, WindowEvent::Destroyed) {
            let p = panel(&handle);
            *lock(&p.host_key) = None;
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
            let screen = crate::to_screen(&monitor);
            let rect = crate::logic::docpanel(&screen);
            if rect.h as f64 / screen.scale < 600. || rect.w as f64 / screen.scale < 960. {
                let _ = win.maximize();
            } else {
                // The first move may change the window's display scale and size.
                crate::native::place(&win, rect);
                crate::native::place(&win, rect);
            }
        }
        None => {
            let _ = win.center();
        }
    }
    let _ = win.show();
    let _ = win.set_focus();
    Ok("ok")
}
/// Removing a key must not discard unsaved work.
pub fn dismiss(app: &AppHandle) {
    clear(app)
}
#[tauri::command]
pub async fn docs_close(win: WebviewWindow) -> Result<&'static str> {
    authorize(&win)?.revoke();
    win.destroy().map_err(|_| "save_failed")?;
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
fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}
fn decode(data: String) -> Result<Vec<u8>> {
    if data.len() > andomi_hwpdoc::MAX_BYTES.div_ceil(3) * 4 {
        return Err("too_large");
    }
    STANDARD.decode(data).map_err(|_| "invalid_file")
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AucForm {
    kind: String,
    fields: HashMap<String, String>,
}

#[tauri::command]
pub async fn docs_create(
    win: WebviewWindow,
    markdown: Option<String>,
    form: Option<AucForm>,
) -> Result<String> {
    let rules = authorize(&win)?.rules(win.app_handle()).rules.clone();
    blocking(&win, move |_| {
        let ops = if let Some(text) = markdown {
            if text.chars().count() > md::MAX_CHARS {
                return Err("too_large");
            }
            let parsed = md::parse(&text, &rules);
            if !parsed.ok() {
                return Err("invalid_markdown");
            }
            if let Some(form) = form {
                let id = match form.kind.as_str() {
                    "report" | "report_b" => "result",
                    "yoji" => "yoji",
                    "gongmun" => "gongmun",
                    _ => return Err("invalid_input"),
                };
                template::render(id, &form.fields, None).map_err(DocError::code)?;
                let bytes = andomi_hwpdoc::auc::create(&form.kind, &form.fields, &parsed.blocks)
                    .map_err(|err| match err {
                        andomi_hwpdoc::Error::Unsupported | andomi_hwpdoc::Error::InvalidFile => {
                            "auc_content"
                        }
                        _ => err.code(),
                    })?;
                return Ok(encode(&bytes));
            }
            layout::plan(&parsed.blocks, &rules)
        } else {
            Vec::new()
        };
        let built = andomi_hwpdoc::create(&ops, &rules, None).map_err(|e| e.code())?;
        Ok(encode(&built.bytes))
    })
    .await
}
#[tauri::command]
pub async fn docs_transform(
    win: WebviewWindow,
    data: String,
    cover: Option<CoverInput>,
) -> Result<Value> {
    let loaded = authorize(&win)?.rules(win.app_handle());
    let (ops, logo) = cover_ops(loaded, cover)?;
    let rules = loaded.rules.clone();
    blocking(&win, move |_| {
        let bytes = decode(data)?;
        let built = if ops.is_empty() {
            andomi_hwpdoc::restyle(&bytes, &rules, None, None, Format::Hwpx)
        } else {
            andomi_hwpdoc::insert_cover(&bytes, &rules, &ops, logo.as_ref())
        }
        .map_err(|e| e.code())?;
        Ok(json!({"data":encode(&built.bytes),"formatted":built.formatted,"logo":built.logo}))
    })
    .await
}
#[tauri::command]
pub async fn docs_paragraph(
    win: WebviewWindow,
    data: String,
    section: usize,
    paragraph: usize,
) -> Result<Value> {
    blocking(&win, move |_| {
        let facts =
            andomi_hwpdoc::paragraph(&decode(data)?, section, paragraph).map_err(|e| e.code())?;
        Ok(json!({
            "text": facts.text, "length": facts.length,
            "expectedBeforeSha256": facts.before_sha256,
            "expectedFormatSha256": facts.format_sha256,
            "expectedAdjacentContextSha256": facts.adjacent_sha256
        }))
    })
    .await
}
#[tauri::command]
pub async fn docs_file_open(win: WebviewWindow) -> Result<Value> {
    let p = authorize(&win)?;
    let rules = p.rules(win.app_handle()).rules.clone();
    let session = p.session.load(SeqCst);
    let opened = blocking(&win, move |win| {
        let path = file::pick_open(win)?;
        let bytes = file::read(&path)?;
        let format = andomi_hwpdoc::inspect(&bytes, &rules)
            .map_err(|e| e.code())?
            .format;
        Ok(Opened {
            name: file::name(&path),
            format,
            path,
            bytes,
        })
    })
    .await?;
    let value =
        json!({"name":opened.name,"format":opened.format.as_str(),"data":encode(&opened.bytes)});
    let mut pending = lock(&p.pending);
    still(&win, session)?;
    *pending = Some(opened);
    Ok(value)
}
/// Switch the write target only after the new frame successfully loaded.
#[tauri::command]
pub async fn docs_file_close(win: WebviewWindow, accept_open: bool) -> Result<()> {
    let p = authorize(&win)?;
    let mut pending = lock(&p.pending);
    *lock(&p.opened) = if accept_open {
        Some(pending.take().ok_or("no_file")?)
    } else {
        *pending = None;
        None
    };
    Ok(())
}
#[tauri::command]
pub async fn docs_file_save(
    win: WebviewWindow,
    data: String,
    format: String,
    save_as: bool,
) -> Result<Value> {
    let p = authorize(&win)?;
    let format = match format.as_str() {
        "hwpx" => Format::Hwpx,
        "hwp" => Format::Hwp,
        _ => return Err("invalid_input"),
    };
    let rules = p.rules(win.app_handle()).rules.clone();
    let session = p.session.load(SeqCst);
    let opened = lock(&p.opened).clone();
    let saved = blocking(&win, move |win| {
        let bytes = decode(data)?;
        if andomi_hwpdoc::inspect(&bytes, &rules)
            .map_err(|e| e.code())?
            .format
            != format
        {
            return Err("invalid_file");
        }
        let path = match opened.as_ref() {
            Some(o) if !save_as => {
                if o.format != format || file::read(&o.path).as_deref() != Ok(o.bytes.as_slice()) {
                    return Err("file_changed");
                }
                o.path.clone()
            }
            original => {
                let stem = original
                    .and_then(|o| o.path.file_stem())
                    .and_then(|s| s.to_str())
                    .unwrap_or("공문서");
                let name = format!("{}.{}", file::sanitize(stem), format.as_str());
                let path = file::with_ext(
                    file::pick_save(win, original.and_then(|o| o.path.parent()), &name, format)?,
                    format,
                );
                if original.is_some_and(|o| file::same_file(&o.path, &path)) {
                    return Err("same_file");
                }
                if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
                    return Err("save_failed");
                }
                path
            }
        };
        still(win, session)?;
        file::write(&path, &bytes)?;
        Ok(Opened {
            name: file::name(&path),
            path,
            format,
            bytes,
        })
    })
    .await?;
    let value = json!({"name":saved.name,"format":format.as_str()});
    let mut slot = lock(&p.opened);
    still(&win, session)?;
    *slot = Some(saved);
    Ok(value)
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
    selection: Option<String>,
) -> Result<template::Preview> {
    let p = authorize(&win)?;
    if !win.state::<AiState>().has_key() {
        return Err("invalid_key");
    }
    if selection.is_some() != (template_id == "polish") {
        return Err("invalid_input");
    }
    let mut consent = lock(&p.consent);
    consent.cancel();
    consent.provider = win.state::<AiState>().provider();
    consent
        .previews
        .preview(&template_id, &fields, selection.as_deref())
        .map(|mut preview| {
            preview.destination = consent.provider.destination();
            preview
        })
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
    let (epoch, provider, id, message) = {
        let mut consent = lock(&p.consent);
        let (id, message) = consent
            .previews
            .take(&preview_id, confirmed)
            .map_err(DocError::code)?;
        (consent.epoch, consent.provider, id, message)
    };
    let app = win.app_handle().clone();
    let reply = trial_ai::document(app.clone(), message, move || {
        app.state::<AiState>().provider() == provider
            && lock(&panel(&app).consent).current(epoch).is_ok()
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
    if id == "polish" {
        if markdown.chars().any(char::is_control)
            || markdown.chars().count() > andomi_hwpdoc::MAX_TARGET_CHARS
        {
            return Err("invalid_response");
        }
        return Ok(json!({"replacement":markdown}));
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
            "http://studio.localhost/docpanel.html",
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
