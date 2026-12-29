use super::*;
use axum::{body::Bytes, http::request::Parts, response::Html};
use std::path::{Path, PathBuf};
pub fn headers(c: &Config, path: &str, res: &mut Response) {
    let h = res.headers_mut();
    let studio = path.starts_with("/studio/");
    let p = &c.public;
    let policy = if studio {
        h.insert("access-control-allow-origin", "*".parse().unwrap());
        format!("sandbox allow-scripts; default-src 'none'; script-src {p}studio/ 'wasm-unsafe-eval'; style-src {p}studio/ 'unsafe-inline'; img-src {p}studio/ data: blob:; font-src {p}studio/ data: blob:; connect-src {p}studio/; frame-ancestors {}; form-action 'none'; base-uri 'none'",c.origin)
    } else {
        h.insert("cross-origin-opener-policy", "same-origin".parse().unwrap());
        format!("default-src 'none'; script-src {p}ui/; style-src {p}ui/; img-src {p}ui/ data:; connect-src {p}api/ {p}auth/key {p}auth/logout {p}studio/assets/; frame-src {p}studio/; frame-ancestors 'none'; form-action 'none'; base-uri 'none'")
    };
    h.insert("content-security-policy", policy.parse().unwrap());
    h.insert("x-content-type-options", "nosniff".parse().unwrap());
    h.insert("referrer-policy", "no-referrer".parse().unwrap());
    if (studio || path.starts_with("/ui/")) && h.contains_key("cache-control") {
        return;
    }
    let sse = h
        .get("content-type")
        .is_some_and(|v| v == "text/event-stream");
    h.insert(
        "cache-control",
        if sse {
            "no-store, no-transform"
        } else {
            "no-store"
        }
        .parse()
        .unwrap(),
    );
}
pub type Files = HashMap<String, File>;
/// Every response shares these bytes, so slow readers cost no memory.
pub struct File {
    bytes: Bytes,
    mime: &'static str,
    cache: Option<(&'static str, String)>,
}
pub fn load(c: &Config) -> Result<Files> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(&entry.path(), found)?
            } else if kind.is_file() {
                found.push(entry.path())
            }
        }
        Ok(())
    }
    let mut found = vec![];
    for name in ["app.html", "login.html"] {
        let path = c.assets.join(name);
        if path.is_file() {
            found.push(path)
        }
    }
    for name in ["studio", "ui"] {
        let path = c.assets.join(name);
        if path.is_dir() {
            walk(&path, &mut found).map_err(|_| "ASSETS")?
        }
    }
    let mut files = Files::new();
    for path in found {
        let parts: Option<Vec<_>> = path
            .strip_prefix(&c.assets)
            .map_err(|_| "ASSETS")?
            .iter()
            .map(|part| part.to_str())
            .collect();
        let name = parts.ok_or("ASSETS")?.join("/");
        let bytes = std::fs::read(&path).map_err(|_| "ASSETS")?;
        let file = prepare(c, &name, bytes)?;
        files.insert(name, file);
    }
    Ok(files)
}
fn prepare(c: &Config, file: &str, mut bytes: Vec<u8>) -> Result<File> {
    if matches!(
        file,
        "login.html" | "studio/index.html" | "studio/studio-init.js"
    ) {
        let src = String::from_utf8(bytes).map_err(|_| "ASSETS")?;
        let scripts = concat!(
            r#"<head><script src="./web-init.js"></script>"#,
            r#"<script src="./studio-init.js"></script>"#
        );
        let ready = (!c.client.is_empty()).to_string();
        bytes = match file {
            "login.html" => src.replace("__HWPX_LOGIN_READY__", &ready),
            "studio/index.html" => src.replacen("<head>", scripts, 1),
            _ => src.replace("__HWPX_ORIGIN__", &c.origin),
        }
        .into_bytes();
    }
    let mime = match file.rsplit('.').next().unwrap() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "wasm" => "application/wasm",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "md" | "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    let cache = if file.ends_with(".html") {
        None
    } else if immutable(file) {
        Some(("public, max-age=31536000, immutable", String::new()))
    } else {
        let hash = ring::digest::digest(&ring::digest::SHA256, &bytes);
        Some(("no-cache", format!(r#""{}""#, URL64.encode(hash))))
    };
    Ok(File {
        bytes: bytes.into(),
        mime,
        cache,
    })
}
fn immutable(file: &str) -> bool {
    file.strip_prefix("studio/assets/")
        .and_then(|name| name.rsplit_once('.'))
        .is_some_and(|(stem, _)| {
            let Some(prefix) = stem.get(..stem.len().saturating_sub(8)) else {
                return false;
            };
            prefix.ends_with('-')
                && stem[prefix.len()..]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
}
pub fn serve(app: &App, r: &Parts) -> Result<Response> {
    let file = match r.uri.path() {
        "/" if form_urlencoded::parse(r.uri.query().unwrap_or_default().as_bytes())
            .any(|(k, v)| k == "key" && v == "1") =>
        {
            "login.html"
        }
        "/" if session::lookup(app, &r.headers).is_ok() => {
            if r.uri.query() == Some("login=done") {
                return Ok(Html(concat!(
                    r#"<!doctype html><html lang="ko" data-login-done><meta charset="utf-8">"#,
                    r#"<title>로그인 완료</title><p>이 탭을 닫고 돌아가세요.</p>"#,
                    r#"<script type="module" src="./ui/login.js"></script></html>"#
                ))
                .into_response());
            }
            "app.html"
        }
        "/" => "login.html",
        "/studio/" => "studio/index.html",
        p if p.starts_with("/studio/") || p.starts_with("/ui/") => &p[1..],
        _ => return Err("not_found"),
    };
    let file = app.assets.get(file).ok_or("not_found")?;
    let mut res = ([("content-type", file.mime)], file.bytes.clone()).into_response();
    let Some((policy, tag)) = &file.cache else {
        return Ok(res);
    };
    if !tag.is_empty() {
        let unchanged = r
            .headers
            .get_all("if-none-match")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .any(|v| v == "*" || v.strip_prefix("W/").unwrap_or(v) == tag);
        if unchanged {
            res = StatusCode::NOT_MODIFIED.into_response();
        }
        res.headers_mut().insert("etag", tag.parse().unwrap());
    }
    res.headers_mut()
        .insert("cache-control", policy.parse().unwrap());
    Ok(res)
}
