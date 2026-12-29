mod api;
mod assets;
mod auth;
mod config;
mod docwork;
mod keys;
mod openai;
mod pool;
mod session;

use axum::{
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json, Router,
};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as URL64},
    Engine,
};
use config::Config;
use serde_json::{json, Value as V};
use session::Session;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
type Result<T> = std::result::Result<T, &'static str>;
type App = Arc<Server>;
struct Server {
    cfg: Config,
    http: reqwest::Client,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    login: Mutex<auth::Transactions>,
    discovery: tokio::sync::Mutex<Option<(Instant, V)>>,
    keys: tokio::sync::Mutex<Option<(Instant, V)>>,
    account_key: ring::hmac::Key,
    key_checks: keys::Checks,
    documents: docwork::Accounts,
    uploads: Semaphore,
    jobs: Semaphore,
    ai: pool::Pool,
    renders: pool::Pool,
    assets: assets::Files,
}
impl Server {
    fn new(cfg: Config) -> Result<App> {
        // reqwest rustls-no-provider uses the workspace ring backend.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .tls_backend_rustls()
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(900))
            .build()
            .map_err(|_| "http")?;
        Ok(Arc::new(Self {
            assets: assets::load(&cfg)?,
            cfg,
            http,
            sessions: Default::default(),
            login: Default::default(),
            discovery: Default::default(),
            keys: Default::default(),
            account_key: ring::hmac::Key::generate(
                ring::hmac::HMAC_SHA256,
                &ring::rand::SystemRandom::new(),
            )
            .map_err(|_| "random")?,
            key_checks: keys::Checks::default(),
            documents: Default::default(),
            uploads: Semaphore::new(6),
            jobs: Semaphore::new(2),
            ai: pool::Pool::new(20, 5),
            // Building documents is CPU work; leave a core for everything else.
            renders: pool::Pool::new(3, 2),
        }))
    }
    fn clean(&self) {
        self.sessions.lock().unwrap().retain(|_, s| s.valid());
        self.key_checks.clean();
        self.documents.clean();
        self.ai.clean();
        self.renders.clean();
        self.login.lock().unwrap().clean();
    }
}
fn error(code: &str) -> Response {
    let status = match code {
        "signed_out" => 401,
        "forbidden" | "consent_required" | "gpt_plan" | "key_no_access" => 403,
        "busy" | "session_changed" => 409,
        "too_large" => 413,
        "rate_limit" | "openai_limit" | "openai_quota" => 429,
        "login_not_ready" | "ai_not_ready" | "connection" | "ai_timeout" | "ai_unavailable" => 503,
        "doc_timeout" => 504,
        "not_found" => 404,
        _ => 400,
    };
    (
        StatusCode::from_u16(status).unwrap(),
        Json(json!({"error":code})),
    )
        .into_response()
}
async fn dispatch(app: &App, r: Request) -> Result<Response> {
    let path = r.uri().path();
    if path.contains("..") || path.contains(['%', '\\']) || path.contains("//") {
        return Err("not_found");
    }
    match (r.method().as_str(), path) {
        ("GET", "/healthz") => Ok("ok".into_response()),
        ("GET", "/auth/login") => auth::login(app, &r.into_parts().0).await,
        ("GET", "/auth/callback") => Ok(auth::callback(app, &r.into_parts().0).await),
        ("POST", "/auth/key") => keys::login(app, r).await,
        ("POST", "/auth/logout") => auth::logout(app, &r.into_parts().0).await,
        (_, p) if p.starts_with("/api/") => api::handle(app, r).await,
        ("GET", _) => assets::serve(app, &r.into_parts().0),
        _ => Err("not_found"),
    }
}
// Use a fixed route name even for unknown requests and draft IDs.
fn route_name(path: &str) -> &str {
    match path {
        "/"
        | "/healthz"
        | "/auth/login"
        | "/auth/callback"
        | "/auth/key"
        | "/auth/logout"
        | "/api/session"
        | "/api/doc/blank"
        | "/api/doc/warm"
        | "/api/doc/check"
        | "/api/doc/paragraph"
        | "/api/doc/polish-targets"
        | "/api/ai/consent"
        | "/api/ai/chat"
        | "/api/ai/draft"
        | "/api/ai/polish"
        | "/api/ai/cancel" => path,
        p if p.starts_with("/api/ai/drafts/") => "/api/ai/drafts/{id}/view",
        p if p.starts_with("/ui/") => "/ui/*",
        p if p.starts_with("/studio/") => "/studio/*",
        _ => "unknown",
    }
}
fn log_line(path: &str, status: StatusCode, start: Instant, code: &'static str) -> String {
    format!(
        "{} route={} status={} ms={} code={}",
        jiff::Timestamp::now(),
        route_name(path),
        status.as_u16(),
        start.elapsed().as_millis(),
        code
    )
}
async fn handle(State(app): State<App>, r: Request) -> Response {
    let start = Instant::now();
    let path = r.uri().path().to_owned();
    let response = dispatch(&app, r).await;
    let code = response.as_ref().err().copied().unwrap_or("-");
    let mut res = response.unwrap_or_else(error);
    eprintln!("{}", log_line(&path, res.status(), start, code));
    assets::headers(&app.cfg, &path, &mut res);
    res
}
fn main() {
    std::panic::set_hook(Box::new(|p| {
        if let Some(l) = p.location() {
            eprintln!("{}:{}", l.file(), l.line())
        }
    }));
    if std::env::args().nth(1).as_deref() == Some("doc-worker") {
        return docwork::worker();
    }
    if let Err(code) = run() {
        eprintln!("{code}");
        std::process::exit(1)
    }
}
#[tokio::main]
async fn run() -> Result<()> {
    let app = Server::new(Config::load(|key| std::env::var(key).ok())?)?;
    let listener = tokio::net::TcpListener::bind(app.cfg.listen)
        .await
        .map_err(|_| "listen")?;
    let store = app.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            store.clean()
        }
    });
    axum::serve(listener, Router::new().fallback(handle).with_state(app))
        .await
        .map_err(|_| "server")
}
#[cfg(test)]
mod tests;
