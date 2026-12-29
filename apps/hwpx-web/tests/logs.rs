// Check the actual server's stdout and stderr, including failures in which
// the upstream service reflects the submitted credential.
use axum::{
    http::{HeaderMap, StatusCode},
    routing::get,
    Router,
};
use serde_json::{json, Value};
use std::{process::Stdio, time::Duration};
use tokio::{net::TcpListener, process::Command};

#[tokio::test]
async fn keys_never_reach_logs_or_responses() {
    const GOOD: &str = "USER_MARK_123456789012345";
    const BAD: &str = "INVALID_MARK_123456789012";
    let fake = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", fake.local_addr().unwrap());
    let routes = Router::new().route(
        "/models/gpt-6-luna",
        get(|h: HeaderMap| async move {
            let auth = h["authorization"].to_str().unwrap();
            let status = if auth == format!("Bearer {GOOD}") {
                StatusCode::OK
            } else {
                StatusCode::UNAUTHORIZED
            };
            (status, auth.to_owned())
        }),
    );
    tokio::spawn(async move { axum::serve(fake, routes).await.unwrap() });
    let port = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap();
    let origin = format!("http://{port}");
    let mut server = Command::new(env!("CARGO_BIN_EXE_hwpx-web"))
        .kill_on_drop(true)
        .env_clear()
        .env("HWPX_LISTEN", port.to_string())
        .env("HWPX_PUBLIC_URL", format!("{origin}/"))
        .env("HWPX_ASSETS", ".")
        .env("HWPX_TEST_API", &endpoint)
        .env("HWPX_TEST_ISSUER", &endpoint)
        .env("OPENAI_API_KEY", "OWNER_MARK_12345678901234")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if client.get(format!("{origin}/healthz")).send().await.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let mut sid = String::new();
    for (key, status) in [(GOOD, 200), (BAD, 400)] {
        let r = client
            .post(format!("{origin}/auth/key"))
            .header("origin", &origin)
            .header("cookie", &sid)
            .json(&json!({"provider":"openai","key":key}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), status);
        for h in r.headers().values() {
            assert!(!h.to_str().unwrap().contains("_MARK"))
        }
        if status == 200 {
            sid = r.headers()["set-cookie"]
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .into();
        } else {
            assert!(!r.headers().contains_key("set-cookie"))
        }
        assert!(!r.text().await.unwrap().contains("_MARK"));
    }
    let info: Value = client
        .get(format!("{origin}/api/session"))
        .header("cookie", &sid)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["provider"], "openai");
    assert!(!info.to_string().contains("_MARK"));
    let r=client.post(format!("{origin}/api/ai/chat?code=CODE_MARK")).header("cookie",&sid).header("origin",&origin)
        .header("x-hwpx-csrf",info["csrf"].as_str().unwrap())
        .json(&json!({"id":"55ee611e-5a99-46cf-b727-d3c852bd4bab","format":"general","text":"DOCUMENT_MARK","state":null})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    assert!(!r.text().await.unwrap().contains("_MARK"));
    server.start_kill().unwrap();
    let output = server.wait_with_output().await.unwrap();
    let logs = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
    assert!(logs.contains("/auth/key") && logs.contains("invalid_key"));
    assert!(!logs.contains("_MARK"));
}
