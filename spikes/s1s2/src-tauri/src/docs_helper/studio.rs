use tauri::Manager;
// Tauri treats registered custom protocols as local. WebviewWindow::url()
// describes the top-level page, so it cannot authenticate the calling frame.
use super::{lock, panel, LABEL};
use tauri::{
    http::{Request, Response},
    ipc::Invoke,
    UriSchemeContext, Wry,
};

fn permitted(call: &Invoke<Wry>) -> bool {
    let msg = &call.message;
    let view = msg.webview();
    if view.label() != LABEL {
        return true;
    }
    let key = lock(&panel(view.app_handle()).host_key);
    host_command(
        msg.command(),
        key.as_deref(),
        msg.headers().get("x-andomi-host").map(|h| h.as_bytes()),
    )
}

fn host_command(command: &str, expected: Option<&str>, header: Option<&[u8]>) -> bool {
    command.starts_with("docs_") && expected.is_some_and(|key| header == Some(key.as_bytes()))
}

#[test]
fn only_the_current_host_can_dispatch_editor_commands() {
    assert!(!host_command("docs_file_save", None, None));
    assert!(!host_command("docs_file_save", Some("new"), None));
    assert!(!host_command("docs_ai_send", Some("new"), Some(b"old")));
    assert!(!host_command("exaone_chat", Some("new"), Some(b"new")));
    assert!(host_command("docs_status", Some("new"), Some(b"new")));
}

pub fn serve(ctx: UriSchemeContext<'_, Wry>, req: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = req.uri().path();
    let missing = || Response::builder().status(404).body(vec![]).unwrap();
    if ctx.webview_label() != LABEL
        || req.method() != "GET"
        || !path.starts_with('/')
        || path.contains("..")
        || path.contains('\\')
        || path.to_ascii_lowercase().contains("%2e")
        || path.to_ascii_lowercase().contains("%5c")
        || !(path == "/index.html"
            || path == "/theme-init.js"
            || path == "/locale-init.js"
            || path == "/favicon.ico"
            || ["/assets/", "/fonts/", "/icons/", "/images/"]
                .iter()
                .any(|s| path.starts_with(s)))
    {
        return missing();
    }
    let Some(asset) = ctx
        .app_handle()
        .asset_resolver()
        .get(format!("studio{path}"))
    else {
        return missing();
    };
    if asset.mime_type.starts_with("text/html") && path != "/index.html" {
        return missing();
    }
    let mime = if path.ends_with(".wasm") {
        "application/wasm"
    } else if path.ends_with(".js") {
        "text/javascript"
    } else {
        &asset.mime_type
    };
    Response::builder()
        .header("Content-Type", mime)
        .header("Content-Security-Policy", include_str!("studio.csp").trim())
        .header("X-Content-Type-Options", "nosniff")
        .body(asset.bytes)
        .unwrap()
}
pub fn guard(dispatch: impl Fn(Invoke<Wry>) -> bool) -> impl Fn(Invoke<Wry>) -> bool {
    move |call| {
        if !permitted(&call) {
            call.resolver.reject("locked");
            return true;
        }
        dispatch(call)
    }
}
