use super::*;
use api::Sender;
use keys::Provider;
use reqwest::{RequestBuilder, Response as Upstream};
use tokio::time::timeout;
use zeroize::Zeroizing;
const LOGIN: &str = "gpt_login";
const PLAN: &str = "gpt_plan";
const BAD: &str = "invalid_response";
#[derive(Clone)]
pub struct Model {
    slug: String,
    low: bool,
    at: Instant,
}
pub fn failure(code: &str, status: u16) -> &'static str {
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
            _ => status_error(status),
        },
    }
}
fn select_model(catalog: &V) -> Result<&str> {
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
fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let header = |name: &str| headers.get(name)?.to_str().ok()?.trim().parse::<u64>().ok();
    header("retry-after-ms")
        .map(Duration::from_millis)
        .or_else(|| header("retry-after").map(Duration::from_secs))
        .or_else(|| {
            let date = headers.get("retry-after")?.to_str().ok()?;
            let until = jiff::fmt::rfc2822::parse(date).ok()?.timestamp();
            let seconds = until.as_second() - jiff::Timestamp::now().as_second();
            Some(Duration::from_secs(seconds.max(0) as u64))
        })
}

fn delay(server: Option<Duration>, attempt: u32) -> Duration {
    server
        .unwrap_or_default()
        // A repeated short Retry-After must not reset exponential backoff.
        .max(Duration::from_secs(2 << attempt))
}

fn status_error(status: u16) -> &'static str {
    match status {
        407 => "proxy_auth",
        408 | 504 => "ai_timeout",
        500..=599 => "ai_unavailable",
        300..=399 => "ai_redirect",
        _ => "ai_rejected",
    }
}
pub(super) async fn access(app: &App, s: &Session) -> Result<Zeroizing<String>> {
    let mut slot = s.tokens.lock().await;
    let t = slot.as_ref().ok_or(LOGIN)?;
    if t.expires > auth::now() + 60 {
        return Ok(t.access.clone());
    }
    let refreshed = if let Some(refresh) = &t.refresh {
        auth::grant(
            app,
            vec![("grant_type", "refresh_token"), ("refresh_token", refresh)],
            Some(t),
        )
        .await
    } else {
        Err(LOGIN)
    };
    match refreshed {
        Ok(next) => {
            let permission = next.permission(&app.cfg);
            *s.ai.lock().unwrap() = permission;
            *s.model.lock().unwrap() = None;
            let token = next.access.clone();
            *slot = Some(next);
            if permission != "ready" {
                return Err(PLAN);
            }
            Ok(token)
        }
        Err(e) => {
            if e == LOGIN {
                *slot = None
            }
            Err(e)
        }
    }
}
pub fn code(v: &V) -> &str {
    let v = v.get(0).unwrap_or(v);
    [
        &v["response"]["error"]["code"],
        &v["error"]["code"],
        &v["result_code"],
        &v["code"],
        &v["error"]["type"],
        &v["error"],
    ]
    .into_iter()
    .find_map(V::as_str)
    .unwrap_or_default()
}
async fn limited(
    session: &Session,
    req: RequestBuilder,
    events: &Sender,
    idle: Duration,
) -> Result<Upstream> {
    let mut remaining = Duration::from_secs(15);
    for attempt in 0..=2 {
        let r = timeout(idle, req.try_clone().ok_or("invalid_input")?.send())
            .await
            .map_err(|_| "ai_timeout")?
            .map_err(|e| {
                if e.is_timeout() {
                    "ai_timeout"
                } else {
                    "connection"
                }
            })?;
        if let Some(id) = r
            .headers()
            .get("x-request-id")
            .and_then(|h| h.to_str().ok())
            .filter(|s| {
                s.starts_with("req_")
                    && s.len() <= 96
                    && (session.provider == Provider::Chatgpt
                        || session
                            .key
                            .lock()
                            .unwrap()
                            .as_ref()
                            .is_some_and(|key| !s.contains(key.as_str())))
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            })
        {
            eprintln!(
                "{} upstream={} request_id={id}",
                jiff::Timestamp::now(),
                r.status().as_u16()
            );
        }
        if r.status() != 429 {
            return Ok(r);
        }
        let server = retry_after(r.headers());
        let wait = delay(server, attempt);
        let err = timeout(idle, r.json::<V>())
            .await
            .map_err(|_| "ai_timeout")?
            .unwrap_or_default();
        let e = session.provider.limit(code(&err));
        let quota = matches!(e, "gpt_limit" | "openai_quota");
        if quota || attempt == 2 || wait > remaining {
            if let Some(d) = server {
                events.emit("cooldown", json!([e, d.as_millis()]))
            }
            return Err(e);
        }
        remaining -= wait;
        events.emit("retry", json!(wait.as_millis()));
        tokio::time::sleep(wait).await;
        events.emit("retry", json!(0));
    }
    Err("gpt_busy")
}
async fn model(app: &App, s: &Session, events: &Sender, token: &str) -> Result<Model> {
    if let Some(m) = s
        .model
        .lock()
        .unwrap()
        .as_ref()
        .filter(|m| m.at.elapsed().as_secs() < 300)
    {
        return Ok(m.clone());
    }
    let c = &app.cfg;
    if !c.model.is_empty() {
        return Ok(Model {
            slug: c.model.clone(),
            low: true,
            at: Instant::now(),
        });
    }
    let idle = Duration::from_secs(120);
    let r = limited(
        s,
        app.http
            .get(format!("{}/models", c.api))
            .bearer_auth(token)
            .timeout(idle),
        events,
        idle,
    )
    .await?;
    let status = r.status().as_u16();
    let catalog = r.json::<V>().await.unwrap_or_default();
    if status != 200 {
        return Err(failure(code(&catalog), status));
    }
    let slug = select_model(&catalog)?;
    let low = catalog["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["slug"] == slug)
        .and_then(|m| m["supported_reasoning_levels"].as_array())
        .is_none_or(|a| a.iter().any(|l| l == "low" || l["effort"] == "low"));
    Ok(Model {
        slug: slug.into(),
        low,
        at: Instant::now(),
    })
}
pub struct Prompt<'a> {
    pub input: Vec<V>,
    pub instructions: &'a str,
    pub chat: bool,
}
pub async fn send(
    app: &App,
    s: &Session,
    events: &Sender,
    p: Prompt<'_>,
    on_text: impl FnMut(&str),
) -> Result<String> {
    if s.provider != Provider::Chatgpt {
        return send_key(app, s, events, p, on_text).await;
    }
    let token = access(app, s).await?;
    let mut m = model(app, s, events, &token).await?;
    let mut body = json!({"model":m.slug,"input":p.input,"stream":true,"store":false});
    if !p.instructions.is_empty() {
        body["instructions"] = json!(p.instructions);
        if m.low {
            body["reasoning"] = json!({"effort":"low"})
        }
    }
    let idle = Duration::from_secs(if p.chat { 120 } else { 300 });
    let r = loop {
        let req = app
            .http
            .post(format!("{}/responses", app.cfg.api))
            .bearer_auth(&*token)
            .json(&body);
        let r = limited(s, req, events, idle).await?;
        let status = r.status().as_u16();
        if status == 200 {
            break r;
        }
        let v = timeout(idle, r.json::<V>())
            .await
            .map_err(|_| "ai_timeout")?
            .unwrap_or_default();
        let err = failure(code(&v), status);
        if status == 400
            && body.get("reasoning").is_some()
            && !matches!(
                err,
                LOGIN | PLAN | "gpt_busy" | "gpt_limit" | "ai_unavailable"
            )
        {
            body.as_object_mut().unwrap().remove("reasoning");
            m.low = false;
            continue;
        }
        return Err(err);
    };
    let reply = stream(s, r, idle, if p.chat { 16384 } else { 128 * 1024 }, on_text).await?;
    *s.model.lock().unwrap() = Some(m);
    Ok(reply)
}
async fn send_key(
    app: &App,
    s: &Session,
    events: &Sender,
    p: Prompt<'_>,
    on_text: impl FnMut(&str),
) -> Result<String> {
    let url = format!("{}/responses", app.cfg.api);
    let mut body = json!({"model":app.cfg.openai_model,"input":p.input,"stream":true,"store":false,"reasoning":{"effort":"low"}});
    if !p.instructions.is_empty() {
        body["instructions"] = json!(p.instructions)
    }
    {
        let key = s.key.lock().unwrap();
        if keys::contains(&body, key.as_ref().ok_or("invalid_key")?) {
            return Err("invalid_input");
        }
    }
    let idle = Duration::from_secs(if p.chat { 120 } else { 300 });

    loop {
        let req = app
            .http
            .post(&url)
            .header("authorization", keys::authorization(s)?)
            .json(&body);
        let r = limited(s, req, events, idle).await?;
        let status = r.status().as_u16();
        match status {
            200 => {
                return stream(s, r, idle, if p.chat { 16384 } else { 128 * 1024 }, on_text).await
            }
            401 => return Err("invalid_key"),
            403 | 404 => return Err("key_no_access"),
            400 => {
                let err = timeout(idle, r.json::<V>())
                    .await
                    .map_err(|_| "ai_timeout")?
                    .unwrap_or_default();
                let detail = err.get(0).unwrap_or(&err);
                let reason = detail["error"]["param"].as_str().unwrap_or_default();
                let message = detail["error"]["message"].as_str().unwrap_or_default();
                let reasoning = reason.contains("reasoning")
                    || message.to_ascii_lowercase().contains("reasoning");
                if reasoning && body.as_object_mut().unwrap().remove("reasoning").is_some() {
                    continue;
                }
                return Err("ai_rejected");
            }
            _ => return Err(status_error(status)),
        }
    }
}
async fn stream(
    session: &Session,
    mut r: Upstream,
    idle: Duration,
    max: usize,
    mut on_text: impl FnMut(&str),
) -> Result<String> {
    let mut line = Vec::new();
    let mut total = 0;
    let mut out = String::new();
    'stream: while let Some(chunk) = timeout(idle, r.chunk())
        .await
        .map_err(|_| "ai_timeout")?
        .map_err(|_| "stream_interrupted")?
    {
        total += chunk.len();
        if total > 16 * 1024 * 1024 {
            return Err(BAD);
        }
        for part in chunk.split_inclusive(|b| *b == b'\n') {
            line.extend_from_slice(part);
            if !line.ends_with(b"\n") {
                continue;
            }
            let bytes = std::mem::take(&mut line);
            let Some(data) = bytes.strip_prefix(b"data:") else {
                continue;
            };
            if data.trim_ascii() == b"[DONE]" {
                break 'stream;
            }
            let v: V = serde_json::from_slice(data).map_err(|e| {
                if e.is_eof() {
                    "stream_interrupted"
                } else {
                    BAD
                }
            })?;
            let delta = match v["type"].as_str() {
                Some("response.output_text.delta") => Some(v["delta"].as_str().ok_or(BAD)?),
                Some("response.completed") => return complete(out),
                Some("response.incomplete") => return Err("token_limit"),
                Some("response.failed" | "error") => {
                    return Err(match session.provider {
                        Provider::Chatgpt => failure(code(&v), 200),
                        _ => match code(&v) {
                            "invalid_api_key" => "invalid_key",
                            "insufficient_quota" => "openai_quota",
                            "rate_limit_exceeded" => "openai_limit",
                            _ => "ai_rejected",
                        },
                    })
                }
                _ => None,
            };
            if let Some(delta) = delta {
                out.push_str(delta);
                if out.len() > max {
                    return Err(BAD);
                }
                if let Some(key) = session.key.lock().unwrap().as_ref() {
                    let start = out.len().saturating_sub(delta.len() + key.len());
                    if out.as_bytes()[start..]
                        .windows(key.len())
                        .any(|w| w == key.as_bytes())
                    {
                        return Err(BAD);
                    }
                }
                on_text(delta)
            }
        }
    }
    Err("stream_interrupted")
}
fn complete(out: String) -> Result<String> {
    if out.trim().is_empty() {
        Err("empty_reply")
    } else {
        Ok(out.trim().to_owned())
    }
}
