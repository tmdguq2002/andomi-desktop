//! Windows Credential Manager holds the API key or an account selection. Each confirmed request
//! carries the approved conversation.
use crate::assist::{self, Draft};
use crate::prefs::Settings;
use crate::trial::authorize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{io::Read, sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Exaone,
    Openai,
    Gemini,
    Claude,
    Chatgpt,
}
impl Provider {
    fn account(self) -> bool {
        matches!(self, Self::Chatgpt)
    }

    // A saved API key is only eligible when there is no ChatGPT session.
    // A missing or expired token for an explicit ChatGPT selection never
    // authorizes falling back to an API key.
    fn effective(
        self,
        verify: impl FnOnce() -> Result<(), &'static str>,
    ) -> Result<Self, &'static str> {
        if self.account() {
            return Ok(self);
        }
        match verify() {
            Ok(()) => Ok(Self::Chatgpt),
            Err("gpt_login") => Ok(self),
            Err(e) => Err(e),
        }
    }

    pub fn check_login(self) -> Result<(), &'static str> {
        if self.effective(crate::account::verify)? == self {
            Ok(())
        } else {
            Err("provider_mismatch")
        }
    }

    pub fn destination(self) -> &'static str {
        match self {
            Self::Chatgpt => "api.openai.com · ChatGPT 요금제",
            Self::Exaone => "api.exaone.ai · k-exaone",
            Self::Openai => "api.openai.com · gpt-4.1-mini",
            Self::Gemini => "generativelanguage.googleapis.com · gemini-2.5-flash",
            Self::Claude => "api.anthropic.com · claude-haiku-4-5",
        }
    }
    fn request(
        self,
        c: &reqwest::blocking::Client,
        key: &str,
        message: &[Value],
        instructions: &str,
        limits: Limits,
    ) -> reqwest::blocking::RequestBuilder {
        if self == Self::Exaone {
            return c.post(ENDPOINT).bearer_auth(key).json(&request_payload(
                message,
                instructions,
                limits,
            ));
        }
        let (url, model) = match self {
            Self::Openai => ("https://api.openai.com/v1/chat/completions", "gpt-4.1-mini"),
            Self::Gemini => (
                "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
                "gemini-2.5-flash",
            ),
            Self::Claude => ("https://api.anthropic.com/v1/messages", "claude-haiku-4-5"),
            _ => unreachable!(),
        };
        let mut body = json!({
            "model": model, "max_tokens": limits.tokens,
            "messages": messages(message,if self==Self::Claude{""}else{instructions})
        });
        if self == Self::Claude && !instructions.is_empty() {
            body["system"] = json!(instructions)
        }
        let request = c.post(url).json(&body);
        if self == Self::Claude {
            request
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
        } else {
            request.bearer_auth(key)
        }
    }
}
// Never copy CLI credentials into our key store.
const ACCOUNT: &str = "andomi-account-v1";
const ENDPOINT: &str = "https://api.exaone.ai/v1/chat/completions";
pub(crate) const PROMPT: &str = "연결 확인용입니다. 안녕하세요 라고만 답하세요.";
/// The only page `exaone_open_guide` opens. The UI never passes a URL.
const GUIDE_URL: &str = "https://docs.exaone.ai/ko/docs/overview";
/// `<identifier>/exaone-api-key`; `installer-hooks.nsh` deletes the same name.
pub(crate) const TARGET: &str = "kr.or.auc.andomi.spike-s1s2/exaone-api-key";
const MAX_REPLY: usize = 65_536;
type Reply = Result<&'static str, &'static str>;
type Chat = Result<String, &'static str>;

/// Persistent key storage. Errors carry the Win32 error number for the log.
pub(crate) trait KeyStore: Send + Sync {
    fn read(&self) -> Result<Option<Zeroizing<String>>, u32>;
    /// Replaces any stored value.
    fn write(&self, key: &str) -> Result<(), u32>;
    /// Succeeds when nothing is stored.
    fn delete(&self) -> Result<(), u32>;
}

#[cfg(windows)]
pub(crate) struct CredentialStore {
    target: Vec<u16>,
}

#[cfg(windows)]
impl CredentialStore {
    pub(crate) fn new(target: &str) -> Self {
        Self {
            target: target.encode_utf16().chain(Some(0)).collect(),
        }
    }
}

#[cfg(windows)]
fn win32(error: &windows::core::Error) -> u32 {
    let hr = error.code().0 as u32;
    if hr & 0xFFFF_0000 == 0x8007_0000 {
        hr & 0xFFFF
    } else {
        hr
    }
}

#[cfg(windows)]
impl KeyStore for CredentialStore {
    fn read(&self) -> Result<Option<Zeroizing<String>>, u32> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::ERROR_NOT_FOUND;
        use windows::Win32::Security::Credentials::{
            CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC,
        };
        use zeroize::Zeroize;
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: NUL-terminated UTF-16 target; `found` receives a buffer that
        // is released with CredFree below.
        let read = unsafe {
            CredReadW(
                PCWSTR(self.target.as_ptr()),
                CRED_TYPE_GENERIC,
                None,
                &mut found,
            )
        };
        if let Err(error) = read {
            let code = win32(&error);
            return if code == ERROR_NOT_FOUND.0 {
                Ok(None)
            } else {
                Err(code)
            };
        }
        if found.is_null() {
            return Err(0);
        }
        // SAFETY: CredReadW succeeded, so `found` points to a valid CREDENTIALW
        // whose blob holds `CredentialBlobSize` bytes until CredFree.
        unsafe {
            let credential = &*found;
            let size = credential.CredentialBlobSize as usize;
            let key = if credential.CredentialBlob.is_null() || size == 0 {
                Zeroizing::new(String::new())
            } else {
                let blob = std::slice::from_raw_parts_mut(credential.CredentialBlob, size);
                // A value that is not UTF-8 fails validation as an empty key.
                let key = Zeroizing::new(std::str::from_utf8(blob).unwrap_or("").to_owned());
                blob.zeroize();
                key
            };
            CredFree(found as *const std::ffi::c_void);
            Ok(Some(key))
        }
    }

    fn write(&self, key: &str) -> Result<(), u32> {
        use windows::core::PWSTR;
        use windows::Win32::Security::Credentials::{
            CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        };
        let mut target = self.target.clone();
        let mut user: Vec<u16> = "Andomi AI\0".encode_utf16().collect();
        let blob = Zeroizing::new(key.as_bytes().to_vec());
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user.as_mut_ptr()),
            ..Default::default()
        };
        // SAFETY: every pointer in `credential` outlives the call; CredWriteW
        // only reads the blob.
        unsafe { CredWriteW(&credential, 0) }.map_err(|e| win32(&e))
    }

    fn delete(&self) -> Result<(), u32> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::ERROR_NOT_FOUND;
        use windows::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};
        // SAFETY: NUL-terminated UTF-16 target.
        match unsafe { CredDeleteW(PCWSTR(self.target.as_ptr()), CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            Err(error) if win32(&error) == ERROR_NOT_FOUND.0 => Ok(()),
            Err(error) => Err(win32(&error)),
        }
    }
}

/// Process-local store for non-Windows builds and tests. Clones share the value.
#[cfg(any(test, not(windows)))]
#[derive(Clone, Default)]
pub(crate) struct MemoryStore(std::sync::Arc<Mutex<Option<Zeroizing<String>>>>);

#[cfg(any(test, not(windows)))]
impl KeyStore for MemoryStore {
    fn read(&self) -> Result<Option<Zeroizing<String>>, u32> {
        let value = self.0.lock().map_err(|_| 0u32)?;
        Ok(value
            .as_ref()
            .map(|key| Zeroizing::new(key.as_str().to_owned())))
    }
    fn write(&self, key: &str) -> Result<(), u32> {
        *self.0.lock().map_err(|_| 0u32)? = Some(Zeroizing::new(key.to_owned()));
        Ok(())
    }
    fn delete(&self) -> Result<(), u32> {
        *self.0.lock().map_err(|_| 0u32)? = None;
        Ok(())
    }
}

#[derive(Default)]
struct Session {
    provider: Provider,
    key: Option<Zeroizing<String>>,
    retired_login: bool,
    generation: u64,
    // Pin the active route. SIWC holds its store lock while streaming, so
    // progress and cancellation checks must not reopen the account store.
    active_route: Option<(u64, Provider)>,
    // A fresh IPC call (including a manual retry) must not restart the burst.
    retry_after: Option<Duration>,
    limited_until: Option<(Provider, std::time::Instant, &'static str)>,
}

/// IPC error code plus, for credential failures, the event and Win32 number
/// that go to the log. Never the key or the target.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    code: &'static str,
    event: Option<(&'static str, u32)>,
}

impl From<&'static str> for Fault {
    fn from(code: &'static str) -> Self {
        Self { code, event: None }
    }
}

impl Fault {
    fn credential(event: &'static str, number: u32) -> Self {
        Self {
            code: "credential_error",
            event: Some((event, number)),
        }
    }

    fn report(self, app: &AppHandle) -> &'static str {
        if let Some((event, number)) = self.event {
            if let Some(spike) = app.try_state::<std::sync::Arc<crate::Spike>>() {
                spike.log.line("key", format!("{event} (error {number})"));
            }
        }
        self.code
    }
}

fn valid(key: &str) -> bool {
    (1..=1024).contains(&key.len())
        && key != "PENDING_USER_INPUT"
        && key.bytes().all(|b| b.is_ascii_graphic())
}

pub struct AiState {
    store: Box<dyn KeyStore>,
    verify_account: fn() -> Result<(), &'static str>,
    session: Mutex<Session>,
    /// A key check is on the network; a second save waits for it.
    verifying: AtomicBool,
}

impl Default for AiState {
    fn default() -> Self {
        #[cfg(windows)]
        let store = CredentialStore::new(TARGET);
        #[cfg(not(windows))]
        let store = MemoryStore::default();
        Self::with_store(Box::new(store))
    }
}

impl AiState {
    pub(crate) fn with_store(store: Box<dyn KeyStore>) -> Self {
        Self {
            store,
            verify_account: crate::account::verify,
            session: Mutex::new(Session::default()),
            verifying: AtomicBool::new(false),
        }
    }

    /// Fills an empty cache from the store. A stored value that fails
    /// validation counts as no key and is left for the next save to replace.
    fn load(&self, session: &mut Session) -> Result<bool, Fault> {
        if session.key.is_none() {
            session.retired_login = false;
            match self.store.read() {
                Ok(Some(blob)) => {
                    let (provider, key) = match blob.split_once(' ') {
                        None => (Provider::Exaone, blob.as_str()),
                        Some((tag, key)) => match serde_json::from_str::<Provider>(tag) {
                            Ok(p) => (p, key),
                            Err(_) => {
                                session.retired_login =
                                    matches!(tag, r#""google""# | r#""claudecode""#)
                                        && key == ACCOUNT;
                                return Ok(false);
                            }
                        },
                    };
                    if valid(key) && (!provider.account() || key == ACCOUNT) {
                        session.provider = provider;
                        session.key = Some(Zeroizing::new(key.to_owned()));
                    }
                }
                Ok(_) => (),
                Err(number) => return Err(Fault::credential("credential read failed", number)),
            }
        }
        Ok(session.key.is_some())
    }

    pub fn saved_provider(&self) -> Result<Provider, &'static str> {
        let mut s = self.session.lock().map_err(|_| "storage_error")?;
        if !self.load(&mut s).map_err(|f| f.code)? {
            return Err("invalid_key");
        }
        Ok(s.provider)
    }

    pub fn consented(&self, settings: &Settings, provider: Provider) -> Result<bool, &'static str> {
        if self.provider()? != provider {
            return Err("provider_mismatch");
        }
        Ok(settings.get().allows(provider, self.saved_provider()?))
    }

    pub fn provider(&self) -> Result<Provider, &'static str> {
        let mut s = self.session.lock().map_err(|_| "storage_error")?;
        if !self.load(&mut s).map_err(|f| f.code)? {
            return Err("invalid_key");
        }
        if let Some((generation, route)) = s.active_route {
            if generation == s.generation {
                return Ok(route);
            }
        }
        s.provider.effective(self.verify_account)
    }
    pub(crate) fn select_chatgpt(&self) -> Result<(), &'static str> {
        self.register(Provider::Chatgpt, ACCOUNT.into(), |_| {
            (self.verify_account)()
        })
        .map_err(|_| "gpt_switch")?;
        // Discard the cached marker so verification reads Credential Manager.
        let mut session = self.session.lock().map_err(|_| "gpt_switch")?;
        session.key = None;
        if !self.load(&mut session).map_err(|_| "gpt_switch")?
            || session.provider != Provider::Chatgpt
        {
            return Err("gpt_switch");
        }
        Ok(())
    }
    fn status(&self) -> Result<&'static str, Fault> {
        let mut session = self.session.lock().map_err(|_| "storage_error")?;
        Ok(if self.load(&mut session)? {
            "saved"
        } else if session.retired_login {
            "retired"
        } else {
            "none"
        })
    }

    /// True when a key is cached or stored. Unreadable storage counts as none.
    pub fn has_key(&self) -> bool {
        self.session
            .lock()
            .is_ok_and(|mut session| self.load(&mut session).unwrap_or(false))
    }

    /// Drops the cached key and abandons pending replies. The stored key stays.
    pub fn clear(&self) {
        let mut session = self.session.lock().unwrap_or_else(|e| e.into_inner());
        session.key = None;
        session.generation = session.generation.wrapping_add(1);
    }

    /// Checks the format, asks the provider whether it accepts the key and stores
    /// it only then. `verify` never sees the stored key or the session lock.
    #[cfg(test)]
    fn save_checked(
        &self,
        input: String,
        verify: impl FnOnce(&str) -> Result<(), &'static str>,
    ) -> Result<&'static str, Fault> {
        self.register(Provider::Exaone, input, verify)
    }
    fn register(
        &self,
        provider: Provider,
        input: String,
        verify: impl FnOnce(&str) -> Result<(), &'static str>,
    ) -> Result<&'static str, Fault> {
        let input = Zeroizing::new(input);
        let key = input.trim();
        if !valid(key) {
            return Err("invalid_key".into());
        }
        if self.verifying.swap(true, Ordering::SeqCst) {
            return Err("busy".into());
        }
        let checked = verify(key);
        self.verifying.store(false, Ordering::SeqCst);
        checked?;
        self.store_key(provider, key.to_owned())
    }

    #[cfg(test)]
    fn save(&self, input: String) -> Result<&'static str, Fault> {
        self.store_key(Provider::Exaone, input)
    }
    fn store_key(&self, provider: Provider, input: String) -> Result<&'static str, Fault> {
        let input = Zeroizing::new(input);
        let key = input.trim();
        if !valid(key) {
            return Err("invalid_key".into());
        }
        let mut session = self.session.lock().map_err(|_| "storage_error")?;
        // No in-memory fallback: a failed write keeps the previous state.
        let blob = Zeroizing::new(if provider == Provider::Exaone {
            key.to_owned()
        } else {
            format!(
                "{} {key}",
                serde_json::to_string(&provider).map_err(|_| "storage_error")?
            )
        });
        self.store
            .write(&blob)
            .map_err(|number| Fault::credential("credential write failed", number))?;
        session.provider = provider;
        session.key = Some(Zeroizing::new(key.to_owned()));
        session.limited_until = None;
        session.generation = session.generation.wrapping_add(1);
        Ok("saved")
    }

    /// Removes the stored key. Holding the lock keeps a concurrent load from
    /// caching the value that is being deleted.
    fn delete(&self) -> Result<&'static str, Fault> {
        let mut session = self.session.lock().unwrap_or_else(|e| e.into_inner());
        session.key = None;
        session.limited_until = None;
        session.generation = session.generation.wrapping_add(1);
        self.store
            .delete()
            .map_err(|number| Fault::credential("credential delete failed", number))?;
        Ok("none")
    }

    fn begin(&self, confirmed: bool) -> Result<u64, Fault> {
        if !confirmed {
            return Err("cancelled".into());
        }
        let mut session = self.session.lock().map_err(|_| "storage_error")?;
        if session.active_route.is_some() {
            return Err("busy".into());
        }
        if !self.load(&mut session)? {
            return Err("invalid_key".into());
        }
        let route = session.provider.effective(self.verify_account)?;
        if let Some((provider, until, code)) = session.limited_until {
            if route == provider && std::time::Instant::now() < until {
                return Err(code.into());
            }
        }
        session.retry_after = None;
        session.active_route = Some((session.generation, route));
        Ok(session.generation)
    }

    fn finish(&self, generation: u64, reply: Chat) -> Chat {
        let mut session = self.session.lock().map_err(|_| "storage_error")?;
        let active = session.active_route.take();
        if generation != session.generation {
            return Err("cancelled");
        }
        if let (Some((_, provider)), Err(code)) = (active, &reply) {
            if matches!(
                *code,
                "gpt_busy"
                    | "gpt_limit"
                    | "openai_limit"
                    | "openai_quota"
                    | "exaone_limit"
                    | "exaone_day_limit"
                    | "gemini_limit"
                    | "claude_limit"
                    | "ai_unavailable"
            ) {
                let now = std::time::Instant::now();
                let until = session
                    .retry_after
                    .and_then(|wait| now.checked_add(wait))
                    .unwrap_or_else(|| now + Duration::from_secs(15));
                session.limited_until = Some((provider, until, code));
            }
        }
        if let (Some(key), Ok(answer)) = (&session.key, &reply) {
            if answer.contains(key.as_str()) {
                return Err("invalid_response");
            }
        }
        reply
    }
}

#[tauri::command]
pub async fn exaone_key_status(win: WebviewWindow, state: State<'_, AiState>) -> Reply {
    authorize(&win)?;
    state.status().map_err(|f| f.report(win.app_handle()))
}

/// Key check before saving: 200 accepts, 401/403 reject, anything else
/// (other statuses, timeouts, no network) cannot decide.
fn verdict(code: u16) -> Result<(), &'static str> {
    match code {
        200 => Ok(()),
        401 | 403 => Err("invalid_key"),
        429 => Err("rate_limit"),
        _ => Err(crate::ai_http::status_error(code)),
    }
}

/// Minimal request with the candidate key over the same fixed HTTPS
/// route as every other request: no redirects, bounded retries.
fn verify_online(app: &AppHandle, provider: Provider, key: &str) -> Result<(), &'static str> {
    let request = provider.request(
        &client(VERIFY).map_err(crate::ai_http::transport)?,
        key,
        &single(PROMPT),
        "",
        VERIFY,
    );
    let response = crate::ai_http::limited(request, provider, "verify", || true, &|event| {
        if let crate::ai_http::Retry::Automatic(ms) = event {
            retry_event(app, Kind::Standard, ms)
        }
    })?;
    if let Err(error) = verdict(response.status().as_u16()) {
        crate::ai_http::error_body(response);
        return Err(error);
    }
    read_json(response, VERIFY).map(|_| ()).map_err(|e| {
        if e == "invalid_response" {
            "verify_json"
        } else {
            e
        }
    })
}

#[tauri::command]
pub async fn ai_provider(
    win: WebviewWindow,
    state: State<'_, AiState>,
) -> Result<Provider, &'static str> {
    authorize(&win)?;
    state.provider()
}
#[tauri::command]
pub async fn exaone_key_save(win: WebviewWindow, key: String, provider: Provider) -> Reply {
    authorize(&win)?;
    let handle = win.app_handle().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AiState>();
        if provider.account() {
            state.select_chatgpt().map(|_| "saved").map_err(Fault::from)
        } else if provider == Provider::Exaone {
            state.register(provider, key, |key| verify_online(&handle, provider, key))
        } else {
            Err("invalid_input".into())
        }
    })
    .await
    .map_err(|_| "storage_error")?;
    if let Err(Fault { code, event: None }) = &result {
        if let Some(spike) = win.try_state::<std::sync::Arc<crate::Spike>>() {
            spike.log.line("key", format!("not saved ({code})"));
        }
    }
    let result = result.map_err(|f| f.report(win.app_handle()))?;
    win.state::<Settings>().record(|p| p.set_ai_consent(None));
    crate::docs_helper::clear(win.app_handle());
    Ok(result)
}

#[tauri::command]
pub async fn exaone_key_delete(
    win: WebviewWindow,
    state: State<'_, AiState>,
    provider: Option<Provider>,
) -> Reply {
    authorize(&win)?;
    crate::trial::lock_session(win.app_handle());
    crate::docs_helper::dismiss(win.app_handle());
    // Disconnecting a preferred login must not erase a dormant API key.
    if provider == Some(Provider::Chatgpt) {
        let mut session = state.session.lock().map_err(|_| "storage_error")?;
        if state.load(&mut session).map_err(|f| f.code)? && !session.provider.account() {
            session.key = None;
            return Ok("none");
        }
    }
    state.delete().map_err(|f| f.report(win.app_handle()))
}

#[tauri::command]
pub async fn exaone_open_guide(win: WebviewWindow) -> Reply {
    authorize(&win)?;
    open_browser(GUIDE_URL)
}
pub(crate) fn open_browser(_destination: &str) -> Reply {
    #[cfg(windows)]
    {
        use std::ptr::null;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                operation: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show: i32,
            ) -> *mut std::ffi::c_void;
        }
        let open: Vec<u16> = "open\0".encode_utf16().collect();
        let url: Vec<u16> = _destination.encode_utf16().chain(Some(0)).collect();
        // SAFETY: app-built HTTPS destination, valid NUL-terminated UTF-16 pointers,
        // no parameters, no user-supplied paths or shell command line.
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                open.as_ptr(),
                url.as_ptr(),
                null(),
                null(),
                1,
            )
        };
        if rc as isize > 32 {
            return Ok("ok");
        }
    }
    Err("connection")
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Standard,
    Chat,
    Draft,
    Polish,
}
#[derive(Clone, Copy)]
struct Limits {
    kind: Kind,
    chars: usize,
    tokens: u32,
    bytes: usize,
    seconds: u64,
}
const CHAT: Limits = Limits {
    kind: Kind::Standard,
    chars: 2000,
    tokens: 2048,
    bytes: MAX_REPLY,
    seconds: 45,
};
/// Authentication only. No completed answer required.
const VERIFY: Limits = Limits {
    kind: Kind::Standard,
    chars: 2000,
    tokens: 16,
    bytes: MAX_REPLY,
    seconds: 20,
};
/// Schedule extraction includes instructions and the user input.
const EXTRACT: Limits = Limits {
    kind: Kind::Standard,
    chars: 3200,
    tokens: 2048,
    bytes: MAX_REPLY,
    seconds: 45,
};
const DOCUMENT: Limits = Limits {
    kind: Kind::Draft,
    chars: 40000,
    tokens: 4096,
    bytes: 128 * 1024,
    // Long drafts can be silent during reasoning, including before headers.
    seconds: 300,
};

#[cfg(test)]
fn payload(message: &str) -> Value {
    request_payload(&single(message), "", CHAT)
}
fn single(message: &str) -> Vec<Value> {
    vec![json!({"role":"user","content":message})]
}
fn messages(message: &[Value], instructions: &str) -> Vec<Value> {
    let mut input = vec![];
    if !instructions.is_empty() {
        input.push(json!({"role":"system","content":instructions}))
    }
    input.extend_from_slice(message);
    input
}
fn request_payload(message: &[Value], instructions: &str, limits: Limits) -> Value {
    let messages = messages(message, instructions);
    json!({
        "model":"k-exaone", "stream":false, "reasoning_effort":"low", "max_tokens":limits.tokens,
        "messages":messages
    })
}

#[cfg(test)]
fn check(code: u16, body: impl Read) -> Chat {
    reply_status(code)?;
    check_reply(Provider::Exaone, body, CHAT)
}
fn read_json(body: impl Read, limits: Limits) -> Result<Value, &'static str> {
    let mut bytes = Vec::new();
    body.take((limits.bytes + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(crate::ai_http::interrupted)?;
    if bytes.len() > limits.bytes {
        return Err("invalid_response");
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid_response")?;
    if !data.is_object() || !data["error"].is_null() {
        return Err("invalid_response");
    }
    Ok(data)
}
fn reply_status(code: u16) -> Result<(), &'static str> {
    match code {
        200 => Ok(()),
        401 | 403 => Err("authentication"),
        429 => Err("rate_limit"),
        _ => Err(crate::ai_http::status_error(code)),
    }
}
fn check_reply(provider: Provider, body: impl Read, limits: Limits) -> Chat {
    let data = read_json(body, limits)?;
    if provider == Provider::Claude {
        if data["role"] != "assistant"
            || data["stop_reason"] != "end_turn"
            || !data["error"].is_null()
            || data["content"].as_array().map(Vec::len) != Some(1)
            || data["content"][0]["type"] != "text"
        {
            return Err("invalid_response");
        }
        return data["content"][0]["text"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or("invalid_response");
    }
    let choice = &data["choices"][0];
    let msg = &choice["message"];
    if (provider == Provider::Exaone
        && !data["model"].as_str().is_some_and(|m| {
            m == "k-exaone"
                || m.strip_prefix("k-exaone")
                    .is_some_and(|v| v.len() > 1 && v.starts_with(['-', '.', ':']))
        }))
        || !data["error"].is_null()
        || data["choices"].as_array().map(Vec::len) != Some(1)
        || !(choice["finish_reason"] == "stop"
            || (provider == Provider::Exaone && choice["finish_reason"] == "length"))
        || msg["role"] != "assistant"
        || !msg["function_call"].is_null()
        || !(msg["tool_calls"].is_null() || msg["tool_calls"].as_array().is_some_and(Vec::is_empty))
    {
        return Err("invalid_response");
    }
    let fields = if provider == Provider::Exaone {
        &["content", "reasoning_content"][..]
    } else {
        &["content"][..]
    };
    fields
        .iter()
        .find_map(|field| {
            msg[*field]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .map(str::to_owned)
        .ok_or(if choice["finish_reason"] == "length" {
            "token_limit"
        } else {
            "empty_reply"
        })
}

#[cfg(test)]
fn validate(message: &str, key: &str) -> Result<(), &'static str> {
    validate_input(message, key, CHAT)
}
fn validate_input(message: &str, key: &str, limits: Limits) -> Result<(), &'static str> {
    if message.trim().is_empty()
        || message.chars().count() > limits.chars
        || message.contains(key)
        || message.contains('\0')
    {
        return Err("invalid_input");
    }
    Ok(())
}

fn client(limits: Limits) -> reqwest::Result<reqwest::blocking::Client> {
    crate::ai_http::builder(Duration::from_secs(limits.seconds))
        .https_only(true)
        .build()
}

struct Call {
    message: Vec<Value>,
    instructions: String,
    limits: Limits,
    on_text: Box<dyn FnMut(&str) + Send>,
}
impl Call {
    fn plain(message: String, limits: Limits) -> Self {
        Self {
            message: single(&message),
            limits,
            instructions: String::new(),
            on_text: Box::new(|_| {}),
        }
    }
}
fn budget(message: &[Value], limits: Limits) -> Result<(), &'static str> {
    if message
        .iter()
        .filter_map(|m| m["content"].as_str())
        .map(|s| s.chars().count())
        .sum::<usize>()
        > limits.chars
    {
        return Err("chat_limit");
    }
    Ok(())
}
fn retry_event(app: &AppHandle, kind: Kind, ms: u64) {
    use tauri::{Emitter, EventTarget};
    let label = if matches!(kind, Kind::Standard) {
        "trial"
    } else {
        "docpanel"
    };
    let _ = app.emit_to(EventTarget::webview_window(label), "ai://retry", ms);
}
fn probe(
    app: &AppHandle,
    ai: &AiState,
    generation: u64,
    call: Call,
    active: impl Fn() -> bool,
) -> Chat {
    let Call {
        message,
        instructions,
        limits,
        mut on_text,
    } = call;
    let progress = |event| match event {
        crate::ai_http::Retry::Automatic(ms) => retry_event(app, limits.kind, ms),
        crate::ai_http::Retry::Cooldown(wait) => {
            if let Ok(mut s) = ai.session.lock() {
                if s.generation == generation {
                    s.retry_after = Some(wait);
                }
            }
        }
    };
    let message = &message;
    budget(message, limits)?;
    let (provider, request) = {
        let session = ai.session.lock().map_err(|_| "storage_error")?;
        if generation != session.generation {
            return Err("cancelled");
        }
        let key = session.key.as_ref().ok_or("invalid_key")?;
        for m in message {
            let content = m["content"].as_str().ok_or("invalid_input")?;
            if m["role"] != "assistant" || !content.trim().is_empty() {
                validate_input(content, key, limits)?
            }
        }
        let (_, route) = session.active_route.ok_or("cancelled")?;
        if route.account() {
            drop(session);
            return crate::account::send(
                crate::account::Request {
                    message,
                    instructions: &instructions,
                    max: limits.bytes,
                    idle_seconds: limits.seconds,
                    progress: &progress,
                    on_text: &mut on_text,
                },
                || active() && ai.session.lock().is_ok_and(|s| s.generation == generation),
            );
        }
        let client = client(limits).map_err(crate::ai_http::transport)?;
        (
            route,
            route.request(&client, key, message, &instructions, limits),
        )
    };
    if !active() {
        return Err("cancelled");
    }
    let stage = match limits.kind {
        Kind::Standard => "standard",
        Kind::Chat => "chat",
        Kind::Draft => "draft",
        Kind::Polish => "polish",
    };
    let response = crate::ai_http::limited(
        request,
        provider,
        stage,
        || active() && ai.session.lock().is_ok_and(|s| s.generation == generation),
        &progress,
    )?;
    let status = response.status().as_u16();
    if let Err(error) = reply_status(status) {
        crate::ai_http::error_body(response);
        return Err(error);
    }
    let id = crate::ai_http::request_id(&response);
    let body = std::time::Instant::now();
    check_reply(provider, response, limits).inspect_err(|error| {
        if *error == "ai_timeout" {
            crate::ai_http::timing("key_body_timeout", body);
        }
        crate::ai_http::log(status, error, &id)
    })
}

async fn send(
    win: WebviewWindow,
    state: State<'_, AiState>,
    confirmed: bool,
    message: String,
) -> Chat {
    authorize(&win)?;
    transmit(
        win.app_handle().clone(),
        &state,
        confirmed,
        Call::plain(message, CHAT),
        || true,
    )
    .await
}

pub(crate) async fn document(
    handle: tauri::AppHandle,
    message: Vec<Value>,
    instructions: String,
    kind: Kind,
    on_text: impl FnMut(&str) + Send + 'static,
    active: impl Fn() -> bool + Send + 'static,
) -> Chat {
    let state = handle.state::<AiState>();
    let limits = match kind {
        Kind::Chat => Limits {
            kind,
            chars: 40000,
            tokens: 2048,
            bytes: 16384,
            seconds: 120,
        },
        _ => Limits { kind, ..DOCUMENT },
    };
    transmit(
        handle.clone(),
        &state,
        true,
        Call {
            message,
            instructions,
            limits,
            on_text: Box::new(on_text),
        },
        active,
    )
    .await
}

async fn transmit(
    handle: tauri::AppHandle,
    state: &AiState,
    confirmed: bool,
    call: Call,
    active: impl Fn() -> bool + Send + 'static,
) -> Chat {
    let panel = !matches!(call.limits.kind, Kind::Standard);
    let app = handle.clone();
    let report = |code: &&'static str| {
        use tauri::{Emitter, EventTarget};
        if !panel {
            return;
        }
        let Some((_, until, error)) = state.session.lock().ok().and_then(|s| s.limited_until)
        else {
            return;
        };
        if error == *code {
            let ms = until
                .saturating_duration_since(std::time::Instant::now())
                .as_millis()
                .min(u64::MAX as u128) as u64;
            let _ = app.emit_to(
                EventTarget::webview_window("docpanel"),
                "ai://cooldown",
                (error, ms),
            );
        }
    };
    let generation = state
        .begin(confirmed)
        .map_err(|f| f.report(&handle))
        .inspect_err(report)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        probe(
            &handle,
            &handle.state::<AiState>(),
            generation,
            call,
            active,
        )
    })
    .await
    .unwrap_or(Err("connection"));
    state.finish(generation, result).inspect_err(report)
}

#[tauri::command]
pub async fn exaone_schedule(
    win: WebviewWindow,
    state: State<'_, AiState>,
    settings: State<'_, Settings>,
    message: String,
    provider: Provider,
) -> Result<Draft, &'static str> {
    authorize(&win)?;
    if !state.consented(&settings, provider)? {
        return Err("consent_required");
    }
    if message.trim().is_empty() || message.chars().count() > 200 {
        return Err("invalid_input");
    }
    let now = jiff::Timestamp::now()
        .in_tz(assist::ZONE)
        .map_err(|_| "invalid_input")?;
    let prompt = assist::extraction_prompt(&message, &now);
    let handle = win.app_handle().clone();
    let text = transmit(
        handle.clone(),
        &state,
        true,
        Call::plain(prompt, EXTRACT),
        move || handle.state::<AiState>().provider() == Ok(provider),
    )
    .await?;
    assist::parse_draft(&text, now.date()).ok_or("schedule_unclear")
}

#[tauri::command]
pub async fn ai_consent_status(
    win: WebviewWindow,
    provider: Provider,
    settings: State<'_, Settings>,
) -> Result<bool, &'static str> {
    authorize(&win)?;
    win.state::<AiState>().consented(&settings, provider)
}

/// Stores the one-time AI consent. Only `agreed: true` (the checked box)
/// is accepted; there is no IPC to withdraw it from the page.
#[tauri::command]
pub async fn ai_consent_save(
    win: WebviewWindow,
    provider: Provider,
    settings: State<'_, Settings>,
    agreed: bool,
) -> Result<bool, &'static str> {
    authorize(&win)?;
    if !agreed {
        return Err("cancelled");
    }
    if win.state::<AiState>().provider()? != provider {
        return Err("provider_mismatch");
    }
    settings
        .update(|p| p.set_ai_consent(Some(provider)))
        .map(|p| p.ai_consent)
}

#[tauri::command]
pub async fn exaone_test(win: WebviewWindow, state: State<'_, AiState>, confirmed: bool) -> Reply {
    send(win, state, confirmed, PROMPT.to_owned())
        .await
        .map(|_| "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_conversation_payloads() {
        let instructions = "지".repeat(13200);
        let input = vec![
            json!({"role":"user","content":"시작"}),
            json!({"role":"assistant","content":"답"}),
            json!({"role":"user","content":"가".repeat(39997)}),
        ];
        assert_eq!(budget(&input, DOCUMENT), Ok(()));
        assert_eq!(
            budget(&single(&"가".repeat(40001)), DOCUMENT),
            Err("chat_limit")
        );
        for provider in [Provider::Claude, Provider::Exaone] {
            let request = provider
                .request(
                    &client(DOCUMENT).unwrap(),
                    "mock",
                    &input,
                    &instructions,
                    DOCUMENT,
                )
                .build()
                .unwrap();
            let body: Value =
                serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
            if provider == Provider::Claude {
                assert_eq!(body["system"], instructions);
                assert_eq!(body["messages"], json!(input));
            } else {
                assert_eq!(
                    body["messages"][0],
                    json!({"role":"system","content":instructions})
                );
                assert_eq!(&body["messages"].as_array().unwrap()[1..], input.as_slice());
            }
        }
    }
    #[test]
    fn document_limits_are_separate() {
        let message = "가".repeat(DOCUMENT.chars);
        assert!(validate_input(&message, "key", DOCUMENT).is_ok());
        assert_eq!(
            validate_input(&(message.clone() + "가"), "key", DOCUMENT),
            Err("invalid_input")
        );
        assert_eq!(validate_input(&message, "key", CHAT), Err("invalid_input"));
        assert_eq!(
            request_payload(&single(&message), "", DOCUMENT)["max_tokens"],
            4096
        );
        assert_eq!(DOCUMENT.seconds, 300);
        assert_eq!(DOCUMENT.bytes, 131072);
    }

    #[test]
    fn only_the_confirmed_question_is_sent() {
        let key = "mock-key-736";
        for bad in [" ", "a\0b", "질문 mock-key-736 입니다", &"가".repeat(2001)] {
            assert_eq!(validate(bad, key), Err("invalid_input"));
        }
        assert!(validate(&"가".repeat(2000), key).is_ok());
        let question = "  예시 질문\n두 번째 줄  ";
        assert_eq!(
            payload(question),
            json!({
                "model":"k-exaone", "stream":false, "reasoning_effort":"low", "max_tokens":2048,
                "messages":[{"role":"user","content":question}]
            })
        );
        let state = memory();
        assert!(!state.has_key());
        state.save(key.into()).unwrap();
        assert!(state.has_key());
        let ticket = state.begin(true).unwrap();
        assert_eq!(
            state.finish(ticket, Ok(format!("key={key}"))),
            Err("invalid_response")
        );
        let ticket = state.begin(true).unwrap();
        state.save("new-key".into()).unwrap();
        assert_eq!(state.finish(ticket, Ok("old".into())), Err("cancelled"));
    }

    // Unit tests must not read a developer's real ChatGPT credentials.
    fn test_state(store: Box<dyn KeyStore>) -> AiState {
        let mut state = AiState::with_store(store);
        state.verify_account = || Err("gpt_login");
        state
    }

    fn memory() -> AiState {
        test_state(Box::new(MemoryStore::default()))
    }

    fn code<T>(result: Result<T, Fault>) -> Result<T, &'static str> {
        result.map_err(|fault| fault.code)
    }

    /// Fails the chosen operations; otherwise behaves like `MemoryStore`.
    #[derive(Default)]
    struct FailingStore {
        inner: MemoryStore,
        read: bool,
        write: bool,
        delete: bool,
    }

    impl KeyStore for FailingStore {
        fn read(&self) -> Result<Option<Zeroizing<String>>, u32> {
            if self.read {
                return Err(1312);
            }
            self.inner.read()
        }
        fn write(&self, key: &str) -> Result<(), u32> {
            if self.write {
                return Err(5);
            }
            self.inner.write(key)
        }
        fn delete(&self) -> Result<(), u32> {
            if self.delete {
                return Err(5);
            }
            self.inner.delete()
        }
    }

    #[test]
    fn key_session_and_confirmation() {
        let state = memory();
        assert_eq!(code(state.begin(true)), Err("invalid_key"));
        for bad in ["", " ", "PENDING_USER_INPUT", "a\nb", &"a".repeat(1025)] {
            assert_eq!(code(state.save(bad.to_owned())), Err("invalid_key"));
        }
        assert_eq!(code(state.save(" dummy ".into())), Ok("saved"));
        assert_eq!(code(state.begin(false)), Err("cancelled"));
        let ticket = state.begin(true).unwrap();
        assert_eq!(code(state.begin(true)), Err("busy"));
        state.clear();
        assert_eq!(state.finish(ticket, Ok("ok".into())), Err("cancelled"));
        // The stored key is loaded again after a lock.
        let ticket = state.begin(true).unwrap();
        assert_eq!(state.finish(ticket, Ok("ok".into())), Ok("ok".into()));
        assert_eq!(code(state.delete()), Ok("none"));
        assert_eq!(code(state.begin(true)), Err("invalid_key"));
        assert_eq!(
            payload(PROMPT)["messages"],
            json!([{"role":"user","content":PROMPT}])
        );
    }

    #[test]
    fn key_is_checked_before_it_is_stored() {
        let store = MemoryStore::default();
        let state = test_state(Box::new(store.clone()));
        let mut seen = String::new();
        let rejected = state.save_checked(" bad-key ".into(), |k| {
            seen = k.to_owned();
            Err("invalid_key")
        });
        assert_eq!(code(rejected), Err("invalid_key"));
        assert_eq!(seen, "bad-key");
        assert!(store.read().unwrap().is_none());
        assert_eq!(
            code(state.save_checked("mock-key".into(), |_| Err("unverified"))),
            Err("unverified")
        );
        assert!(!state.has_key());
        // Format errors never reach the network.
        assert_eq!(
            code(state.save_checked("PENDING_USER_INPUT".into(), |_| panic!("sent"))),
            Err("invalid_key")
        );
        assert_eq!(
            code(state.save_checked("good-key".into(), |_| Ok(()))),
            Ok("saved")
        );
        assert!(state.has_key());
        // A rejected replacement keeps the previous key.
        assert_eq!(
            code(state.save_checked("other-key".into(), |_| Err("invalid_key"))),
            Err("invalid_key")
        );
        assert_eq!(
            store.read().unwrap().as_deref().map(String::as_str),
            Some("good-key")
        );
        for (status, out) in [
            (200, Ok(())),
            (401, Err("invalid_key")),
            (403, Err("invalid_key")),
            (429, Err("rate_limit")),
            (302, Err("ai_redirect")),
            (500, Err("ai_unavailable")),
        ] {
            assert_eq!(verdict(status), out);
        }
        assert_eq!(
            request_payload(&single(PROMPT), "", VERIFY)["max_tokens"],
            16
        );
    }

    #[test]
    fn schedule_reply_shape() {
        let draft = assist::parse_draft(
            r#"{"intent":"schedule","title":"회의","date":"2026-12-22","start":"13:00"}"#,
            jiff::civil::date(2026, 12, 19),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(draft).unwrap(),
            json!({"title":"회의","date":"2026-12-22","start":"13:00","end":null,"allDay":false})
        );
    }

    #[test]
    fn saved_key_survives_restart_and_lock() {
        let store = MemoryStore::default();
        let first = test_state(Box::new(store.clone()));
        assert_eq!(code(first.status()), Ok("none"));
        assert_eq!(code(first.save(" mock-key-1 ".into())), Ok("saved"));
        assert_eq!(
            store.read().unwrap().as_deref().map(String::as_str),
            Some("mock-key-1")
        );

        // A new process reads the stored key without asking again.
        let second = test_state(Box::new(store.clone()));
        assert!(second.session.lock().unwrap().key.is_none());
        assert_eq!(code(second.status()), Ok("saved"));
        assert!(second.has_key());

        // Lock, idle and quit drop only the cache and cancel pending replies.
        let ticket = second.begin(true).unwrap();
        second.clear();
        assert!(second.session.lock().unwrap().key.is_none());
        assert!(store.read().unwrap().is_some());
        assert_eq!(second.finish(ticket, Ok("late".into())), Err("cancelled"));
        assert_eq!(code(second.status()), Ok("saved"));

        // Deleting removes the stored value; other instances find nothing.
        assert_eq!(code(second.delete()), Ok("none"));
        assert!(store.read().unwrap().is_none());
        assert_eq!(code(second.status()), Ok("none"));
        assert_eq!(code(test_state(Box::new(store)).status()), Ok("none"));
        // Deleting a missing key succeeds.
        assert_eq!(code(second.delete()), Ok("none"));
    }

    #[test]
    fn credential_failures_keep_the_previous_state() {
        // Write failure with nothing stored: still none, no memory fallback.
        let state = test_state(Box::new(FailingStore {
            write: true,
            ..Default::default()
        }));
        assert_eq!(
            state.save("mock-key".into()),
            Err(Fault::credential("credential write failed", 5))
        );
        assert_eq!(code(state.status()), Ok("none"));
        assert!(!state.has_key());

        // Write failure over a saved key: the old key stays in use.
        let inner = MemoryStore::default();
        inner.write("old-key").unwrap();
        let state = test_state(Box::new(FailingStore {
            inner: inner.clone(),
            write: true,
            ..Default::default()
        }));
        assert_eq!(code(state.status()), Ok("saved"));
        let ticket = state.begin(true).unwrap();
        assert_eq!(code(state.save("new-key".into())), Err("credential_error"));
        assert_eq!(state.finish(ticket, Ok("ok".into())), Ok("ok".into()));
        assert_eq!(
            state
                .session
                .lock()
                .unwrap()
                .key
                .as_deref()
                .map(String::as_str),
            Some("old-key")
        );
        assert_eq!(
            inner.read().unwrap().as_deref().map(String::as_str),
            Some("old-key")
        );

        // Read failure: status reports it, requests do not start.
        let state = test_state(Box::new(FailingStore {
            read: true,
            ..Default::default()
        }));
        assert_eq!(
            state.status(),
            Err(Fault::credential("credential read failed", 1312))
        );
        assert_eq!(code(state.begin(true)), Err("credential_error"));
        assert!(!state.has_key());

        // Delete failure is reported; the cache is gone either way.
        let inner = MemoryStore::default();
        inner.write("old-key").unwrap();
        let state = test_state(Box::new(FailingStore {
            inner,
            delete: true,
            ..Default::default()
        }));
        assert_eq!(code(state.delete()), Err("credential_error"));
        assert!(state.session.lock().unwrap().key.is_none());
    }

    #[test]
    fn old_openai_key_and_login_use_the_same_route_for_display_and_send() {
        let mut state = memory();
        state.store.write(r#""openai" legacy-key"#).unwrap();
        assert!(state.provider() == Ok(Provider::Openai));
        let generation = state.begin(true).unwrap();
        assert_eq!(
            state.finish(generation, Err("openai_limit")),
            Err("openai_limit")
        );
        for _ in 0..4 {
            assert_eq!(code(state.begin(true)), Err("openai_limit"));
        }

        // The API cooldown must not block a subsequent ChatGPT request.
        state.verify_account = || Ok(());
        assert!(state.provider() == Ok(Provider::Chatgpt));
        let generation = state.begin(true).unwrap();
        state.verify_account = || Err("busy");
        assert!(state.provider() == Ok(Provider::Chatgpt));
        assert!(
            state.session.lock().unwrap().active_route == Some((generation, Provider::Chatgpt))
        );
        assert_eq!(state.finish(generation, Err("gpt_login")), Err("gpt_login"));
        assert!(state.provider() == Err("busy"));
    }

    #[test]
    fn login_takes_precedence_over_legacy_keys() {
        for saved in [
            Provider::Openai,
            Provider::Exaone,
            Provider::Gemini,
            Provider::Claude,
        ] {
            assert!(saved.effective(|| Ok(())) == Ok(Provider::Chatgpt));
            assert!(saved.effective(|| Err("gpt_login")) == Ok(saved));
            assert!(saved.effective(|| Err("storage_error")) == Err("storage_error"));
        }
        assert!(Provider::Chatgpt.effective(|| Err("gpt_login")) == Ok(Provider::Chatgpt));
    }

    #[test]
    fn account_selection_survives_lock() {
        let provider = Provider::Chatgpt;
        let state = memory();
        state
            .register(provider, ACCOUNT.into(), |_| Ok(()))
            .unwrap();
        state.clear();
        assert!(state.provider() == Ok(provider));
        assert!(state.has_key());
        state.delete().unwrap();
        assert!(!state.has_key());
    }

    #[test]
    fn retired_logins_require_reconnection() {
        for tag in ["google", "claudecode"] {
            let state = memory();
            state.store.write(&format!(r#""{tag}" {ACCOUNT}"#)).unwrap();
            assert_eq!(code(state.status()), Ok("retired"));
            assert_eq!(code(state.begin(true)), Err("invalid_key"));
            assert_eq!(code(state.save("mock-key".into())), Ok("saved"));
        }
    }

    #[test]
    fn registered_provider_survives_lock_and_rejects_tool_output() {
        for provider in [Provider::Claude, Provider::Gemini, Provider::Openai] {
            let state = memory();
            state
                .register(provider, "dummy".into(), |_| Ok(()))
                .unwrap();
            state.clear();
            assert!(state.provider() == Ok(provider));
            let body = if provider == Provider::Claude {
                json!({"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"ok"}]})
            } else {
                json!({"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}]})
            };
            assert_eq!(
                check_reply(provider, body.to_string().as_bytes(), CHAT).unwrap(),
                "ok"
            );
            assert!(check_reply(
                provider,
                br#"{"content":[{"type":"tool_use"}]}"#.as_slice(),
                CHAT
            )
            .is_err());
        }
    }
    #[test]
    fn invalid_stored_value_counts_as_none() {
        for stored in ["", "PENDING_USER_INPUT", "a b", "키", &"a".repeat(1025)] {
            let store = MemoryStore::default();
            store.write(stored).unwrap();
            let state = test_state(Box::new(store.clone()));
            assert_eq!(code(state.status()), Ok("none"));
            assert_eq!(code(state.begin(true)), Err("invalid_key"));
            // Left in place until the next save replaces it.
            assert!(store.read().unwrap().is_some());
            assert_eq!(code(state.save("mock-key".into())), Ok("saved"));
            assert_eq!(
                store.read().unwrap().as_deref().map(String::as_str),
                Some("mock-key")
            );
        }
    }

    #[test]
    fn credential_target_matches_identifier_and_uninstaller() {
        let conf: Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        let identifier = conf["identifier"].as_str().unwrap();
        assert_eq!(TARGET, format!("{identifier}/exaone-api-key"));
        let hooks = include_str!("../installer-hooks.nsh");
        assert!(hooks.contains("CredDeleteW(w \"${BUNDLEID}/exaone-api-key\""));
        // NSIS reads the hook file without a BOM; keep it ASCII.
        assert!(hooks.is_ascii());
        assert_eq!(conf["mainBinaryName"], "andomi-spike-s1s2");
        assert_eq!(conf["productName"], "\u{C548}\u{B3C4}\u{BBF8}");
        assert!(GUIDE_URL.starts_with("https://docs.exaone.ai/"));
    }

    /// Real Credential Manager round trip on a throwaway target.
    #[cfg(windows)]
    #[test]
    fn credential_manager_round_trip() {
        let target = format!("kr.or.auc.andomi.spike-s1s2/test-{}", uuid::Uuid::new_v4());
        let store = CredentialStore::new(&target);
        assert_eq!(store.read(), Ok(None));
        assert_eq!(store.delete(), Ok(()));
        store.write("mock-key-a").unwrap();
        store.write("mock-key-b").unwrap();
        assert_eq!(
            store.read().unwrap().as_deref().map(String::as_str),
            Some("mock-key-b")
        );
        store.delete().unwrap();
        assert_eq!(store.read(), Ok(None));
        assert_eq!(store.delete(), Ok(()));
    }

    #[test]
    fn reasoning_replies() {
        let mut data = json!({"model":"k-exaone-2026","choices":[{"finish_reason":"length","message":{"role":"assistant","content":null,"reasoning_content":"추론"}}]});
        assert!(read_json(data.to_string().as_bytes(), VERIFY).is_ok());
        for bad in ["null", "<html>", r#"{"error":{}}"#] {
            assert!(read_json(bad.as_bytes(), VERIFY).is_err());
        }
        assert_eq!(check(200, data.to_string().as_bytes()), Ok("추론".into()));
        data["choices"][0]["message"]["content"] = json!("답");
        assert_eq!(check(200, data.to_string().as_bytes()), Ok("답".into()));
        data["choices"][0]["message"] = json!({"role":"assistant"});
        assert_eq!(check(200, data.to_string().as_bytes()), Err("token_limit"));
    }

    #[test]
    fn limited_replies() {
        let mut response = json!({"model":"k-exaone","choices":[{"finish_reason":"stop",
            "message":{"role":"assistant","content":"\n안녕하세요"}}]});
        assert_eq!(
            check(200, response.to_string().as_bytes()),
            Ok("안녕하세요".into())
        );
        response["choices"][0]["message"]["tool_calls"] = json!([{}]);
        assert_eq!(
            check(200, response.to_string().as_bytes()),
            Err("invalid_response")
        );
        assert_eq!(
            check(200, &vec![0; MAX_REPLY + 1][..]),
            Err("invalid_response")
        );
        for (status, err) in [
            (401, "authentication"),
            (403, "authentication"),
            (429, "rate_limit"),
            (302, "ai_redirect"),
            (500, "ai_unavailable"),
        ] {
            assert_eq!(check(status, b"sensitive".as_slice()), Err(err));
        }
    }
}
