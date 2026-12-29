use super::*;
use axum::{
    body::{to_bytes, Body},
    routing::{get, post},
    Form,
};
use reqwest::Url;
use ring::{rand::SystemRandom, signature};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

fn config(items: &[(&str, &str)]) -> Result<Config> {
    Config::load(|k| {
        items
            .iter()
            .find(|(key, _)| k == format!("HWPX_{key}"))
            .map(|(_, v)| v.to_string())
            .or_else(|| match k {
                "HWPX_PUBLIC_URL" => Some("https://example.org/".into()),
                "HWPX_ASSETS" => Some(".".into()),
                _ => None,
            })
    })
}
#[test]
fn production_guards() {
    for item in [
        ("TEST_ISSUER", "http://127.0.0.1"),
        ("TEST_API", "http://127.0.0.1"),
        ("LISTEN", "0.0.0.0:4190"),
    ] {
        assert!(config(&[item]).is_err())
    }
    let c = config(&[]).unwrap();
    assert_eq!(
        session::cookie(&c, false, "v"),
        "__Host-hwpx_sid=v; Path=/; HttpOnly; Secure; SameSite=Lax"
    );
    assert_eq!(
        session::cookie(&c, true, "v"),
        "__Host-hwpx_login=v; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=600"
    );
}
async fn body(r: Response) -> String {
    String::from_utf8(
        to_bytes(r.into_body(), 32 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}
async fn request(app: &App, path: &str, cookie: &str, csrf: &str, payload: Option<V>) -> Response {
    let mut req = axum::http::Request::builder()
        .uri(path)
        .header("cookie", cookie)
        .header("x-hwpx-csrf", csrf);
    if payload.is_some() {
        req = req.method("POST").header("origin", &app.cfg.origin)
    }
    handle(
        State(app.clone()),
        req.body(Body::from(
            payload.map(|v| v.to_string()).unwrap_or_default(),
        ))
        .unwrap(),
    )
    .await
}
#[tokio::test]
async fn disabled_and_headers() {
    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let fixture = Fixture(std::env::temp_dir().join(format!("hwpx-{}", session::random())));
    let root = &fixture.0;
    std::fs::create_dir_all(root.join("studio")).unwrap();
    std::fs::write(
        root.join("login.html"),
        r#"<html data-login-ready="__HWPX_LOGIN_READY__">"#,
    )
    .unwrap();
    std::fs::write(
        root.join("studio/index.html"),
        "<head><script src='main.js'></script>",
    )
    .unwrap();
    std::fs::write(root.join("studio/studio-init.js"), "__HWPX_ORIGIN__").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let secret = root.join("secret");
        std::fs::write(&secret, "TOKEN_MARK").unwrap();
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(config(&[("CLIENT_SECRET_FILE", secret.to_str().unwrap())]).is_err());
    }
    let app = Server::new(config(&[("ASSETS", root.to_str().unwrap())]).unwrap()).unwrap();
    let r = request(&app, "/", "", "", None).await;
    assert_eq!(r.headers()["cache-control"], "no-store");
    assert!(!r.headers().contains_key("access-control-allow-origin"));
    assert!(r.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .contains("https://example.org/auth/key "));
    assert!(body(r).await.contains("data-login-ready=\"false\""));
    assert_eq!(
        request(&app, "/auth/login", "", "", None).await.headers()["location"],
        "/?login=not_ready"
    );
    let configured = Server::new(
        config(&[("ASSETS", root.to_str().unwrap()), ("CLIENT_ID", "client")]).unwrap(),
    )
    .unwrap();
    let id = session::install(
        &configured,
        &HeaderMap::new(),
        Session::with_key(
            &configured,
            zeroize::Zeroizing::new("KEY_MARK_FAKE_SESSION".into()),
        ),
    )
    .unwrap();
    let cookie = format!("__Host-hwpx_sid={id}");
    let page = body(request(&configured, "/?key=1&tab=1", &cookie, "", None).await).await;
    assert!(page.contains("data-login-ready=\"true\""));
    assert!(!page.contains("KEY_MARK"));
    let done = body(request(&configured, "/?login=done", &cookie, "", None).await).await;
    assert!(done.contains("data-login-done") && done.contains("./ui/login.js"));
    for p in ["/ui/../login.html", "/studio/%2e%2e/app.html", "/app.html"] {
        assert_eq!(request(&app, p, "", "", None).await.status(), 404)
    }
    let r = request(&app, "/studio/index.html", "", "", None).await;
    assert_eq!(r.headers()["access-control-allow-origin"], "*");
    assert_eq!(r.status(), 200);
    let csp = r.headers()["content-security-policy"].to_str().unwrap();
    assert!(
        csp.starts_with("sandbox allow-scripts;")
            && csp.contains("https://example.org/studio/")
            && !csp.contains("'self'")
    );
    let html = body(r).await;
    assert!(html.find("web-init.js").unwrap() < html.find("studio-init.js").unwrap());
    assert!(html.find("studio-init.js").unwrap() < html.find("main.js").unwrap());
    assert_eq!(
        body(request(&app, "/studio/studio-init.js", "", "", None).await).await,
        app.cfg.origin
    );
}

#[derive(Default)]
struct Fake {
    token: Mutex<V>,
    calls: AtomicUsize,
    keys: AtomicUsize,
    forms: Mutex<Vec<(HeaderMap, HashMap<String, String>)>>,
    mode: AtomicUsize,
    closed: tokio::sync::Notify,
}
async fn fake(secret: bool) -> (App, Arc<Fake>, signature::RsaKeyPair) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut cfg = config(&[
        ("PUBLIC_URL", "http://127.0.0.1:4189/"),
        ("TEST_ISSUER", &url),
        ("TEST_API", &url),
        ("CLIENT_ID", "client"),
        ("PLAN_SCOPES", "plan"),
    ])
    .unwrap();
    if secret {
        cfg.secret = Some(zeroize::Zeroizing::new("secret".into()))
    }
    let app = Server::new(cfg).unwrap();
    let der = std::process::Command::new("openssl")
        .args([
            "genpkey",
            "-algorithm",
            "RSA",
            "-pkeyopt",
            "rsa_keygen_bits:2048",
            "-outform",
            "DER",
        ])
        .output()
        .unwrap()
        .stdout;
    let key = signature::RsaKeyPair::from_der(&der)
        .or_else(|_| signature::RsaKeyPair::from_pkcs8(&der))
        .unwrap();
    // PKCS#1 public key ends with the 256-byte modulus and INTEGER 65537.
    let public = key.public().as_ref();
    assert_eq!(&public[public.len() - 5..], &[2, 3, 1, 0, 1]);
    let n = URL64.encode(&public[public.len() - 261..public.len() - 5]);
    let fake = Arc::new(Fake::default());
    let doc = json!({
        "issuer":url, "authorization_endpoint":format!("{url}/authorize"),
        "token_endpoint":format!("{url}/token"), "jwks_uri":format!("{url}/keys"),
        "revocation_endpoint":format!("{url}/revoke")
    });
    let keys = move |State(f): State<Arc<Fake>>| async move {
        let kid = if f.keys.fetch_add(1, SeqCst) == 0 {
            "old"
        } else {
            "key"
        };
        Json(json!({"keys":[{"kid":kid,"kty":"RSA","n":n,"e":"AQAB"}]}))
    };
    let token = |State(f): State<Arc<Fake>>,
                 h: HeaderMap,
                 Form(form): Form<HashMap<String, String>>| async move {
        f.forms.lock().unwrap().push((h, form));
        let token = f.token.lock().unwrap().clone();
        let status = if token["error"].is_null() {
            StatusCode::OK
        } else {
            StatusCode::BAD_REQUEST
        };
        (status, Json(token))
    };
    let models = || async {
        Json(json!({"models":[
            {"slug":"other","visibility":"list"},
            {"slug":"gpt-terra","visibility":"list"}
        ]}))
    };
    let routes = Router::new()
        .route(
            "/.well-known/openid-configuration",
            get(move || async move { Json(doc) }),
        )
        .route("/keys", get(keys))
        .route("/token", post(token))
        .route("/revoke", post(|| async { StatusCode::OK }))
        .route("/models", get(models))
        .route("/responses", post(responses))
        .with_state(fake.clone());
    tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    (app, fake, key)
}
fn sign(key: &signature::RsaKeyPair, claims: &V, alg: &str) -> String {
    let head = URL64.encode(json!({"alg":alg,"kid":"key"}).to_string());
    let input = format!("{head}.{}", URL64.encode(claims.to_string()));
    let mut sig = [0; 256];
    key.sign(
        &signature::RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        input.as_bytes(),
        &mut sig,
    )
    .unwrap();
    format!("{input}.{}", URL64.encode(sig))
}
fn claims(app: &App, nonce: &str) -> V {
    json!({"iss":app.cfg.issuer,"aud":"client","sub":"person","nonce":nonce,"exp":auth::now()+3600,"iat":auth::now()})
}
#[tokio::test]
async fn jwt_and_rotation() {
    let (app, f, key) = fake(false).await;
    for _ in 0..20 {
        assert_eq!(
            request(&app, "/auth/login", "", "", None).await.status(),
            302
        );
    }
    assert_eq!(
        request(&app, "/auth/login", "", "", None).await.status(),
        429
    );
    let valid = claims(&app, "nonce");
    let verify = |token: String| {
        let a = app.clone();
        async move { auth::verify(&a, &token, "nonce").await }
    };
    let signed = sign(&key, &valid, "RS256");
    verify(signed.clone()).await.unwrap();
    assert_eq!(f.keys.load(SeqCst), 2);
    let mut wrong = signed;
    let i = wrong.rfind('.').unwrap() + 1;
    let replacement = if wrong.as_bytes()[i] == b'A' {
        "B"
    } else {
        "A"
    };
    wrong.replace_range(i..i + 1, replacement);
    assert!(verify(wrong).await.is_err());
    assert!(verify(sign(&key, &valid, "none")).await.is_err());
    for (field, value) in [
        ("iss", json!("elsewhere")),
        ("aud", json!(["client", "other"])),
        ("exp", json!(auth::now() - 20)),
        ("iat", json!(auth::now() + 60)),
        ("nonce", json!("wrong")),
        ("sub", json!("")),
    ] {
        let mut bad = valid.clone();
        bad[field] = value;
        assert!(verify(sign(&key, &bad, "RS256")).await.is_err(), "{field}")
    }
}
async fn login(app: &App, f: &Fake, key: &signature::RsaKeyPair, old: &str) -> (String, String) {
    let r = request(app, "/auth/login", old, "", None).await;
    assert_eq!(r.status(), 302);
    let cookie = r.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let u = Url::parse(r.headers()["location"].to_str().unwrap()).unwrap();
    let q: HashMap<_, _> = u.query_pairs().into_owned().collect();
    assert_eq!(q["code_challenge_method"], "S256");
    let jwt = sign(key, &claims(app, &q["nonce"]), "RS256");
    *f.token.lock().unwrap() = json!({"access_token":"ACCESS_MARK","refresh_token":"REFRESH_MARK","id_token":jwt,"scope":"openid plan","expires_in":3600});
    let path = format!("/auth/callback?code=CODE_MARK&state={}", q["state"]);
    let r = request(app, &path, &format!("{cookie}; {old}"), "", None).await;
    assert_eq!(r.status(), 303);
    assert_eq!(r.headers()["location"], "/");
    assert_eq!(
        request(app, &path, cookie, "", None).await.headers()["location"],
        "/?login=failed"
    );
    {
        let forms = f.forms.lock().unwrap();
        let (h, form) = forms.last().unwrap();
        assert_eq!(form["code"], "CODE_MARK");
        assert_eq!(form["redirect_uri"], q["redirect_uri"]);
        assert_eq!(
            URL64.encode(ring::digest::digest(
                &ring::digest::SHA256,
                form["code_verifier"].as_bytes()
            )),
            q["code_challenge"]
        );
        if app.cfg.secret.is_some() {
            assert_eq!(
                h["authorization"],
                format!("Basic {}", STANDARD.encode("client:secret"))
            );
            assert!(!form.contains_key("client_id"))
        } else {
            assert_eq!(form["client_id"], "client");
            assert!(!h.contains_key("authorization"))
        }
    }
    let sid = r.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let text = body(request(app, "/api/session", &sid, "", None).await).await;
    assert!(!text.contains("_MARK"));
    let v: V = serde_json::from_str(&text).unwrap();
    assert_eq!(v["ai"], "ready");
    (sid, v["csrf"].as_str().unwrap().into())
}

async fn responses(State(f): State<Arc<Fake>>, Json(v): Json<V>) -> Response {
    let count = f.calls.fetch_add(1, SeqCst);
    assert_eq!(v["model"], "gpt-terra");
    assert!(v["stream"] == true && v["store"] == false && v.get("max_output_tokens").is_none());
    assert!(v["input"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["role"] != "system"));
    let mode = f.mode.load(SeqCst);
    if mode == 1 && count == 0 {
        return (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "1")], "{}").into_response();
    }
    if mode == 2 {
        return "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"insufficient_scope\"}}}\n\n".into_response();
    }
    if mode == 3 {
        return "data: {\"type\":\"response.output_text.delta\",\"delta\":\"partial\"}\n\n"
            .into_response();
    }
    if mode == 4 && v.get("reasoning").is_some() {
        return (StatusCode::BAD_REQUEST, "{}").into_response();
    }
    let (tx, rx) =
        tokio::sync::mpsc::channel::<std::result::Result<Vec<u8>, std::convert::Infallible>>(1);
    tokio::spawn(async move {
        let delta = if mode == 5 {
            r#"{"type":"report","title":"초안","sections":[{"title":"일정","blocks":[{"circle":"회의"}]}]}"#
        } else {
            "어떤 문서인가요?"
        };
        let data = format!(
            "data: {}\n\n",
            json!({"type":"response.output_text.delta","delta":delta})
        );
        for chunk in data.as_bytes().chunks(7) {
            if tx.send(Ok(chunk.to_vec())).await.is_err() {
                return;
            }
        }
        if mode == 5 {
            tx.closed().await;
            f.closed.notify_one()
        } else {
            let _ = tx
                .send(Ok(b"data: {\"type\":\"response.completed\"}\n\n".to_vec()))
                .await;
        }
    });
    Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx)).into_response()
}
fn chat() -> V {
    json!({"id":"55ee611e-5a99-46cf-b727-d3c852bd4bab","format":"general","state":null,"text":"문서 작성"})
}
fn lookup(app: &App, cookie: &str) -> Arc<Session> {
    app.sessions.lock().unwrap()[cookie.split_once('=').unwrap().1].clone()
}
#[tokio::test]
async fn session_and_csrf() {
    let (app, f, key) = fake(true).await;
    let (old, old_csrf) = login(&app, &f, &key, "").await;
    let (sid, csrf) = login(&app, &f, &key, &old).await;
    assert_ne!(sid, old);
    assert_eq!(
        request(&app, "/api/session", &old, "", None).await.status(),
        401
    );
    for path in [
        "/api/session",
        "/api/ai/consent",
        "/api/doc/blank",
        "/api/doc/warm",
        "/api/doc/check",
        "/api/doc/polish-targets",
        "/api/doc/paragraph",
        "/api/ai/chat",
        "/api/ai/draft",
        "/api/ai/drafts/id/view",
        "/api/ai/polish",
        "/api/ai/cancel",
        "/auth/logout",
    ] {
        let data = (!matches!(
            path,
            "/api/session" | "/api/doc/blank" | "/api/doc/warm" | "/api/ai/drafts/id/view"
        ))
        .then(|| json!({}));
        assert_eq!(
            request(&app, path, "", "", data.clone()).await.status(),
            401
        );
        if path == "/api/session" {
            continue;
        }
        assert_eq!(
            request(&app, path, &sid, "", data.clone()).await.status(),
            403
        );
        assert_eq!(
            request(&app, path, &sid, &old_csrf, data.clone())
                .await
                .status(),
            409
        );
        if data.is_some() {
            let req = axum::http::Request::post(path)
                .header("cookie", &sid)
                .header("x-hwpx-csrf", &csrf)
                .header("origin", "https://other.example")
                .body(Body::empty())
                .unwrap();
            assert_eq!(handle(State(app.clone()), req).await.status(), 403);
        }
    }
    assert_eq!(
        request(&app, "/auth/logout", &sid, &csrf, Some(json!({})))
            .await
            .status(),
        200
    );
    assert_eq!(
        request(&app, "/api/session", &sid, "", None).await.status(),
        401
    );
    for idle in [true, false] {
        let (cookie, _) = login(&app, &f, &key, "").await;
        {
            let mut sessions = app.sessions.lock().unwrap();
            let s = sessions.get_mut(cookie.split_once('=').unwrap().1).unwrap();
            session::expire(Arc::get_mut(s).unwrap(), idle);
        }
        assert_eq!(
            request(&app, "/api/session", &cookie, "", None)
                .await
                .status(),
            401
        );
    }
}
#[tokio::test]
async fn refresh_serialized() {
    let (app, f, key) = fake(false).await;
    let (cookie, _) = login(&app, &f, &key, "").await;
    let s = lookup(&app, &cookie);
    s.tokens.lock().await.as_mut().unwrap().expires = auth::now() + 5;
    *f.token.lock().unwrap() =
        json!({"access_token":"new","refresh_token":"rotated","expires_in":3600});
    let (a, b) = tokio::join!(openai::access(&app, &s), openai::access(&app, &s));
    assert_eq!(&**a.unwrap(), "new");
    assert_eq!(&**b.unwrap(), "new");
    assert_eq!(f.forms.lock().unwrap().len(), 2);
    s.tokens.lock().await.as_mut().unwrap().expires = 0;
    let original = app.discovery.lock().await.clone();
    app.discovery.lock().await.as_mut().unwrap().1["token_endpoint"] =
        json!("http://127.0.0.1:0/token");
    assert_eq!(openai::access(&app, &s).await.err(), Some("connection"));
    assert!(s.tokens.lock().await.is_some());
    *app.discovery.lock().await = original;
    *f.token.lock().unwrap() = json!({"error":"invalid_grant"});
    assert_eq!(openai::access(&app, &s).await.err(), Some("gpt_login"));
    assert!(s.tokens.lock().await.is_none());
    assert_eq!(f.forms.lock().unwrap()[2].1["refresh_token"], "rotated");
}
#[tokio::test]
async fn stream_and_isolation() {
    let (app, f, key) = fake(false).await;
    let (a, x) = login(&app, &f, &key, "").await;
    let (b, y) = login(&app, &f, &key, "").await;
    let send = |v| request(&app, "/api/ai/chat", &a, &x, Some(v));
    assert_eq!(send(chat()).await.status(), 403);
    let mut private = chat();
    private["text"] = json!("010-1234-5678");
    assert!(body(send(private).await).await.contains("auc_privacy"));
    request(
        &app,
        "/api/ai/consent",
        &a,
        &x,
        Some(json!({"agreed":true})),
    )
    .await;
    let s = lookup(&app, &a);
    for (status, n) in [("not_configured", 503), ("not_granted", 503)] {
        *s.ai.lock().unwrap() = status;
        assert_eq!(send(chat()).await.status(), n);
    }
    *s.ai.lock().unwrap() = "ready";
    assert_eq!(f.calls.load(SeqCst), 0);
    assert_eq!(
        request(&app, "/api/ai/chat", &b, &y, Some(chat()))
            .await
            .status(),
        403
    );
    for (mode, expected) in [
        (1, "event: result"),
        (2, "gpt_plan"),
        (3, "stream_interrupted"),
        (4, "event: result"),
    ] {
        f.mode.store(mode, SeqCst);
        let r = send(chat()).await;
        assert_eq!(r.headers()["cache-control"], "no-store, no-transform");
        let data = body(r).await;
        assert!(data.contains(expected), "{data}");
        if mode == 1 {
            assert!(data.contains("event: retry") && data.contains("어떤 문서인가요?"))
        }
    }
    f.mode.store(5, SeqCst);
    let mut draft = chat();
    draft["state"] = json!({"v":2,"messages":[{"role":"user","text":"회의"},{"role":"assistant","text":"[[작성]]"}],"document":null});
    draft["text"] = V::Null;
    let path = format!(
        "/api/ai/drafts/{}/view?after=0",
        draft["id"].as_str().unwrap()
    );
    for cancel in [true, false] {
        let r = request(&app, "/api/ai/draft", &a, &x, Some(draft.clone())).await;
        assert_eq!(r.status(), 200);
        assert_eq!(send(chat()).await.status(), 409);
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if body(request(&app, &path, &a, &x, None).await)
                    .await
                    .contains("\"data\"")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await
            }
        })
        .await
        .unwrap();
        assert_eq!(body(request(&app, &path, &b, &y, None).await).await, "null");
        request(&app, "/api/ai/cancel", &b, &y, Some(V::Null)).await;
        assert!(s.active.lock().unwrap().is_some());
        if cancel {
            request(&app, "/api/ai/cancel", &a, &x, Some(V::Null)).await;
        }
        drop(r);
        tokio::time::timeout(Duration::from_secs(3), f.closed.notified())
            .await
            .unwrap();
        assert!(s.active.lock().unwrap().is_none());
    }
}

#[test]
fn log_redaction() {
    let mut logs = String::new();
    for uri in [
        "/auth/callback?code=CODE_MARK&state=TOKEN_MARK",
        "/ui/FILE_MARK.hwpx",
        "/api/ai/drafts/DOCUMENT_MARK/view",
        "/TOKEN_MARK",
    ] {
        let r = axum::http::Request::builder()
            .uri(uri)
            .header("cookie", "hwpx_sid=TOKEN_MARK")
            .body("DOCUMENT_MARK")
            .unwrap();
        logs.push_str(&log_line(
            r.uri().path(),
            StatusCode::BAD_REQUEST,
            Instant::now(),
            "invalid_input",
        ));
    }
    assert!(logs.contains("/auth/callback") && logs.contains("invalid_input"));
    assert!(!logs.contains("_MARK"))
}

mod key_sessions {
    use super::*;
    const A: &str = "KEY_MARK_openai_123456789";
    const B: &str = "KEY_MARK_second_123456789";
    #[derive(Default)]
    struct Providers {
        checks: AtomicUsize,
        requests: AtomicUsize,
        mode: Mutex<&'static str>,
        closed: tokio::sync::Notify,
    }
    async fn upstream(State(f): State<Arc<Providers>>, r: Request) -> Response {
        let path = r.uri().path();
        let key = r.headers()["authorization"]
            .to_str()
            .unwrap()
            .strip_prefix("Bearer ")
            .unwrap()
            .to_owned();
        assert!(key == A || key == B);
        let mode = *f.mode.lock().unwrap();
        assert!(r.uri().query().is_none());
        if r.method() == "GET" {
            assert_eq!(path, "/v1/models/gpt-6-luna");
            f.checks.fetch_add(1, SeqCst);
            let (status, v) = match mode {
                "slow" => {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    (200, json!({}))
                }
                "timeout" => {
                    tokio::time::sleep(Duration::from_secs(18)).await;
                    (200, V::Null)
                }
                "denied" => (403, json!({"error":key})),
                "missing" => (404, V::Null),
                "invalid" | "revoked" => (
                    401,
                    json!({"error":{"code":"invalid_api_key","message":key}}),
                ),
                "limit" => (429, json!({})),
                "quota" => (429, json!({"error":{"code":"insufficient_quota"}})),
                "down" => (500, V::Null),
                _ => (200, json!({})),
            };
            return (StatusCode::from_u16(status).unwrap(), Json(v)).into_response();
        }
        assert_eq!(path, "/v1/responses");
        let body = to_bytes(r.into_body(), 1024 * 1024).await.unwrap();
        let v: V = serde_json::from_slice(&body).unwrap();
        assert!(!v.to_string().contains("KEY_MARK"));
        assert_eq!(v["stream"], true);
        assert_eq!(v["model"], "gpt-6-luna");
        assert_eq!(v["store"], false);
        assert!(v["instructions"].is_string() && v["input"].is_array());
        let effort = &v["reasoning"]["effort"];
        if mode == "draft" {
            let expected = if v["input"][0]["content"] == "회의B" {
                B
            } else {
                A
            };
            assert_eq!(key, expected);
        }
        f.requests.fetch_add(1, SeqCst);
        if mode == "revoked" {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({"error":{"message":key}})),
            )
                .into_response();
        }
        if mode == "quota" {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"error":{"code":"insufficient_quota"}})),
            )
                .into_response();
        }
        if mode == "effort" && effort == "low" {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error":{"param":"reasoning_effort"}})),
            )
                .into_response();
        }
        let text = if mode == "draft" || mode == "hold" {
            r#"{"type":"report","title":"검토","sections":[{"title":"일정","blocks":[{"circle":"회의"}]}]}"#
        } else {
            "어떤 문서를 쓸까요?"
        };
        let delta = json!({"type":"response.output_text.delta","delta":text});
        let mut data = format!("data: {delta}\n\n");
        match mode {
            "hold" => (),
            "cut" => data.push_str("data: [DONE]\n\n"),
            "length" => data.push_str("data: {\"type\":\"response.incomplete\"}\n\n"),
            _ => data.push_str("data: {\"type\":\"response.completed\"}\n\n"),
        }
        let (tx, rx) =
            tokio::sync::mpsc::channel::<std::result::Result<Vec<u8>, std::convert::Infallible>>(1);
        tokio::spawn(async move {
            for chunk in data.as_bytes().chunks(2) {
                if tx.send(Ok(chunk.to_vec())).await.is_err() {
                    return;
                }
            }
            if mode == "hold" {
                tx.closed().await;
                f.closed.notify_one()
            }
        });
        Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx)).into_response()
    }
    async fn server() -> (App, Arc<Providers>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let cfg = config(&[
            ("PUBLIC_URL", "http://127.0.0.1:4189/"),
            ("TEST_ISSUER", &url),
            ("TEST_API", &format!("{url}/v1")),
        ])
        .unwrap();
        let f = Arc::new(Providers::default());
        let routes = Router::new().fallback(upstream).with_state(f.clone());
        tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
        (Server::new(cfg).unwrap(), f)
    }
    fn input(key: &str) -> V {
        json!({"key":format!(" {key} "),"provider":"openai"})
    }
    async fn submit(app: &App, old: &str, v: V) -> Response {
        let r = axum::http::Request::post("/auth/key")
            .header("cookie", old)
            .header("origin", &app.cfg.origin)
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap();
        handle(State(app.clone()), r).await
    }
    async fn read(r: Response) -> String {
        assert!(!format!("{:?}", r.headers()).contains("KEY_MARK"));
        let data = body(r).await;
        assert!(!data.contains("KEY_MARK"));
        data
    }
    async fn enter(app: &App, key: &str, old: &str) -> (String, String) {
        let r = submit(app, old, input(key)).await;
        assert_eq!(r.status(), 200);
        let cookie = r.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        assert_eq!(read(r).await, r#"{"ok":true}"#);
        let session: V = serde_json::from_str(
            &read(request(app, "/api/session", &cookie, "", None).await).await,
        )
        .unwrap();
        assert_eq!(session["provider"], input(key)["provider"]);
        assert!(session.get("notice").is_none());
        assert_eq!(session["destination"], "api.openai.com · gpt-6-luna");
        assert_eq!(session["ai"], "ready");
        assert_eq!(session["consented"], false);
        (cookie, session["csrf"].as_str().unwrap().into())
    }
    async fn agree(app: &App, sid: &str, csrf: &str) {
        let s = lookup(app, sid);
        let v: V = serde_json::from_str(
            &read(
                request(
                    app,
                    "/api/ai/consent",
                    sid,
                    csrf,
                    Some(json!({"agreed":true})),
                )
                .await,
            )
            .await,
        )
        .unwrap();
        assert_eq!(v["provider"], s.provider.name());
        assert!(v.get("notice").is_none());
        assert_eq!(v["destination"], s.provider.destination(&app.cfg));
    }
    #[tokio::test]
    async fn verification_failures() {
        let (app, f) = server().await;
        let (sid, _) = enter(&app, A, "").await;
        app.key_checks.forget();
        for key in [A, B] {
            for (mode, status, err) in [
                ("invalid", 400, "invalid_key"),
                ("denied", 403, "key_no_access"),
                ("missing", 403, "key_no_access"),
                ("down", 503, "ai_unavailable"),
                ("quota", 429, "openai_quota"),
                ("limit", 429, "openai_limit"),
            ] {
                *f.mode.lock().unwrap() = mode;
                let r = submit(&app, &sid, input(key)).await;
                assert_eq!(r.status(), status);
                assert!(!r.headers().contains_key("set-cookie"));
                assert_eq!(read(r).await, json!({"error":err}).to_string());
                assert!(lookup(&app, &sid).valid());
            }
        }
        assert_eq!(f.checks.load(SeqCst), 13);
        assert_eq!(app.sessions.lock().unwrap().len(), 1);
    }
    #[tokio::test]
    async fn unavailable_and_timeout() {
        let (mut app, f) = server().await;
        let original = app.cfg.api.clone();
        Arc::get_mut(&mut app).unwrap().cfg.api = "http://127.0.0.1:0".into();
        assert_eq!(
            read(submit(&app, "", input(A)).await).await,
            r#"{"error":"connection"}"#
        );
        Arc::get_mut(&mut app).unwrap().cfg.api = original;
        *f.mode.lock().unwrap() = "timeout";
        let r = submit(&app, "", input(B)).await;
        assert_eq!(r.status(), 503);
        assert_eq!(read(r).await, r#"{"error":"ai_timeout"}"#);
        assert!(app.sessions.lock().unwrap().is_empty())
    }
    #[tokio::test]
    async fn guards_and_rate_limit() {
        let (app, f) = server().await;
        for (name, value) in [
            ("origin", "https://wrong.example"),
            ("content-type", "text/plain"),
            ("sec-fetch-site", "cross-site"),
        ] {
            let mut r = axum::http::Request::post("/auth/key")
                .header("origin", &app.cfg.origin)
                .header("content-type", "application/json")
                .body(Body::from(input(A).to_string()))
                .unwrap();
            r.headers_mut().insert(name, value.parse().unwrap());
            assert_eq!(handle(State(app.clone()), r).await.status(), 403)
        }
        for key in [
            "short",
            "1234567890 1234567890",
            "12345678901234567890가",
            &"k".repeat(513),
        ] {
            assert_eq!(submit(&app, "", input(key)).await.status(), 400)
        }
        assert_eq!(
            submit(&app, "", input(&"k".repeat(4096))).await.status(),
            413
        );
        assert_eq!(f.checks.load(SeqCst), 0);
        for _ in 0..25 {
            assert_eq!(submit(&app, "", input(A)).await.status(), 200);
            app.key_checks.forget()
        }
        *f.mode.lock().unwrap() = "invalid";
        for _ in 0..20 {
            assert_eq!(submit(&app, "", input(A)).await.status(), 400)
        }
        assert_eq!(submit(&app, "", input(A)).await.status(), 429);
        assert_eq!(f.checks.load(SeqCst), 45)
    }
    fn draft() -> V {
        let mut v = chat();
        v["text"] = V::Null;
        v["state"] = json!({"v":2,"messages":[{"role":"user","text":"회의"},{"role":"assistant","text":"[[작성]]"}],"document":null});
        v
    }
    #[tokio::test]
    async fn distinct_keys_and_sessions() {
        let (app, f) = server().await;
        let (a, x) = enter(&app, A, "").await;
        let (b, y) = enter(&app, B, "").await;
        let (other, z) = enter(&app, A, "").await;
        assert_eq!(lookup(&app, &a).account, lookup(&app, &other).account);
        assert_ne!(lookup(&app, &a).account, lookup(&app, &b).account);
        agree(&app, &a, &x).await;
        agree(&app, &b, &y).await;
        assert_eq!(
            request(&app, "/api/ai/chat", &other, &z, Some(chat()))
                .await
                .status(),
            403
        );
        let mut leak = chat();
        leak["text"] = json!(format!("x{A}x"));
        assert_eq!(
            request(&app, "/api/ai/chat", &a, &x, Some(leak))
                .await
                .status(),
            400
        );
        assert_eq!(f.requests.load(SeqCst), 0);
        *f.mode.lock().unwrap() = "draft";
        let mut other_draft = draft();
        other_draft["state"]["messages"][0]["text"] = json!("회의B");
        let (r1, r2) = tokio::join!(
            request(&app, "/api/ai/draft", &a, &x, Some(draft())),
            request(&app, "/api/ai/draft", &b, &y, Some(other_draft))
        );
        for r in [r1, r2] {
            let data = read(r).await;
            assert!(data.contains("event: result") && data.contains("검토"))
        }
        assert_eq!(f.requests.load(SeqCst), 2);
        *f.mode.lock().unwrap() = "hold";
        let live = request(&app, "/api/ai/draft", &a, &x, Some(draft())).await;
        let path = format!(
            "/api/ai/drafts/{}/view?after=0",
            draft()["id"].as_str().unwrap()
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if read(request(&app, &path, &a, &x, None).await)
                    .await
                    .contains("\"data\"")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await
            }
        })
        .await
        .unwrap();
        assert_eq!(
            read(request(&app, &path, &other, &z, None).await).await,
            "null"
        );
        let previous = lookup(&app, &a);
        let (next, csrf) = enter(&app, B, &a).await;
        tokio::time::timeout(Duration::from_secs(3), f.closed.notified())
            .await
            .unwrap();
        assert!(read(live).await.contains("cancelled"));
        assert!(previous.key.lock().unwrap().is_none());
        assert_eq!(
            request(&app, "/api/ai/chat", &a, &x, Some(chat()))
                .await
                .status(),
            401
        );
        let current = lookup(&app, &next);
        assert_eq!(
            request(&app, "/auth/logout", &next, &csrf, Some(json!({})))
                .await
                .status(),
            200
        );
        assert!(current.key.lock().unwrap().is_none());
        assert_eq!(
            request(&app, "/api/ai/chat", &next, &csrf, Some(chat()))
                .await
                .status(),
            401
        );
        {
            let mut sessions = app.sessions.lock().unwrap();
            let s = sessions.get_mut(b.split_once('=').unwrap().1).unwrap();
            session::expire(Arc::get_mut(s).unwrap(), true);
        }
        assert_eq!(
            request(&app, "/api/ai/chat", &b, &y, Some(chat()))
                .await
                .status(),
            401
        );
        assert_eq!(f.requests.load(SeqCst), 3);
    }
    #[tokio::test]
    async fn streams_and_rejection() {
        let (app, f) = server().await;
        for key in [A, B] {
            *f.mode.lock().unwrap() = "";
            let (sid, csrf) = enter(&app, key, "").await;
            agree(&app, &sid, &csrf).await;
            let send = || request(&app, "/api/ai/chat", &sid, &csrf, Some(chat()));
            for (mode, expected) in [
                ("effort", "event: result"),
                ("eof", "어떤 문서"),
                ("length", "token_limit"),
                ("cut", "stream_interrupted"),
                ("quota", "openai_quota"),
                ("revoked", "invalid_key"),
            ] {
                *f.mode.lock().unwrap() = mode;
                let data = read(send().await).await;
                assert!(data.contains(expected), "{mode} {data}");
            }
            let count = f.requests.load(SeqCst);
            assert_eq!(send().await.status(), 400);
            assert_eq!(f.requests.load(SeqCst), count);
            assert!(read(request(&app, "/api/session", &sid, "", None).await)
                .await
                .contains("key_rejected"));
        }
    }
    #[tokio::test]
    async fn one_account_cannot_fill_the_server() {
        let (app, f) = server().await;
        let mut all = vec![];
        for _ in 0..21 {
            all.push(enter(&app, A, "").await);
        }
        assert_eq!(app.sessions.lock().unwrap().len(), 20);
        let status = |sid: String| {
            let app = app.clone();
            async move { request(&app, "/api/session", &sid, "", None).await.status() }
        };
        assert_eq!(status(all[0].0.clone()).await, 401);
        assert_eq!(status(all[1].0.clone()).await, 200);
        *f.mode.lock().unwrap() = "hold";
        // The oldest session is drafting, so the next login ends an idle one.
        let mut live = vec![];
        for (sid, csrf) in &all[2..7] {
            agree(&app, sid, csrf).await;
            let r = request(&app, "/api/ai/draft", sid, csrf, Some(draft())).await;
            assert_eq!(r.status(), 200);
            live.push(r);
        }
        for (sid, _) in all.iter().skip(1).filter(|v| v.0 != all[2].0) {
            assert_eq!(status(sid.clone()).await, 200);
        }
        enter(&app, A, "").await;
        assert_eq!(status(all[2].0.clone()).await, 200);
        let ended = app.sessions.lock().unwrap().len();
        assert_eq!(ended, 20);
        // Five drafts per account; another account still gets a slot.
        let (sid, csrf) = &all[20];
        agree(&app, sid, csrf).await;
        assert_eq!(
            request(&app, "/api/ai/draft", sid, csrf, Some(draft()))
                .await
                .status(),
            409
        );
        let (other, y) = enter(&app, B, "").await;
        agree(&app, &other, &y).await;
        let r = request(&app, "/api/ai/draft", &other, &y, Some(draft())).await;
        assert_eq!(r.status(), 200);
        drop(r);
        // A finished draft gives its account slot back.
        lookup(&app, &all[2].0).cancel();
        assert!(read(live.remove(0)).await.contains("cancelled"));
        let r = request(&app, "/api/ai/draft", sid, csrf, Some(draft())).await;
        assert_eq!(r.status(), 200);
    }
    #[tokio::test]
    async fn outages_do_not_use_up_attempts() {
        let (app, f) = server().await;
        for mode in ["down", "limit", "quota"] {
            *f.mode.lock().unwrap() = mode;
            for _ in 0..21 {
                assert_ne!(
                    read(submit(&app, "", input(A)).await).await,
                    r#"{"error":"rate_limit"}"#
                );
            }
        }
        *f.mode.lock().unwrap() = "";
        assert_eq!(submit(&app, "", input(A)).await.status(), 200);
        app.key_checks.forget();
        for mode in ["invalid", "denied"] {
            *f.mode.lock().unwrap() = mode;
            for _ in 0..10 {
                submit(&app, "", input(A)).await;
            }
        }
        assert_eq!(submit(&app, "", input(A)).await.status(), 429);
    }
    #[tokio::test]
    async fn slow_uploads_end() {
        let (app, _) = server().await;
        let (sid, csrf) = enter(&app, A, "").await;
        let s = lookup(&app, &sid);
        let trickle = || {
            let ticks = tokio_stream::wrappers::IntervalStream::new(tokio::time::interval(
                Duration::from_millis(10),
            ));
            Body::from_stream(tokio_stream::StreamExt::map(ticks, |_| {
                Ok::<_, std::convert::Infallible>("x")
            }))
        };
        let short = Duration::from_millis(200);
        assert_eq!(
            docwork::upload(&s, trickle(), short).await,
            Err("doc_timeout")
        );
        assert_eq!(
            docwork::upload(&s, Body::from("ok"), short).await,
            Ok(b"ok".to_vec())
        );
        // Signing out frees the slot without waiting for the upload to end.
        let (out, end) = tokio::join!(docwork::upload(&s, trickle(), docwork::TOTAL), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            request(&app, "/auth/logout", &sid, &csrf, Some(json!({}))).await
        });
        assert_eq!(end.status(), 200);
        assert_eq!(out, Err("signed_out"));
    }
    #[tokio::test]
    async fn one_key_cannot_hold_the_check_slots() {
        let (app, f) = server().await;
        *f.mode.lock().unwrap() = "slow";
        let flood: Vec<_> = (0..100)
            .map(|_| {
                let app = app.clone();
                tokio::spawn(async move { submit(&app, "", input(A)).await.status() })
            })
            .collect();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let start = Instant::now();
        assert_eq!(submit(&app, "", input(B)).await.status(), 200);
        assert!(start.elapsed() < Duration::from_secs(2));
        for r in flood {
            assert_eq!(r.await.unwrap(), 200);
        }
        // One request to OpenAI per key, however many people enter with it.
        assert_eq!(f.checks.load(SeqCst), 2);
        // A rejected key is asked again every time.
        *f.mode.lock().unwrap() = "invalid";
        app.key_checks.forget();
        for _ in 0..2 {
            assert_eq!(submit(&app, "", input(A)).await.status(), 400);
        }
        assert_eq!(f.checks.load(SeqCst), 4);
    }
    #[tokio::test]
    async fn abandoned_work_keeps_its_slot() {
        let (app, _) = server().await;
        let a = lookup(&app, &enter(&app, A, "").await.0);
        let (other, _) = enter(&app, B, "").await;
        let b = lookup(&app, &other);
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let permit = app.renders.acquire(&a).await;
        let work = tokio::spawn(api::blocking(permit, move || {
            let _ = wait.recv();
            Ok(())
        }));
        tokio::time::sleep(Duration::from_millis(50)).await;
        work.abort();
        let second = app.renders.try_acquire(&a).unwrap();
        assert!(app.renders.try_acquire(&a).is_err());
        assert!(app.renders.try_acquire(&b).is_ok());
        drop(second);
        done.send(()).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let both = (app.renders.try_acquire(&a), app.renders.try_acquire(&a));
        assert!(both.0.is_ok() && both.1.is_ok());
        drop(both);
        app.renders.clean();
        assert!(app.renders.try_acquire(&a).is_ok());
    }
    #[tokio::test]
    async fn rejects_provider_override() {
        let (app, f) = server().await;
        for provider in ["gemini", "exaone", "claude", "", "chatgpt"] {
            let r = submit(&app, "", json!({"provider":provider,"key":A})).await;
            assert_eq!(r.status(), 400);
            assert!(!r.headers().contains_key("set-cookie"));
            assert_eq!(read(r).await, r#"{"error":"invalid_input"}"#);
        }
        assert_eq!(submit(&app, "", json!({"key":A})).await.status(), 400);
        assert_eq!(f.checks.load(SeqCst), 0);
        assert!(app.sessions.lock().unwrap().is_empty());
        let (sid, csrf) = enter(&app, A, "").await;
        agree(&app, &sid, &csrf).await;
        for path in ["consent", "chat", "draft", "polish", "cancel"] {
            let mut v = chat();
            v["provider"] = json!("openai");
            let r = request(&app, &format!("/api/ai/{path}"), &sid, &csrf, Some(v)).await;
            assert_eq!(r.status(), 400);
            assert_eq!(read(r).await, r#"{"error":"invalid_input"}"#)
        }
        assert_eq!(f.requests.load(SeqCst), 0);
    }
}
