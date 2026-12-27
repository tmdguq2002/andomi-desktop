//! Document editor. Only Rust holds paths and checks AI consent.
use base64::{engine::general_purpose::STANDARD, Engine};
pub mod studio;
use crate::prefs::Settings;
use crate::{
    trial,
    trial_ai::{self, AiState},
};
use andomi_docfmt::{template, DocError, LoadedRules, RulesSource};
use andomi_hwpdoc::{
    skill::{chat, flow, stream},
    Format,
};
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
type Result<T> = std::result::Result<T, &'static str>;
const LABEL: &str = "docpanel";
#[derive(Default)]
struct Consent {
    epoch: u64,
}
impl Consent {
    fn cancel(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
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
        .inner_size(1100., 1040.)
        .min_inner_size(760., 380.)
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
        "source":if loaded.source==RulesSource::User{"user"}else{"default"}});
    if let Some(w) = loaded.warning {
        value["warning"] = json!(w)
    }
    Ok(value)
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
#[tauri::command]
pub async fn docs_create(win: WebviewWindow) -> Result<String> {
    let rules = authorize(&win)?.rules(win.app_handle()).rules.clone();
    blocking(&win, move |_| {
        let built = andomi_hwpdoc::create(&[], &rules, None).map_err(|e| e.code())?;
        Ok(encode(&built.bytes))
    })
    .await
}
#[tauri::command]
pub async fn docs_check(win: WebviewWindow, data: String) -> Result<Value> {
    blocking(&win, move |_| {
        andomi_hwpdoc::check::check(&decode(data)?)
            .map(|report| report.to_json())
            .map_err(|e| e.code())
    })
    .await
}
#[tauri::command]
pub async fn docs_polish_targets(
    win: WebviewWindow,
    data: String,
) -> Result<Vec<(usize, usize, String)>> {
    blocking(&win, move |_| {
        let mut targets = andomi_hwpdoc::polish_targets(&decode(data)?).map_err(|e| e.code())?;
        targets.retain(|(_, _, text)| chat::check(&Value::String(text.clone())).is_ok());
        Ok(targets)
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
pub async fn docs_ai_consent(win: WebviewWindow, agreed: bool) -> Result<Value> {
    authorize(&win)?;
    let settings = win.state::<Settings>();
    let prefs = if agreed {
        settings.update(|p| p.ai_consent = true)?
    } else {
        settings.get()
    };
    Ok(
        json!({"agreed":prefs.ai_consent,"destination":win.state::<AiState>().provider().destination()}),
    )
}

fn document_error(code: &'static str) -> &'static str {
    crate::ai_http::log(200, code, "");
    if code.starts_with("auc_json") {
        "auc_json"
    } else {
        code
    }
}

use trial_ai::Kind;
#[derive(Clone)]
struct Session {
    app: AppHandle,
    epoch: u64,
    provider: trial_ai::Provider,
}
impl Session {
    fn begin(win: &WebviewWindow) -> Result<Self> {
        let p = authorize(win)?;
        let epoch = lock(&p.consent).epoch;
        let session = Self {
            app: win.app_handle().clone(),
            epoch,
            provider: win.state::<AiState>().provider(),
        };
        session.check()?;
        Ok(session)
    }
    fn check(&self) -> Result<()> {
        if !self.app.state::<Settings>().get().ai_consent {
            return Err("consent_required");
        }
        if self.app.state::<AiState>().provider() != self.provider {
            return Err("cancelled");
        }
        lock(&panel(&self.app).consent).current(self.epoch)
    }
    async fn send(
        &self,
        prompt: &flow::Prompt,
        kind: Kind,
        retry: Option<&'static str>,
        on_text: impl FnMut(&str) + Send + 'static,
    ) -> Result<String> {
        self.check()?;
        let today = jiff::Timestamp::now()
            .in_tz("Asia/Seoul")
            .map_err(|_| "invalid_input")?
            .date()
            .to_string();
        let input = prompt.input(&today, retry)?;
        let guard = self.clone();
        let start = std::time::Instant::now();
        let answer = trial_ai::document(
            self.app.clone(),
            input,
            prompt.instructions.clone(),
            kind,
            on_text,
            move || guard.check().is_ok(),
        )
        .await;
        crate::ai_http::timing(
            if retry.is_some() {
                "format_retry"
            } else {
                match kind {
                    Kind::Ask => "flow_ask",
                    Kind::Revise => "revise_ai",
                    _ => "draft_ai",
                }
            },
            start,
        );
        self.check()?;
        answer
    }
}
#[tauri::command]
pub async fn docs_flow_step(win: WebviewWindow, state: Value, action: Value) -> Result<Value> {
    authorize(&win)?;
    let mut ask = match flow::plan(state, action)? {
        flow::Plan::Local(turn) => return Ok(turn),
        flow::Plan::Ask(q) => q,
    };
    let session = Session::begin(&win)?;
    let mut retry = None;
    for attempt in 0.. {
        let reply = session.send(&ask.prompt, Kind::Ask, retry, |_| {}).await?;
        match ask.accept(&reply) {
            Err(code) if ask.retry(code, attempt) => {
                document_error(code);
                retry = Some(code)
            }
            result => {
                return result.map_err(|code| {
                    let public = document_error(code);
                    if public == "auc_json"
                        && (code.starts_with("auc_json_summary_")
                            || ask.prompt.data["must_summarize"] == true)
                    {
                        "auc_summary"
                    } else {
                        public
                    }
                })
            }
        }
    }
    unreachable!()
}

#[tauri::command]
pub async fn docs_draft(
    win: WebviewWindow,
    id: String,
    state: Value,
    revise: Value,
) -> Result<Value> {
    authorize(&win)?;
    uuid::Uuid::parse_str(&id).map_err(|_| "invalid_input")?;
    let prompt = flow::draft(&state, &revise)?;
    let session = Session::begin(&win)?;
    let kind = if revise.is_null() {
        Kind::Draft
    } else {
        Kind::Revise
    };
    let sequence = std::sync::Arc::new(Mutex::new(stream::Events::default()));
    let guard = session.clone();
    use stream::Update;
    let publish = move |update: Update<'_>, start: std::time::Instant| {
        for event in lock(&sequence).update(&id, update) {
            if guard.check().is_err() {
                break;
            }
            if event["stage"] == "writing" {
                crate::ai_http::timing("draft_first_block", start)
            }
            emit(&guard.app, "docs://draft", event);
        }
    };
    let mut retry = None;
    loop {
        session.check()?;
        let sent = std::time::Instant::now();
        if retry.is_none() {
            publish(Update::Thinking, sent)
        }
        let send_event = publish.clone();
        let answer = session
            .send(&prompt, kind, retry, move |delta| {
                send_event(Update::Text(delta), sent)
            })
            .await?;
        publish(Update::Rendering, sent);
        let start = std::time::Instant::now();
        let s = state.clone();
        let result = blocking(&win, move |_| {
            flow::finish(s, &answer, |b| STANDARD.encode(b))
        })
        .await;
        crate::ai_http::timing("hwpx", start);
        session.check()?;
        match result {
            Err(code) if code.starts_with("auc_json") && retry.is_none() => {
                document_error(code);
                retry = Some(code);
                publish(Update::Restart, sent)
            }
            result => return result.map_err(document_error),
        }
    }
}

#[tauri::command]
pub async fn docs_ai_cancel(win: WebviewWindow) -> Result<&'static str> {
    lock(&authorize(&win)?.consent).cancel();
    Ok("ok")
}
#[tauri::command]
pub async fn docs_ai_send(
    win: WebviewWindow,
    template_id: String,
    fields: HashMap<String, String>,
    selection: Option<String>,
) -> Result<Value> {
    let session = Session::begin(&win)?;
    if template_id != "polish" {
        return Err("invalid_input");
    }
    let message =
        template::render("polish", &fields, selection.as_deref()).map_err(DocError::code)?;
    chat::check(&Value::String(message.clone()))?;
    let guard = session.clone();
    let answer = trial_ai::document(
        session.app.clone(),
        message,
        String::new(),
        Kind::Polish,
        |_| {},
        move || guard.check().is_ok(),
    )
    .await?;
    session.check()?;
    let markdown = template::clean_response(&answer);
    if markdown.is_empty() {
        return Err("invalid_response");
    }
    if markdown.chars().any(char::is_control)
        || markdown.chars().count() > andomi_hwpdoc::MAX_TARGET_CHARS
    {
        return Err("invalid_response");
    }
    Ok(json!({"replacement":markdown}))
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
        p.revoke();
        assert!(lock(&p.opened).is_none());
        let consent = lock(&p.consent);
        assert_eq!(consent.current(epoch), Err("cancelled"));
    }
}
