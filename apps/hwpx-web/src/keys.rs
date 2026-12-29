use super::*;
use axum::http::{header::SET_COOKIE, HeaderValue};
use std::net::IpAddr;
use tokio_stream::StreamExt;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Chatgpt,
    Openai,
}
impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Chatgpt => "chatgpt",
            Self::Openai => "openai",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Chatgpt => "ChatGPT 로그인",
            Self::Openai => "OpenAI API 키",
        }
    }
    pub fn destination(self, c: &Config) -> String {
        match self {
            Self::Chatgpt => self.label().into(),
            Self::Openai => format!("api.openai.com · {}", c.openai_model),
        }
    }
    pub fn limit(self, code: &str) -> &'static str {
        match (self, code) {
            (Self::Openai, "insufficient_quota") => "openai_quota",
            (Self::Openai, _) => "openai_limit",
            (Self::Chatgpt, "subscription_sharing_usage_limit_exceeded") => "gpt_limit",
            (Self::Chatgpt, _) => "gpt_busy",
        }
    }
}
// Holds when OpenAI last accepted the key. Never the key itself.
type Gate = Arc<tokio::sync::Mutex<Option<Instant>>>;
const VERIFIED: Duration = Duration::from_secs(60);
const WAIT: Duration = Duration::from_secs(5);
// One person can own a whole IPv6 /64.
pub fn network(h: &HeaderMap) -> IpAddr {
    let ip = h
        .get("x-hwpx-client-ip")
        .and_then(|v| v.to_str().ok()?.parse().ok())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]));
    match ip.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6((v6.to_bits() & (u128::MAX << 64)).into()),
        v4 => v4,
    }
}
pub struct Checks {
    gates: Mutex<HashMap<String, Gate>>,
    recent: Mutex<HashMap<IpAddr, Vec<Instant>>>,
    slots: Semaphore,
}
impl Default for Checks {
    fn default() -> Self {
        Self {
            gates: Default::default(),
            recent: Default::default(),
            slots: Semaphore::new(4),
        }
    }
}
impl Checks {
    #[cfg(test)]
    pub fn forget(&self) {
        self.gates.lock().unwrap().clear()
    }
    pub fn clean(&self) {
        self.gates.lock().unwrap().retain(|_, gate| {
            // No other reference can appear while the map is locked.
            Arc::get_mut(gate)
                .is_none_or(|lock| lock.get_mut().is_some_and(|at| at.elapsed() < VERIFIED))
        });
        self.recent
            .lock()
            .unwrap()
            .retain(|_, times| times.last().is_some_and(|t| t.elapsed().as_secs() < 600));
    }
    // Charge before sending so simultaneous attempts and disconnected
    // callers cannot exceed the failure budget. Refund verified keys and
    // outages: only a rejected key counts as a guess.
    fn reserve(&self, h: &HeaderMap) -> Result<(IpAddr, Instant)> {
        let network = network(h);
        let mut recent = self.recent.lock().unwrap();
        let entries = recent.entry(network).or_default();
        entries.retain(|t| t.elapsed().as_secs() < 600);
        if entries.len() >= 20 {
            return Err("rate_limit");
        }
        let at = Instant::now();
        entries.push(at);
        Ok((network, at))
    }
    fn refund(&self, (network, at): (IpAddr, Instant)) {
        let mut recent = self.recent.lock().unwrap();
        if let Some(entries) = recent.get_mut(&network) {
            if let Some(i) = entries.iter().position(|t| *t == at) {
                entries.remove(i);
            }
            if entries.is_empty() {
                recent.remove(&network);
            }
        }
    }
}
fn header(key: &str) -> Result<HeaderValue> {
    let mut buf = Zeroizing::new(String::with_capacity(key.len() + 7));
    buf.push_str("Bearer ");
    buf.push_str(key);
    let mut value = HeaderValue::from_str(&buf).map_err(|_| "invalid_input")?;
    value.set_sensitive(true);
    Ok(value)
}
pub fn authorization(s: &Session) -> Result<HeaderValue> {
    let guard = s.key.lock().unwrap();
    header(guard.as_ref().ok_or("invalid_key")?)
}
fn transport(e: reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "ai_timeout"
    } else {
        "connection"
    }
}
async fn verify(app: &App, h: &HeaderMap, key: &str) -> Result<()> {
    let value = header(key)?;
    // One check per key, before any shared slot: a flood with one key then
    // waits on itself. Colleagues sharing a key reuse the first answer.
    let gate = app
        .key_checks
        .gates
        .lock()
        .unwrap()
        .entry(session::key_id(app, key))
        .or_default()
        .clone();
    let mut verified = tokio::time::timeout(WAIT, gate.lock())
        .await
        .map_err(|_| "rate_limit")?;
    if verified.is_some_and(|at| at.elapsed() < VERIFIED) {
        return Ok(());
    }
    let _slot = tokio::time::timeout(WAIT, app.key_checks.slots.acquire())
        .await
        .map_err(|_| "rate_limit")?
        .unwrap();
    let reservation = app.key_checks.reserve(h)?;
    let result = probe(app, value).await;
    if !matches!(
        result,
        Err("invalid_key" | "key_no_access" | "invalid_input")
    ) {
        app.key_checks.refund(reservation);
    }
    *verified = result.is_ok().then(Instant::now);
    result
}
async fn probe(app: &App, value: HeaderValue) -> Result<()> {
    let url = format!("{}/models/{}", app.cfg.api, app.cfg.openai_model);
    let res = app
        .http
        .get(url)
        .header("authorization", value)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(transport)?;
    let status = res.status().as_u16();
    match status {
        200 => Ok(()),
        401 => Err("invalid_key"),
        403 | 404 => Err("key_no_access"),
        408 | 504 => Err("ai_timeout"),
        500..=599 => Err("ai_unavailable"),
        400 | 429 => {
            let v = res.json::<V>().await.or_else(|e| {
                if e.is_decode() {
                    Ok(V::Null)
                } else {
                    Err(transport(e))
                }
            })?;
            if status == 429 {
                return Err(Provider::Openai.limit(openai::code(&v)));
            }
            Err("invalid_input")
        }
        _ => Err("ai_unavailable"),
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    provider: String,
    #[serde(deserialize_with = "secret")]
    key: Zeroizing<String>,
}
fn secret<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Zeroizing<String>, D::Error> {
    use serde::Deserialize;
    String::deserialize(deserializer).map(Zeroizing::new)
}
async fn parse(body: axum::body::Body) -> Result<Zeroizing<String>> {
    let mut buf = Zeroizing::new(Vec::with_capacity(4096));
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|_| "invalid_input")?;
        let large = bytes.len() > 4096 - buf.len();
        if !large {
            buf.extend_from_slice(&bytes)
        }
        if let Ok(mut owned) = bytes.try_into_mut() {
            owned[..].zeroize()
        }
        if large {
            return Err("too_large");
        }
    }
    let input: Input = serde_json::from_slice(&buf).map_err(|_| "invalid_input")?;
    let key = input.key.trim();
    if !(20..=512).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("invalid_input");
    }
    if input.provider != "openai" {
        return Err("invalid_input");
    }
    Ok(Zeroizing::new(key.into()))
}
pub async fn login(app: &App, r: Request) -> Result<Response> {
    let (parts, body) = r.into_parts();
    session::origin(app, &parts)?;
    let h = &parts.headers;
    if !h
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| {
            s.split(';')
                .next()
                .unwrap()
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
    {
        return Err("forbidden");
    }
    // Nobody has signed in yet: a stalled body must not keep the connection.
    let key = tokio::time::timeout(Duration::from_secs(10), parse(body))
        .await
        .map_err(|_| "connection")??;
    verify(app, h, &key).await?;
    let id = session::install(app, h, Session::with_key(app, key))?;
    let mut res = Json(json!({"ok":true})).into_response();
    res.headers_mut().insert(
        SET_COOKIE,
        session::cookie(&app.cfg, false, &id).parse().unwrap(),
    );
    Ok(res)
}
// Inspect decoded fields too: quotes and backslashes can be escaped on the wire.
pub fn contains(v: &V, key: &str) -> bool {
    match v {
        V::String(t) => t.contains(key),
        V::Array(a) => a.iter().any(|v| contains(v, key)),
        V::Object(o) => o.iter().any(|(k, v)| k.contains(key) || contains(v, key)),
        _ => false,
    }
}

#[cfg(test)]
#[test]
fn independent_networks() {
    let checks = Checks::default();
    let attempt = |ip: &str| {
        let mut h = HeaderMap::new();
        h.insert("x-hwpx-client-ip", ip.parse().unwrap());
        checks.reserve(&h).map(|_| ())
    };
    for network in 1..=5 {
        for _ in 0..20 {
            assert_eq!(attempt(&format!("192.0.2.{network}")), Ok(()));
        }
    }
    assert_eq!(attempt("192.0.2.6"), Ok(()));
    assert_eq!(attempt("::ffff:192.0.2.1"), Err("rate_limit"));
    for host in 1..=20 {
        assert_eq!(attempt(&format!("2001:db8::{host}")), Ok(()));
    }
    assert_eq!(attempt("2001:db8::ff"), Err("rate_limit"));
    assert_eq!(attempt("2001:db8:0:1::1"), Ok(()));
}
