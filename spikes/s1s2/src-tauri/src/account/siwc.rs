//! Single local ChatGPT registration. Only fixed error codes cross IPC.
use super::{Ordering, Result, CANCEL};
use crate::ai_http;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use reqwest::{
    blocking::{Client, Response},
    Url,
};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
    signature,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

const AUTH: &str = "https://auth.openai.com";
const API: &str = "https://api.openai.com/v1";
const TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
const LOGIN: &str = "gpt_login";
const PLAN: &str = "gpt_plan";
const NET: &str = "connection";
const STORE: &str = "storage_error";
const UNREADABLE: &str = "gpt_storage";
const BAD: &str = "invalid_response";
const CANCELLED: &str = "login_cancelled";

#[derive(Serialize, Deserialize, Default)]
struct Account {
    host: String,
    client: String,
    subject: String,
    tokens: Option<Tokens>,
}
#[derive(Serialize, Deserialize)]
struct Tokens {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    scope: String,
    expires_in: u64,
    #[serde(default)]
    expires_at: u64,
    #[serde(default)]
    id_token: String,
}

#[cfg(windows)]
fn protect(input: &mut [u8], encrypt: bool) -> Result<Zeroizing<Vec<u8>>> {
    use std::ptr::null;
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let data = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(|_| STORE)?,
        pbData: input.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: input remains live throughout the synchronous DPAPI call. On success
    // Windows owns the output allocation until we clear and release it with LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &data,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                std::ptr::null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(STORE);
        }
        let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = Zeroizing::new(bytes.to_vec());
        zeroize::Zeroize::zeroize(bytes);
        LocalFree(out.pbData.cast());
        Ok(copy)
    }
}
#[cfg(not(windows))]
fn protect(_: &mut [u8], _: bool) -> Result<Zeroizing<Vec<u8>>> {
    Err(STORE)
}

struct Store {
    path: PathBuf,
    _lock: File,
}
impl Store {
    fn directory() -> Result<PathBuf> {
        Ok(
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(STORE)?)
                .join("kr.or.auc.andomi.spike-s1s2"),
        )
    }

    fn lock() -> Result<Self> {
        let dir = Self::directory()?;
        fs::create_dir_all(&dir).map_err(|_| STORE)?;
        let lock = File::create(dir.join("chatgpt.lock")).map_err(|_| STORE)?;
        lock.try_lock().map_err(|_| "busy")?;
        Ok(Self {
            path: dir.join("chatgpt.dpapi"),
            _lock: lock,
        })
    }

    // Snapshot readers see the old or new file thanks to save's atomic persist.
    fn read(path: &std::path::Path) -> Result<Option<Account>> {
        let mut bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(STORE),
        };
        let plain = protect(&mut bytes, false).map_err(|_| UNREADABLE)?;
        serde_json::from_slice(&plain)
            .map(Some)
            .map_err(|_| UNREADABLE)
    }

    fn fresh() -> Account {
        Account {
            host: uuid::Uuid::new_v4().urn().to_string(),
            ..Default::default()
        }
    }

    fn open() -> Result<(Self, Account)> {
        let store = Self::lock()?;
        let account = Self::read(&store.path)?.unwrap_or_else(Self::fresh);
        Ok((store, account))
    }
    fn save(&self, a: &Account) -> Result<()> {
        let mut bytes = Zeroizing::new(serde_json::to_vec(a).map_err(|_| STORE)?);
        let encrypted = protect(&mut bytes, true)?;
        let mut f =
            tempfile::NamedTempFile::new_in(self.path.parent().ok_or(STORE)?).map_err(|_| STORE)?;
        f.write_all(&encrypted).map_err(|_| STORE)?;
        f.persist(&self.path).map_err(|_| STORE)?;
        Ok(())
    }
}
fn client(seconds: u64) -> Result<Client> {
    ai_http::builder(Duration::from_secs(seconds))
        .https_only(true)
        .build()
        .map_err(|_| NET)
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn failure(code: &str, status: u16) -> &'static str {
    match code {
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => {
            "ai_unavailable"
        }
        "subscription_sharing_unsupported_capability"
        | "subscription_sharing_route_not_supported" => "gpt_unsupported",
        "subscription_sharing_invalid_user" => LOGIN,
        "subscription_sharing_usage_limit_exceeded" => "gpt_limit",
        "rate_limit_exceeded" => "gpt_busy",
        "subscription_sharing_user_not_eligible" | "insufficient_scope" => PLAN,
        "invalid_grant" | "invalid_client" => LOGIN,
        _ => match status {
            401 => LOGIN,
            403 => PLAN,
            429 => "gpt_busy",
            _ => ai_http::status_error(status),
        },
    }
}
fn checked(r: reqwest::Result<Response>) -> Result<Response> {
    let r = r.map_err(ai_http::transport)?;
    checked_status(r)
}
fn checked_status(r: Response) -> Result<Response> {
    let status = r.status().as_u16();
    if status == 200 {
        return Ok(r);
    }
    Err(failure(&ai_http::error_body(r), status))
}
fn read_json<T: serde::de::DeserializeOwned>(r: reqwest::Result<Response>) -> Result<T> {
    let response = checked(r)?;
    let id = ai_http::request_id(&response);
    parse_json(response).inspect_err(|error| ai_http::log(200, error, &id))
}
fn parse_json<T: serde::de::DeserializeOwned>(response: Response) -> Result<T> {
    let mut bytes = Zeroizing::new(Vec::new());
    response
        .take(1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(ai_http::interrupted)?;
    serde_json::from_slice(&bytes).map_err(|_| BAD)
}
fn endpoint(http: &Client, key: &str) -> Result<Url> {
    let config: Value = read_json(
        http.get(format!("{AUTH}/.well-known/openid-configuration"))
            .send(),
    )?;
    let url = Url::parse(config[key].as_str().ok_or(LOGIN)?).map_err(|_| LOGIN)?;
    if config["issuer"] != AUTH || url.origin().ascii_serialization() != AUTH {
        return Err(LOGIN);
    }
    Ok(url)
}
fn decode(s: &str) -> Result<Vec<u8>> {
    B64.decode(s).map_err(|_| LOGIN)
}
fn identity(http: &Client, id: &str, client: &str, nonce: &str) -> Result<String> {
    let (signed, sig) = id.rsplit_once('.').ok_or(LOGIN)?;
    let (header, body) = signed.split_once('.').ok_or(LOGIN)?;
    let h: Value = serde_json::from_slice(&decode(header)?).map_err(|_| LOGIN)?;
    let kid = h["kid"].as_str().ok_or(LOGIN)?;
    if h["alg"] != "RS256" {
        return Err(LOGIN);
    }
    let keys: Value = read_json(http.get(endpoint(http, "jwks_uri")?).send())?;
    let k = keys["keys"]
        .as_array()
        .ok_or(LOGIN)?
        .iter()
        .find(|k| k["kid"] == kid && k["kty"] == "RSA")
        .ok_or(LOGIN)?;
    signature::RsaPublicKeyComponents {
        n: decode(k["n"].as_str().ok_or(LOGIN)?)?,
        e: decode(k["e"].as_str().ok_or(LOGIN)?)?,
    }
    .verify(
        &signature::RSA_PKCS1_2048_8192_SHA256,
        signed.as_bytes(),
        &decode(sig)?,
    )
    .map_err(|_| LOGIN)?;
    let v: Value = serde_json::from_slice(&decode(body)?).map_err(|_| LOGIN)?;
    if v["iss"] != AUTH
        || !(v["aud"] == client || v["aud"] == json!([client]))
        || v["nonce"] != nonce
        || v["exp"].as_u64().unwrap_or_default() <= now()
    {
        return Err(LOGIN);
    }
    v["sub"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or(LOGIN)
}
fn random() -> Result<String> {
    let mut b = [0; 32];
    SystemRandom::new().fill(&mut b).map_err(|_| LOGIN)?;
    Ok(B64.encode(b))
}
fn callback(path: &str, state: &str, client: &str) -> Option<Result<(String, String)>> {
    let query = path.strip_prefix("/auth/callback?")?;
    let mut fields = std::collections::HashMap::new();
    for (k, v) in form_urlencoded::parse(query.as_bytes()) {
        if fields.insert(k.into_owned(), v.into_owned()).is_some() {
            return None;
        }
    }
    if fields.get("state")? != state {
        return None;
    }
    if let Some(e) = fields.get("error") {
        return Some(Err(if e == "access_denied" {
            CANCELLED
        } else {
            failure(e, 403)
        }));
    }
    let id = fields.remove("client_id").unwrap_or_else(|| client.into());
    let code = fields.remove("code").unwrap_or_default();
    Some(
        if code.is_empty()
            || id.is_empty()
            || id == "dynamic_agent_client"
            || (!client.is_empty() && id != client)
        {
            Err(LOGIN)
        } else {
            Ok((id, code))
        },
    )
}
fn wait(listener: TcpListener, state: &str, client: &str) -> Result<(String, String)> {
    listener.set_nonblocking(true).map_err(|_| NET)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        if CANCEL.load(Ordering::Acquire) {
            return Err(CANCELLED);
        }
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            }
            Err(_) => return Err(NET),
        };
        stream.set_nonblocking(false).map_err(|_| NET)?;
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .map_err(|_| NET)?;
        let mut line = String::new();
        if BufReader::new((&stream).take(16384))
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        let Some(path) = line
            .strip_prefix("GET ")
            .and_then(|l| l.split_once(' '))
            .map(|p| p.0)
        else {
            continue;
        };
        if let Some(result) = callback(path, state, client) {
            let _ = stream.write_all("HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\n이 탭을 닫고 안도미에서 연결 결과를 확인하세요.".as_bytes());
            return result;
        }
    }
    Err("gpt_timeout")
}
fn form(
    r: reqwest::blocking::RequestBuilder,
    p: &[(&str, &str)],
) -> reqwest::blocking::RequestBuilder {
    r.header("Content-Type", "application/x-www-form-urlencoded")
        .body(
            form_urlencoded::Serializer::new(String::new())
                .extend_pairs(p.iter().copied())
                .finish(),
        )
}
fn grant(
    http: &Client,
    params: &[(&str, &str)],
    old: Option<&Tokens>,
    active: impl Fn() -> bool,
    progress: &dyn Fn(crate::ai_http::Retry),
) -> Result<Tokens> {
    let request = form(http.post(TOKEN), params);
    let mut t: Tokens = if old.is_some() {
        let r = ai_http::limited(
            request,
            super::Provider::Chatgpt,
            "refresh",
            active,
            progress,
        )?;
        parse_json(checked_status(r)?)?
    } else {
        read_json(request.send())?
    };
    if let Some(prev) = old {
        if t.refresh_token.is_empty() {
            t.refresh_token.clone_from(&prev.refresh_token)
        }
        if t.scope.is_empty() {
            t.scope.clone_from(&prev.scope)
        }
        if t.id_token.is_empty() {
            t.id_token.clone_from(&prev.id_token)
        }
    }
    if !t
        .scope
        .split_ascii_whitespace()
        .any(|s| s == "chatgpt.tokens.use.direct")
    {
        return Err(PLAN);
    }
    if t.access_token.is_empty() || t.refresh_token.is_empty() || t.expires_in == 0 {
        return Err(LOGIN);
    }
    t.expires_at = now().saturating_add(t.expires_in);
    Ok(t)
}
pub(super) fn verify() -> Result<()> {
    Store::read(&Store::directory()?.join("chatgpt.dpapi"))?
        .and_then(|a| a.tokens)
        .ok_or(LOGIN)
        .map(|_| ())
}
pub(super) fn action(action: &str) -> Result<()> {
    let store = Store::lock()?;
    *MODEL.lock().unwrap() = None;
    let mut a = match (action, Store::read(&store.path)) {
        ("logout" | "disconnect_unreadable", Err(UNREADABLE)) => {
            return fs::remove_file(&store.path).map_err(|_| STORE);
        }
        ("disconnect_unreadable", _) => return Err("provider_mismatch"),
        // Never overwrite the damaged file before login actually succeeds.
        ("login", Err(UNREADABLE)) => Store::fresh(),
        (_, result) => result?.unwrap_or_else(Store::fresh),
    };
    if action == "logout" {
        if let Some(t) = a.tokens.take() {
            let revoked = client(15).and_then(|http| {
                let url = endpoint(&http, "revocation_endpoint")?;
                checked(
                    form(
                        http.post(url),
                        &[
                            ("client_id", &*a.client),
                            ("token", &*t.refresh_token),
                            ("token_type_hint", "refresh_token"),
                        ],
                    )
                    .send(),
                )
            });
            store.save(&a)?;
            revoked.map_err(|_| "gpt_revoke")?;
        }
        return Ok(());
    }
    if action != "login" {
        return Err("invalid_input");
    }
    let http = client(15)?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| NET)?;
    let uri = format!(
        "http://{}/auth/callback",
        listener.local_addr().map_err(|_| NET)?
    );
    let state = random()?;
    let nonce = random()?;
    let verifier = random()?;
    let challenge = B64.encode(digest::digest(&digest::SHA256, verifier.as_bytes()));
    let mut url =
        Url::parse("https://auth.openai.com/api/accounts/authorize").map_err(|_| LOGIN)?;
    {
        let mut q = url.query_pairs_mut();
        if a.client.is_empty() {
            q.append_pair("client_id", "dynamic_agent_client")
                .append_pair("agent_name_hint", "안도미");
        } else {
            q.append_pair("client_id", &a.client);
        }
        q.extend_pairs([
            ("ext_agent_host_id", &*a.host),
            ("response_type", "code"),
            ("redirect_uri", &uri),
            (
                "scope",
                "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
            ),
            ("resource", API),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ]);
    }
    crate::trial_ai::open_browser(url.as_str())?;
    let (id, code) = wait(listener, &state, &a.client)?;
    if CANCEL.load(Ordering::Acquire) {
        return Err(CANCELLED);
    }
    let t = grant(
        &http,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", &id),
            ("code", &code),
            ("code_verifier", &verifier),
            ("redirect_uri", &uri),
            ("resource", API),
        ],
        None,
        || !CANCEL.load(Ordering::Acquire),
        &|_| {},
    )?;
    let sub = identity(&http, &t.id_token, &id, &nonce)?;
    if !a.subject.is_empty() && a.subject != sub {
        return Err(LOGIN);
    }
    if CANCEL.load(Ordering::Acquire) {
        return Err(CANCELLED);
    }
    a.client = id;
    a.subject = sub;
    a.tokens = Some(t);
    store.save(&a)
}
use super::Request;
pub(super) fn send(request: Request<'_>, active: impl Fn() -> bool) -> Result<String> {
    infer(request, active, None)
}

pub(super) fn diagnose() -> [&'static str; 3] {
    let mut step = 0;
    let result = infer(
        Request {
            message: &[json!({"role":"user","content":crate::trial_ai::PROMPT})],
            instructions: "",
            max: 8192,
            idle_seconds: 120,
            progress: &|_| {},
            on_text: &mut |_| {},
        },
        || true,
        Some(&mut step),
    );
    let mut report = ["skipped"; 3];
    report[..step].fill("ok");
    report[step] = result.err().unwrap_or("ok");
    report
}

fn select_model(catalog: &Value) -> Result<&str> {
    catalog["models"]
        .as_array()
        .ok_or(BAD)?
        .iter()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| m["slug"].as_str().filter(|s| !s.trim().is_empty()))
        .min_by_key(|slug| {
            const ORDER: [&[&str]; 3] = [&["terra"], &["luna"], &["mini", "instant", "fast"]];
            ORDER
                .iter()
                .position(|group| slug.split('-').any(|part| group.contains(&part)))
                .unwrap_or(ORDER.len())
        })
        .ok_or("gpt_no_models")
}

struct ModelChoice {
    subject: String,
    client: String,
    slug: String,
    selected: Instant,
    levels: Option<Vec<String>>,
    rejected: bool,
}

static MODEL: std::sync::Mutex<Option<ModelChoice>> = std::sync::Mutex::new(None);

fn infer(
    request: Request<'_>,
    active: impl Fn() -> bool,
    mut diagnosis: Option<&mut usize>,
) -> Result<String> {
    let setup = Instant::now();
    let (store, mut a) = Store::open()?;
    // Use the blocking client's per-read idle timeout for generation.
    // A request-level deadline would also cut off an active SSE stream.
    let http = client(request.idle_seconds.max(120))?;
    let t = a.tokens.as_mut().ok_or(LOGIN)?;
    ai_http::timing("account", setup);
    if diagnosis.is_some() || t.expires_at <= now() + 60 {
        let refresh = Instant::now();
        *MODEL.lock().unwrap() = None;
        *t = grant(
            &client(120)?,
            &[
                ("grant_type", "refresh_token"),
                ("client_id", &a.client),
                ("refresh_token", &t.refresh_token),
                ("resource", API),
            ],
            Some(t),
            &active,
            request.progress,
        )
        .inspect_err(|_| ai_http::timing("refresh_failed", refresh))?;
        store.save(&a)?;
        ai_http::timing("refresh", refresh);
    }
    let token = &a.tokens.as_ref().ok_or(LOGIN)?.access_token;
    if !active() {
        return Err("cancelled");
    }
    if let Some(step) = diagnosis.as_deref_mut() {
        *step = 1;
    }
    // Store serializes requests. Restore the choice only after a complete response.
    let lookup = Instant::now();
    let cached = MODEL.lock().unwrap().take().filter(|m| {
        diagnosis.is_none()
            && m.subject == a.subject
            && m.client == a.client
            && m.selected.elapsed() < Duration::from_secs(300)
    });
    let mut model = if let Some(choice) = cached {
        ai_http::timing("models_cached", lookup);
        choice
    } else {
        let response = ai_http::limited(
            http.get(format!("{API}/models"))
                .bearer_auth(token)
                .timeout(Duration::from_secs(120)),
            super::Provider::Chatgpt,
            "models",
            &active,
            request.progress,
        )
        .and_then(checked_status)
        .inspect_err(|_| ai_http::timing("models_failed", lookup))?;
        let id = ai_http::request_id(&response);
        let catalog: Value = parse_json(response).inspect_err(|error| {
            ai_http::timing("models_body_failed", lookup);
            ai_http::log(200, error, &id)
        })?;
        let model = select_model(&catalog).inspect_err(|error| ai_http::log(200, error, &id))?;
        ai_http::model(model);
        ai_http::timing("models", lookup);
        ModelChoice {
            subject: a.subject,
            client: a.client,
            slug: model.to_owned(),
            selected: Instant::now(),
            rejected: false,
            levels: catalog["models"]
                .as_array()
                .and_then(|a| a.iter().find(|m| m["slug"] == model))
                .and_then(|m| m["supported_reasoning_levels"].as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().or(v["effort"].as_str()).map(str::to_owned))
                        .collect()
                }),
        }
    };
    if let Some(step) = diagnosis {
        *step = 2;
    }
    if !active() {
        return Err("cancelled");
    }
    let result = responses(
        &http,
        &format!("{API}/responses"),
        token,
        &mut model,
        request,
        active,
    );
    if result.is_ok() {
        *MODEL.lock().unwrap() = Some(model)
    }
    result
}
fn responses(
    http: &Client,
    url: &str,
    token: &str,
    model: &mut ModelChoice,
    request: Request<'_>,
    active: impl Fn() -> bool,
) -> Result<String> {
    let sent = Instant::now();
    let mut body = json!({"model":model.slug,"input":request.message,"stream":true,"store":false});
    if !request.instructions.is_empty() {
        body["instructions"] = json!(request.instructions);
        if !model.rejected
            && model
                .levels
                .as_ref()
                .is_none_or(|levels| levels.iter().any(|s| s == "low"))
        {
            body["reasoning"] = json!({"effort":"low"})
        }
    }
    let r = loop {
        if !active() {
            return Err("cancelled");
        }
        let r = ai_http::limited(
            http.post(url).bearer_auth(token).json(&body),
            super::Provider::Chatgpt,
            "responses",
            &active,
            request.progress,
        )
        .inspect_err(|_| ai_http::timing("response_failed", sent))?;
        let status = r.status().as_u16();
        if status == 200 {
            break r;
        }
        let code = ai_http::error_body(r);
        if status == 400
            && body.get("reasoning").is_some()
            && !matches!(
                failure(&code, status),
                LOGIN | PLAN | "gpt_busy" | "gpt_limit" | "ai_unavailable"
            )
        {
            body.as_object_mut().unwrap().remove("reasoning");
            model.rejected = true;
            ai_http::timing("effort_rejected", sent);
            continue;
        }
        ai_http::timing("response_failed", sent);
        return Err(failure(&code, status));
    };
    let id = ai_http::request_id(&r);
    ai_http::timing("headers", sent);
    let result = stream(r, request.max, &id, active, request.on_text).inspect_err(|error| {
        if matches!(
            *error,
            "ai_timeout"
                | "stream_interrupted"
                | "invalid_response"
                | "token_limit"
                | "empty_reply"
        ) {
            ai_http::log(200, error, &id)
        }
    });
    ai_http::timing("response_total", sent);

    result
}
fn stream(
    input: impl Read,
    max: usize,
    id: &str,
    active: impl Fn() -> bool,
    on_text: &mut dyn FnMut(&str),
) -> Result<String> {
    let mut waiting = Instant::now();
    let mut first = Some(waiting);
    let mut out = String::new();
    for line in BufReader::new(input.take(16 * 1024 * 1024)).lines() {
        if !active() {
            return Err("cancelled");
        }
        let line = line.map_err(ai_http::interrupted).inspect_err(|error| {
            if *error == "ai_timeout" {
                ai_http::timing(
                    if first.is_some() {
                        "before_delta_timeout"
                    } else {
                        "stream_timeout"
                    },
                    waiting,
                );
            }
        })?;
        waiting = Instant::now();
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        if data.trim() == "[DONE]" {
            break;
        }
        let v: Value = serde_json::from_str(data).map_err(|e| {
            if e.is_eof() {
                "stream_interrupted"
            } else {
                BAD
            }
        })?;
        match v["type"].as_str() {
            Some("response.output_text.delta") => {
                if let Some(start) = first.take() {
                    ai_http::timing("headers_to_delta", start);
                }
                let delta = v["delta"].as_str().ok_or(BAD)?;
                out.push_str(delta);
                if out.len() > max {
                    return Err(BAD);
                }
                if !active() {
                    return Err("cancelled");
                }
                on_text(delta);
                if !active() {
                    return Err("cancelled");
                }
            }
            Some("response.completed") => {
                return if out.trim().is_empty() {
                    Err("empty_reply")
                } else {
                    Ok(out.trim().to_owned())
                }
            }
            Some("response.incomplete") => return Err("token_limit"),
            Some("error" | "response.failed") => {
                let code = v["response"]["error"]["code"]
                    .as_str()
                    .or(v["error"]["code"].as_str())
                    .or(v["code"].as_str())
                    .unwrap_or_default();
                ai_http::log(200, code, id);
                return Err(failure(code, 200));
            }
            _ => (),
        }
    }
    Err("stream_interrupted")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bind_callback_to_attempt() {
        let path = "/auth/callback?state=x&client_id=c&code=a%2Bb";
        assert!(callback(path, "y", "").is_none());
        assert_eq!(callback(path, "x", "d"), Some(Err(LOGIN)));
        assert_eq!(
            callback(path, "x", ""),
            Some(Ok(("c".into(), "a+b".into())))
        );
        assert_eq!(
            callback("/auth/callback?state=x&error=access_denied", "x", ""),
            Some(Err(CANCELLED))
        );
    }
    #[test]
    fn catalog_and_errors() {
        let mut models = vec![json!({"slug":"hidden-terra","visibility":"hide"})];
        for slug in ["first", "other", "x-fast", "x-luna", "gpt-6.1-terra"] {
            models.push(json!({"slug":slug,"visibility":"list"}));
            assert_eq!(
                select_model(&json!({"models":models})),
                Ok(if slug == "other" { "first" } else { slug })
            );
        }

        assert_eq!(select_model(&json!({"models":[]})), Err("gpt_no_models"));
        assert_eq!(
            select_model(
                &json!({"models":[{"visibility":"list","slug":"a"},{"visibility":"list","slug":"b-mini"}]})
            ),
            Ok("b-mini")
        );
        assert_eq!(
            failure("subscription_sharing_unsupported_capability", 400),
            "gpt_unsupported"
        );
        assert_eq!(
            failure("subscription_sharing_usage_unavailable", 0),
            "ai_unavailable"
        );
    }
    #[test]
    fn progress_keeps_slow_drafts_alive_but_silence_times_out() {
        // Scale 90/120/300 seconds to milliseconds. The first text arrives
        // after the entire idle budget, with only progress events before it.
        for silent in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            let server = std::thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buf = [0; 2048];
                assert!(socket.read(&mut buf).unwrap() > 0);
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
                    .unwrap();
                for event in ["created", "in_progress", "reasoning_summary_text.delta"] {
                    std::thread::sleep(Duration::from_millis(140));
                    writeln!(socket, "data: {{\"type\":\"response.{event}\"}}\n").unwrap();
                }
                if silent {
                    let _ = rx.recv_timeout(Duration::from_secs(3));
                } else {
                    socket.write_all(b"data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n\ndata: {\"type\":\"response.completed\"}\n\n").unwrap();
                }
            });
            let http = ai_http::builder(Duration::from_millis(300))
                .no_proxy()
                .build()
                .unwrap();
            let r = ai_http::send(http.get(format!("http://{addr}"))).unwrap();
            let result = stream(r, 8, "", || true, &mut |_| {});
            drop(tx);
            server.join().unwrap();
            assert_eq!(
                result.as_deref(),
                if silent { Err(&"ai_timeout") } else { Ok("ok") }
            );
        }
    }

    #[test]
    fn only_complete_streams() {
        let text = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n";
        assert_eq!(
            stream(text.as_bytes(), 5, "", || true, &mut |_| {}),
            Err("stream_interrupted")
        );
        let failed=text.to_owned()+"data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}\n";
        assert_eq!(
            stream(failed.as_bytes(), 5, "", || true, &mut |_| {}),
            Err("gpt_limit")
        );
        let limited = "data: {\"type\":\"error\",\"code\":\"rate_limit_exceeded\"}\n";
        assert_eq!(
            stream(limited.as_bytes(), 5, "", || true, &mut |_| {}),
            Err("gpt_busy")
        );
        let done = text.to_owned() + "data: {\"type\":\"response.completed\"}\n";
        assert_eq!(
            stream(done.as_bytes(), 5, "", || true, &mut |_| {}),
            Ok("ok".into())
        );
        assert_eq!(
            stream(done.as_bytes(), 1, "", || true, &mut |_| {}),
            Err(BAD)
        );
    }
    #[test]
    fn response_wire_retry_and_cancellation() {
        use std::sync::mpsc;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/responses", listener.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            for (i, status) in [400, 200, 200, 401, 429, 400, 200].into_iter().enumerate() {
                let (mut socket, _) = listener.accept().unwrap();
                let mut input = BufReader::new(&socket);
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    assert!(input.read_line(&mut line).unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap()
                    }
                }
                let mut bytes = vec![0; length];
                input.read_exact(&mut bytes).unwrap();
                let body: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(body["instructions"], "rules");
                assert_eq!(
                    body["input"],
                    json!([{"role":"user","content":"start"},{"role":"assistant","content":"ask"},{"role":"user","content":"data"}])
                );
                assert_eq!(body["stream"], true);
                assert_eq!(body["store"], false);
                for field in [
                    "max_output_tokens",
                    "temperature",
                    "prompt_cache_retention",
                    "service_tier",
                    "text",
                ] {
                    assert!(body.get(field).is_none());
                }
                if matches!(i, 1 | 2) {
                    assert!(body.get("reasoning").is_none())
                } else {
                    assert_eq!(body["reasoning"]["effort"], "low")
                }
                write!(
                    socket,
                    "HTTP/1.1 {status} Test\r\nRetry-After: 60\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
                if status != 200 {
                    socket
                        .write_all(if i == 5 {
                            br#"{"error":{"code":"subscription_sharing_usage_limit_exceeded"}}"#
                        } else {
                            br#"{"error":{"code":"unknown_code"}}"#
                        })
                        .unwrap();
                    continue;
                }
                for delta in ["a", "b"] {
                    writeln!(
                        socket,
                        "data: {{\"type\":\"response.output_text.delta\",\"delta\":\"{delta}\"}}\n"
                    )
                    .unwrap();
                    assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), delta);
                    if i == 6 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                if i != 6 {
                    socket
                        .write_all(b"data: {\"type\":\"response.completed\"}\n")
                        .unwrap()
                }
            }
        });
        let http = ai_http::builder(Duration::from_secs(5))
            .no_proxy()
            .build()
            .unwrap();
        let mut model = ModelChoice {
            subject: String::new(),
            client: String::new(),
            slug: "mini".into(),
            levels: Some(vec!["low".into(), "minimal".into()]),
            selected: Instant::now(),
            rejected: false,
        };
        for (i, want) in [
            Ok("ab"),
            Ok("ab"),
            Err(LOGIN),
            Err("gpt_busy"),
            Err("gpt_limit"),
            Err("cancelled"),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 2 {
                model.rejected = false
            }
            let active = std::cell::Cell::new(true);
            let result = responses(
                &http,
                &url,
                "test",
                &mut model,
                Request {
                    message: &[
                        json!({"role":"user","content":"start"}),
                        json!({"role":"assistant","content":"ask"}),
                        json!({"role":"user","content":"data"}),
                    ],
                    instructions: "rules",
                    max: 16,
                    idle_seconds: 5,
                    progress: &|_| {},
                    on_text: &mut |delta| {
                        tx.send(delta.to_owned()).unwrap();
                        active.set(i != 5)
                    },
                },
                || active.get(),
            );
            assert_eq!(result, want.map(str::to_owned));
        }
        worker.join().unwrap();
    }
}
