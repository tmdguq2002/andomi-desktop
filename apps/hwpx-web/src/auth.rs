use super::*;
use axum::http::{header::SET_COOKIE, request::Parts};
use reqwest::Url;
use ring::{digest, signature};
use session::random;
use std::net::IpAddr;
use zeroize::Zeroizing;

struct Transaction {
    at: Instant,
    state: String,
    nonce: String,
    verifier: String,
    tab: bool,
}
#[derive(Default)]
pub struct Transactions {
    pending: HashMap<String, Transaction>,
    rates: HashMap<IpAddr, Vec<Instant>>,
}
impl Transactions {
    pub fn clean(&mut self) {
        self.pending.retain(|_, t| t.at.elapsed().as_secs() < 600);
        self.rates.retain(|_, times| {
            times.retain(|t| t.elapsed().as_secs() < 60);
            !times.is_empty()
        });
    }
    fn consume(&mut self, id: &str, query: &HashMap<String, String>) -> Result<Transaction> {
        let t = self.pending.remove(id).ok_or("invalid")?;
        if t.at.elapsed().as_secs() >= 600 || query.get("state") != Some(&t.state) {
            return Err("invalid");
        }
        if query.contains_key("error") {
            return Err("denied");
        }
        Ok(t)
    }
}
pub struct Tokens {
    pub access: Zeroizing<String>,
    pub refresh: Option<Zeroizing<String>>,
    pub expires: i64,
    scope: String,
    id: Option<Zeroizing<String>>,
}
impl Tokens {
    pub fn permission(&self, c: &Config) -> &'static str {
        if c.plan.is_empty() {
            "not_configured"
        } else if c
            .plan
            .split_whitespace()
            .all(|p| self.scope.split_whitespace().any(|s| p == s))
        {
            "ready"
        } else {
            "not_granted"
        }
    }
}
pub fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}
async fn cached(app: &App, url: &str, keys: bool, force: bool) -> Result<V> {
    let mut slot = if keys { &app.keys } else { &app.discovery }.lock().await;
    if let Some((_, v)) = slot
        .as_ref()
        .filter(|(t, _)| !force && t.elapsed().as_secs() < 3600)
    {
        return Ok(v.clone());
    }
    let v: V = app
        .http
        .get(url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "connection")?
        .json()
        .await
        .map_err(|_| "invalid_response")?;
    if !keys {
        if v["issuer"] != app.cfg.issuer {
            return Err("issuer");
        }
        let origin = Url::parse(&app.cfg.issuer).map_err(|_| "issuer")?.origin();
        for (key, val) in v.as_object().ok_or("issuer")? {
            if key.ends_with("_endpoint") || key == "jwks_uri" {
                let u = Url::parse(val.as_str().ok_or("issuer")?).map_err(|_| "issuer")?;
                if u.origin() != origin
                    || !u.username().is_empty()
                    || u.password().is_some()
                    || u.fragment().is_some()
                {
                    return Err("issuer");
                }
            }
        }
    }
    *slot = Some((Instant::now(), v.clone()));
    Ok(v)
}
async fn endpoint(app: &App, key: &str) -> Result<String> {
    let url = format!("{}/.well-known/openid-configuration", app.cfg.issuer);
    cached(app, &url, false, false).await?[key]
        .as_str()
        .map(str::to_owned)
        .ok_or("issuer")
}
fn decode(s: &str) -> Result<Vec<u8>> {
    URL64.decode(s).map_err(|_| "invalid")
}
pub(super) async fn verify(app: &App, id: &str, nonce: &str) -> Result<V> {
    let (signed, sig) = id.rsplit_once('.').ok_or("invalid")?;
    let (head, body) = signed.split_once('.').ok_or("invalid")?;
    let h: V = serde_json::from_slice(&decode(head)?).map_err(|_| "invalid")?;
    if h["alg"] != "RS256" {
        return Err("invalid");
    }
    let kid = h["kid"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("invalid")?;
    let url = endpoint(app, "jwks_uri").await?;
    for force in [false, true] {
        let keys = cached(app, &url, true, force).await?;
        let Some(k) = keys["keys"].as_array().ok_or("invalid")?.iter().find(|k| {
            k["kid"] == kid
                && k["kty"] == "RSA"
                && (k["alg"].is_null() || k["alg"] == "RS256")
                && (k["use"].is_null() || k["use"] == "sig")
        }) else {
            continue;
        };
        let bytes = |key: &str| decode(k[key].as_str().ok_or("invalid")?);
        signature::RsaPublicKeyComponents {
            n: bytes("n")?,
            e: bytes("e")?,
        }
        .verify(
            &signature::RSA_PKCS1_2048_8192_SHA256,
            signed.as_bytes(),
            &decode(sig)?,
        )
        .map_err(|_| "invalid")?;
        let v: V = serde_json::from_slice(&decode(body)?).map_err(|_| "invalid")?;
        let c = &app.cfg;
        let exp = v["exp"].as_i64().ok_or("invalid")?;
        let iat = v["iat"].as_i64().ok_or("invalid")?;
        if v["iss"] != c.issuer
            || !(v["aud"] == c.client || v["aud"] == json!([c.client]))
            || exp <= now() - 5
            || iat > now() + 5
            || iat >= exp
            || v["nonce"] != nonce
            || v["sub"].as_str().is_none_or(|s| s.trim().is_empty())
        {
            return Err("invalid");
        }
        return Ok(v);
    }
    Err("invalid")
}
fn redirect(path: &str) -> Response {
    axum::response::Redirect::to(path).into_response()
}
fn set(res: &mut Response, c: &Config, login: bool, id: &str) {
    res.headers_mut()
        .append(SET_COOKIE, session::cookie(c, login, id).parse().unwrap());
}
fn query(r: &Parts) -> HashMap<String, String> {
    form_urlencoded::parse(r.uri.query().unwrap_or_default().as_bytes())
        .into_owned()
        .collect()
}
pub async fn login(app: &App, r: &Parts) -> Result<Response> {
    let c = &app.cfg;
    if c.client.is_empty() {
        return Ok(redirect("/?login=not_ready"));
    }
    let ip = keys::network(&r.headers);
    {
        let mut store = app.login.lock().unwrap();
        store.clean();
        let times = store.rates.entry(ip).or_default();
        if times.len() >= 20 {
            return Err("rate_limit");
        }
        times.push(Instant::now())
    }
    let Ok(endpoint) = endpoint(app, "authorization_endpoint").await else {
        return Ok(redirect("/?login=failed"));
    };
    let mut u = Url::parse(&endpoint).map_err(|_| "login_not_ready")?;
    let id = random();
    let t = Transaction {
        at: Instant::now(),
        state: random(),
        nonce: random(),
        verifier: random(),
        tab: query(r).get("tab").is_some_and(|s| s == "1"),
    };
    let challenge = URL64.encode(digest::digest(&digest::SHA256, t.verifier.as_bytes()));
    let scope = format!("{} {}", c.scopes, c.plan);
    u.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", &c.client),
        ("redirect_uri", &format!("{}auth/callback", c.public)),
        ("scope", scope.trim()),
        ("state", &t.state),
        ("nonce", &t.nonce),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    if !c.resource.is_empty() {
        u.query_pairs_mut().append_pair("resource", &c.resource);
    }
    let mut store = app.login.lock().unwrap();
    if store.pending.len() >= 1000 {
        let oldest = store
            .pending
            .iter()
            .min_by_key(|(_, t)| t.at)
            .unwrap()
            .0
            .clone();
        store.pending.remove(&oldest);
    }
    store.pending.insert(id.clone(), t);
    let mut res = redirect(u.as_str());
    *res.status_mut() = StatusCode::FOUND;
    set(&mut res, c, true, &id);
    Ok(res)
}
async fn post<'a>(
    app: &'a App,
    key: &str,
    mut fields: Vec<(&str, &'a str)>,
) -> Result<reqwest::Response> {
    let c = &app.cfg;
    let mut req = app
        .http
        .post(endpoint(app, key).await?)
        .timeout(Duration::from_secs(30));
    if let Some(secret) = &c.secret {
        let encode = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
        req = req.basic_auth(encode(&c.client), Some(encode(secret)));
    } else {
        fields.push(("client_id", &c.client))
    }
    if key == "token_endpoint" && !c.resource.is_empty() {
        fields.push(("resource", &c.resource))
    }
    req.form(&fields).send().await.map_err(|_| "connection")
}
pub async fn grant(app: &App, fields: Vec<(&str, &str)>, old: Option<&Tokens>) -> Result<Tokens> {
    let r = post(app, "token_endpoint", fields).await?;
    let status = r.status().as_u16();
    let mut v: V = r.json().await.map_err(|_| "invalid_response")?;
    if status != 200 {
        return Err(openai::failure(
            v["error"].as_str().unwrap_or_default(),
            status,
        ));
    }
    let mut take = |k: &str| match v.get_mut(k)?.take() {
        V::String(s) if !s.is_empty() => Some(Zeroizing::new(s)),
        _ => None,
    };
    let access = take("access_token").ok_or("invalid_response")?;
    let refresh = take("refresh_token").or_else(|| old?.refresh.clone());
    let id = take("id_token");
    let scope = v["scope"]
        .as_str()
        .or_else(|| Some(old?.scope.as_str()))
        .unwrap_or_default()
        .into();
    let expires = now().saturating_add(v["expires_in"].as_i64().unwrap_or(3600));
    Ok(Tokens {
        access,
        refresh,
        id,
        scope,
        expires,
    })
}
async fn exchange(app: &App, r: &Parts) -> Result<Response> {
    let c = &app.cfg;
    let q = query(r);
    let id = session::read(c, &r.headers, true).ok_or("invalid")?;
    let t = app.login.lock().unwrap().consume(id, &q)?;
    let code = q.get("code").filter(|s| !s.is_empty()).ok_or("invalid")?;
    let tokens = grant(
        app,
        vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", &t.verifier),
            ("redirect_uri", &format!("{}auth/callback", c.public)),
        ],
        None,
    )
    .await?;
    let claims = verify(app, tokens.id.as_ref().ok_or("invalid")?, &t.nonce).await?;
    let s = Session::new(app, &claims, tokens);
    let id = session::install(app, &r.headers, s)?;
    let mut res = redirect(if t.tab { "/?login=done" } else { "/" });
    set(&mut res, c, false, &id);
    Ok(res)
}
pub async fn callback(app: &App, r: &Parts) -> Response {
    let mut res = exchange(app, r).await.unwrap_or_else(|e| {
        redirect(match e {
            "denied" => "/?login=denied",
            "busy" => "/?login=busy",
            _ => "/?login=failed",
        })
    });
    set(&mut res, &app.cfg, true, "");
    res
}
pub async fn logout(app: &App, r: &Parts) -> Result<Response> {
    let s = session::require(app, r)?;
    s.end();
    app.sessions
        .lock()
        .unwrap()
        .remove(session::read(&app.cfg, &r.headers, false).unwrap());
    let tokens = s.tokens.lock().await.take();
    let revoked = if let Some(token) = tokens.and_then(|t| t.refresh) {
        post(
            app,
            "revocation_endpoint",
            vec![("token", &token), ("token_type_hint", "refresh_token")],
        )
        .await
        .is_ok_and(|r| r.status().is_success())
    } else {
        true
    };
    let mut res = Json(json!({"revoked":revoked})).into_response();
    set(&mut res, &app.cfg, false, "");
    Ok(res)
}

#[cfg(test)]
#[test]
fn single_use_transactions() {
    let mut store = Transactions::default();
    for (age, key, state, denied, valid) in [
        (0, "other", "ok", false, false),
        (600, "id", "ok", false, false),
        (0, "id", "", false, false),
        (0, "id", "wrong", false, false),
        (0, "id", "ok", true, false),
        (0, "id", "ok", false, true),
    ] {
        store.pending.insert(
            "id".into(),
            Transaction {
                at: Instant::now() - Duration::from_secs(age),
                state: "ok".into(),
                nonce: random(),
                verifier: random(),
                tab: false,
            },
        );
        let mut q = HashMap::new();
        if !state.is_empty() {
            q.insert("state".into(), state.into());
        }
        if denied {
            q.insert("error".into(), "access_denied".into());
        }
        assert_eq!(store.consume(key, &q).is_ok(), valid);
        q.insert("state".into(), "ok".into());
        assert!(store.consume(key, &q).is_err());
    }
}
