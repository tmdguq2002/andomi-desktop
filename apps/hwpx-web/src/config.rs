use super::*;
use reqwest::Url;
use std::{net::SocketAddr, path::PathBuf};
use zeroize::Zeroizing;
pub struct Config {
    pub public: String,
    pub origin: String,
    pub secure: bool,
    pub listen: SocketAddr,
    pub assets: PathBuf,
    pub client: String,
    pub secret: Option<Zeroizing<String>>,
    pub scopes: String,
    pub plan: String,
    pub resource: String,
    pub model: String,
    pub issuer: String,
    pub api: String,
    pub openai_model: String,
}
fn local(u: &Url) -> bool {
    u.scheme() == "http" && u.host_str() == Some("127.0.0.1")
}
fn url(raw: &str) -> Result<Url> {
    let u = Url::parse(raw).map_err(|_| "invalid URL")?;
    if !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
        || u.query().is_some()
        || u.as_str() != raw
    {
        return Err("invalid URL");
    }
    Ok(u)
}
impl Config {
    pub fn load(get: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let val = |key: &str, default: &str| {
            get(&format!("HWPX_{key}"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| default.into())
        };
        let public = val("PUBLIC_URL", "");
        let u = url(&public)?;
        let secure = u.scheme() == "https";
        if u.path() != "/" || !(secure || local(&u)) {
            return Err("PUBLIC_URL");
        }
        let test = |key, default: &str| {
            let raw = val(key, "");
            if raw.is_empty() {
                return Ok(default.to_string());
            }
            if !local(&u) || !local(&url(&format!("{}/", raw.trim_end_matches('/')))?) {
                return Err("test URL");
            }
            Ok(raw.trim_end_matches('/').to_string())
        };
        let issuer = test("TEST_ISSUER", "https://auth.openai.com")?;
        let api = test("TEST_API", "https://api.openai.com/v1")?;
        if !secure && [&issuer, &api].iter().any(|u| !u.starts_with("http://")) {
            return Err("test endpoints required");
        }
        let listen: SocketAddr = val("LISTEN", "127.0.0.1:4190")
            .parse()
            .map_err(|_| "LISTEN")?;
        if listen.ip() != std::net::Ipv4Addr::LOCALHOST {
            return Err("LISTEN");
        }
        let assets = PathBuf::from(val("ASSETS", ""));
        if !assets.is_dir() {
            return Err("ASSETS");
        }
        let file = val("CLIENT_SECRET_FILE", "");
        let secret = if file.is_empty() {
            None
        } else {
            #[cfg(not(unix))]
            return Err("secret permissions");
            #[cfg(unix)]
            {
                use std::{io::Read, os::unix::fs::PermissionsExt};
                let mut f = std::fs::File::open(file).map_err(|_| "secret")?;
                let meta = f.metadata().map_err(|_| "secret")?;
                if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
                    return Err("secret permissions");
                }
                let mut s = Zeroizing::new(String::new());
                f.read_to_string(&mut s).map_err(|_| "secret")?;
                let len = s.trim_end().len();
                s.truncate(len);
                if s.is_empty() {
                    return Err("secret");
                }
                Some(s)
            }
        };
        let scopes = val("LOGIN_SCOPES", "openid profile email");
        if !scopes.split_whitespace().any(|s| s == "openid") {
            return Err("LOGIN_SCOPES");
        }
        let openai_model = val("OPENAI_MODEL", "gpt-6-luna");
        if matches!(openai_model.as_str(), "." | "..")
            || !openai_model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._:".contains(&b))
        {
            return Err("model");
        }
        Ok(Self {
            openai_model,
            public,
            origin: u.origin().ascii_serialization(),
            secure,
            listen,
            assets,
            client: val("CLIENT_ID", ""),
            secret,
            scopes,
            plan: val("PLAN_SCOPES", "").trim().into(),
            resource: val("RESOURCE", ""),
            model: val("MODEL", ""),
            issuer,
            api,
        })
    }
}
