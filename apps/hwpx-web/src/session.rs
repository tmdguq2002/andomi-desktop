use super::*;
use axum::http::request::Parts;
use keys::Provider;
use ring::rand::SecureRandom;
use std::sync::atomic::{AtomicBool, Ordering};
use zeroize::Zeroizing;
pub fn random() -> String {
    let mut b = [0; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut b)
        .expect("system random");
    URL64.encode(b)
}
// Many people may share one key, but no key may fill the 200 sessions.
const PER_ACCOUNT: usize = 20;
pub struct Session {
    pub provider: Provider,
    pub key: Mutex<Option<Zeroizing<String>>>,
    pub csrf: String,
    pub account: V,
    pub consent: AtomicBool,
    pub ai: Mutex<&'static str>,
    pub tokens: tokio::sync::Mutex<Option<auth::Tokens>>,
    pub model: Mutex<Option<openai::Model>>,
    pub active: Mutex<Option<Arc<api::Job>>>,
    pub worker: Semaphore,
    created: Instant,
    last: Mutex<Instant>,
    pub ended: AtomicBool,
    pub _sub: String,
    pub _sid: Option<String>,
}
impl Session {
    pub fn new(app: &App, claims: &V, tokens: auth::Tokens) -> Arc<Self> {
        let c = &app.cfg;
        let sub = claims["sub"].as_str().unwrap();
        let key = ring::hmac::sign(
            &app.account_key,
            format!("{}|{}|{}", c.issuer, c.client, sub).as_bytes(),
        );
        let label = claims["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or(claims["email"].as_str())
            .unwrap_or("ChatGPT");
        let mut session = Self::base(
            Provider::Chatgpt,
            URL64.encode(key),
            label,
            tokens.permission(c),
        );
        session.tokens = tokio::sync::Mutex::new(Some(tokens));
        session._sub = sub.into();
        session._sid = claims["sid"].as_str().map(str::to_owned);
        Arc::new(session)
    }
    pub fn with_key(app: &App, secret: Zeroizing<String>) -> Arc<Self> {
        let provider = Provider::Openai;
        let mut s = Self::base(provider, key_id(app, &secret), provider.label(), "ready");
        s.key = Mutex::new(Some(secret));
        Arc::new(s)
    }
    fn base(provider: Provider, key: String, label: &str, ai: &'static str) -> Self {
        Self {
            provider,
            key: Default::default(),
            csrf: random(),
            account: json!({"key":key,"label":label}),
            consent: false.into(),
            ai: Mutex::new(ai),
            tokens: Default::default(),
            model: Default::default(),
            active: Default::default(),
            worker: Semaphore::new(1),
            created: Instant::now(),
            last: Mutex::new(Instant::now()),
            ended: false.into(),
            _sub: String::new(),
            _sid: None,
        }
    }
    pub fn account_key(&self) -> &str {
        self.account["key"].as_str().expect("account key")
    }
    pub fn valid(&self) -> bool {
        if self.created.elapsed().as_secs() >= 43200
            || self.last.lock().unwrap().elapsed().as_secs() >= 7200
        {
            self.end()
        }
        !self.ended.load(Ordering::SeqCst)
    }
    pub fn cancel(&self) {
        if let Some(job) = self.active.lock().unwrap().take() {
            job.stop.notify_one()
        }
    }
    pub fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
        self.cancel();
        self.key.lock().unwrap().take();
    }
}
// Identifies a key without keeping it. The HMAC key changes on every start.
pub fn key_id(app: &App, secret: &str) -> String {
    let mut mac = ring::hmac::Context::with_key(&app.account_key);
    mac.update(Provider::Openai.name().as_bytes());
    mac.update(b"|");
    mac.update(secret.as_bytes());
    URL64.encode(mac.sign())
}
fn name(c: &Config, login: bool) -> String {
    format!(
        "{}hwpx_{}",
        if c.secure { "__Host-" } else { "" },
        if login { "login" } else { "sid" }
    )
}
pub fn cookie(c: &Config, login: bool, id: &str) -> String {
    let age = if id.is_empty() {
        "; Max-Age=0"
    } else if login {
        "; Max-Age=600"
    } else {
        ""
    };
    format!(
        "{}={id}; Path=/; HttpOnly{}; SameSite=Lax{age}",
        name(c, login),
        if c.secure { "; Secure" } else { "" }
    )
}
pub fn read<'a>(c: &Config, h: &'a HeaderMap, login: bool) -> Option<&'a str> {
    let key = name(c, login);
    h.get_all("cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|v| v.trim().split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}
pub fn lookup(app: &App, h: &HeaderMap) -> Result<Arc<Session>> {
    let id = read(&app.cfg, h, false).ok_or("signed_out")?;
    let s = app
        .sessions
        .lock()
        .unwrap()
        .get(id)
        .filter(|s| s.valid())
        .cloned()
        .ok_or("signed_out")?;
    *s.last.lock().unwrap() = Instant::now();
    Ok(s)
}
pub fn require(app: &App, r: &Parts) -> Result<Arc<Session>> {
    let s = lookup(app, &r.headers)?;
    origin(app, r)?;
    if r.method != "GET" || r.uri.path() != "/api/session" {
        let csrf = r
            .headers
            .get("x-hwpx-csrf")
            .filter(|v| !v.is_empty())
            .ok_or("forbidden")?;
        if csrf != s.csrf.as_str() {
            return Err("session_changed");
        }
    }
    Ok(s)
}

#[cfg(test)]
pub fn expire(s: &mut Session, idle: bool) {
    if idle {
        *s.last.get_mut().unwrap() -= Duration::from_secs(7200)
    } else {
        s.created -= Duration::from_secs(43200)
    }
}

pub fn origin(app: &App, r: &Parts) -> Result<()> {
    if r.method == "POST"
        && (r
            .headers
            .get("origin")
            .is_none_or(|v| v != app.cfg.origin.as_str())
            || r.headers
                .get("sec-fetch-site")
                .is_some_and(|v| v != "same-origin"))
    {
        return Err("forbidden");
    }
    Ok(())
}
pub fn install(app: &App, h: &HeaderMap, s: Arc<Session>) -> Result<String> {
    let mut sessions = app.sessions.lock().unwrap();
    sessions.retain(|_, s| s.valid());
    if let Some(old) = read(&app.cfg, h, false).and_then(|id| sessions.remove(id)) {
        old.end()
    }
    let same = || {
        sessions
            .iter()
            .filter(|(_, x)| x.account_key() == s.account_key())
    };
    if same().count() >= PER_ACCOUNT {
        // End the least recently used one, sparing sessions that are drafting.
        let oldest = same()
            .min_by_key(|(_, x)| {
                let drafting = x.active.lock().unwrap().is_some();
                (drafting, *x.last.lock().unwrap())
            })
            .map(|(id, _)| id.clone());
        if let Some(old) = oldest.and_then(|id| sessions.remove(&id)) {
            old.end()
        }
    }
    if sessions.len() >= 200 {
        return Err("busy");
    }
    let id = random();
    sessions.insert(id.clone(), s);
    Ok(id)
}
