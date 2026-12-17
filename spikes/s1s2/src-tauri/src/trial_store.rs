//! Single-profile test vault. Only the IPC worker thread performs I/O and Argon2.
use andomi_vault::{open, seal, Purpose};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use tempfile::NamedTempFile;
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

pub type Result<T> = std::result::Result<T, &'static str>;
pub type Password = Zeroizing<String>;
const STORAGE: &str = "storage_error";
const INVALID: &str = "invalid_envelope";
const INPUT: &str = "invalid_input";
const LOCKED: &str = "locked";
const MAX_ITEMS: usize = 10_000;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    schedules: Vec<Entry>,
    occurrences: [(); 0],
    notifications: [(); 0],
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Entry {
    id: String,
    title: String,
    start_at: String,
    time_zone: String,
    repeat: String,
    remind_minutes: [(); 0],
}
impl Drop for Entry {
    fn drop(&mut self) {
        self.title.zeroize();
        self.start_at.zeroize();
        self.id.zeroize();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    title: String,
    start_at: String,
}

#[derive(Serialize)]
pub struct View {
    state: &'static str,
    items: Vec<Item>,
}

pub enum Request {
    Status,
    Lock,
    Create(Password, Password),
    Unlock(Password),
    Add(String, String),
    Export(Password, Password),
    Import(Password),
}

struct Session {
    password: Password,
    body: Body,
    // Compare exact authenticated bytes before publication, never overwrite a stale vault.
    revision: Vec<u8>,
    _writer: File,
}

pub struct Store {
    path: PathBuf,
    session: Mutex<Option<Session>>,
    // This lock only covers the commit point. Closing the window need never
    // wait for a dialog or key derivation and invalidates this whole instance.
    active: Mutex<bool>,
}

fn valid(title: &str, start: &str) -> bool {
    if title.trim().is_empty()
        || title.len() > 512
        || start.len() != 25
        || !start.ends_with(":00+09:00")
        || start < "1970"
    {
        return false;
    }
    let Ok(zoned) = start
        .parse::<jiff::Timestamp>()
        .and_then(|t| t.in_tz("Asia/Seoul"))
    else {
        return false;
    };
    zoned.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string() == start
}

fn decode(bytes: &[u8]) -> Result<Body> {
    let body: Body = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    if body.schedules.len() > MAX_ITEMS {
        return Err(INVALID);
    }
    let mut ids = HashSet::new();
    for row in &body.schedules {
        let uuid = Uuid::parse_str(&row.id).map_err(|_| INVALID)?;
        if uuid.get_version_num() != 4
            || uuid.get_variant() != uuid::Variant::RFC4122
            || uuid.to_string() != row.id
            || !ids.insert(&row.id)
            || !valid(&row.title, &row.start_at)
            || row.time_zone != "Asia/Seoul"
            || row.repeat != "none"
        {
            return Err(INVALID);
        }
    }
    Ok(body)
}

fn confirmed(password: Password, confirmation: Password) -> Result<Password> {
    if password != confirmation || password.trim().is_empty() || password.len() > 1024 {
        return Err(INPUT);
    }
    Ok(password)
}

fn bytes(path: &Path) -> Result<Vec<u8>> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(STORAGE);
    }
    let mut buf = Vec::new();
    File::open(path)
        .map_err(|_| STORAGE)?
        .take(16_777_273)
        .read_to_end(&mut buf)
        .map_err(|_| STORAGE)?;
    Ok(buf)
}

fn staged(
    path: &Path,
    purpose: Purpose,
    password: &str,
    body: &Body,
) -> Result<(NamedTempFile, Vec<u8>)> {
    let plain = Zeroizing::new(serde_json::to_vec(body).map_err(|_| STORAGE)?);
    let encoded = seal(purpose, password.to_owned(), &plain).map_err(|_| STORAGE)?;
    let mut tmp = NamedTempFile::new_in(path.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
    tmp.write_all(&encoded).map_err(|_| STORAGE)?;
    tmp.as_file().sync_all().map_err(|_| STORAGE)?;
    tmp.rewind().map_err(|_| STORAGE)?;
    let check = open(purpose, password.to_owned(), &mut tmp).map_err(|_| STORAGE)?;
    if check.as_bytes() != plain.as_slice() {
        return Err(STORAGE);
    }
    Ok((tmp, encoded))
}

fn create_only(file: NamedTempFile, path: &Path) -> Result<()> {
    file.persist_noclobber(path).map(drop).map_err(|err| {
        if err.error.kind() == std::io::ErrorKind::AlreadyExists {
            "already_exists"
        } else {
            STORAGE
        }
    })
}

impl Store {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            active: Mutex::new(true),
            session: Mutex::new(None),
        }
    }
    pub fn relock(&self) -> Self {
        self.close();
        Self::new(self.path.clone())
    }
    pub fn close(&self) {
        if let Ok(mut active) = self.active.lock() {
            *active = false;
        }
        if let Ok(mut session) = self.session.try_lock() {
            *session = None;
        }
    }
    fn guard(&self) -> Result<MutexGuard<'_, bool>> {
        let active = self.active.lock().map_err(|_| LOCKED)?;
        if !*active {
            return Err(LOCKED);
        }
        Ok(active)
    }
    fn writer(&self) -> Result<File> {
        fs::create_dir_all(self.path.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
        let mut options = OpenOptions::new();
        options.create(true).write(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        options
            .open(self.path.with_extension("lock"))
            .map_err(|_| "busy")
    }
    fn commit(&self, session: &mut Session, body: &Body) -> Result<()> {
        let (tmp, revision) = staged(&self.path, Purpose::Vault, &session.password, body)?;
        if bytes(&self.path)? != session.revision {
            return Err("busy");
        }
        let _active = self.guard()?;
        tmp.persist(&self.path).map_err(|_| STORAGE)?;
        session.revision = revision;
        Ok(())
    }
    pub fn execute(
        &self,
        request: Request,
        choose: impl FnOnce(bool) -> Result<PathBuf>,
    ) -> Result<View> {
        let mut slot = self.session.try_lock().map_err(|_| "busy")?;
        drop(self.guard()?);
        match request {
            Request::Status => (),
            Request::Lock => *slot = None,
            Request::Create(password, confirmation) => {
                if slot.is_some() {
                    return Err("already_exists");
                }
                let password = confirmed(password, confirmation)?;
                let writer = self.writer()?;
                let body = Body::default();
                let (file, revision) = staged(&self.path, Purpose::Vault, &password, &body)?;
                let _active = self.guard()?;
                create_only(file, &self.path)?;
                *slot = Some(Session {
                    password,
                    body,
                    revision,
                    _writer: writer,
                });
            }
            Request::Unlock(password) => {
                if slot.is_some() {
                    return Err("busy");
                }
                let writer = self.writer()?;
                let revision = bytes(&self.path)?;
                let data = open(Purpose::Vault, password.to_string(), &revision[..])
                    .map_err(|_| INVALID)?;
                let body = decode(data.as_bytes())?;
                let _active = self.guard()?;
                *slot = Some(Session {
                    password,
                    body,
                    revision,
                    _writer: writer,
                });
            }
            Request::Add(title, start_at) => {
                let s = slot.as_mut().ok_or(LOCKED)?;
                if !valid(&title, &start_at) || s.body.schedules.len() >= MAX_ITEMS {
                    return Err(INPUT);
                }
                let mut body = std::mem::take(&mut s.body);
                body.schedules.push(Entry {
                    id: Uuid::new_v4().to_string(),
                    title,
                    start_at,
                    time_zone: "Asia/Seoul".into(),
                    repeat: "none".into(),
                    remind_minutes: [],
                });
                let result = self.commit(s, &body);
                if result.is_err() {
                    body.schedules.pop();
                }
                s.body = body;
                result?;
            }
            Request::Export(password, confirmation) => {
                let s = slot.as_ref().ok_or(LOCKED)?;
                let password = confirmed(password, confirmation)?;
                let path = choose(true)?;
                drop(self.guard()?);
                let (file, _) = staged(&path, Purpose::Backup, &password, &s.body)?;
                let _active = self.guard()?;
                create_only(file, &path)?;
            }
            Request::Import(password) => {
                let s = slot.as_mut().ok_or(LOCKED)?;
                if !s.body.schedules.is_empty() {
                    return Err("already_exists");
                }
                let path = choose(false)?;
                drop(self.guard()?);
                let file = File::open(path).map_err(|_| STORAGE)?;
                let data =
                    open(Purpose::Backup, password.to_string(), file).map_err(|_| INVALID)?;
                let body = decode(data.as_bytes())?;
                self.commit(s, &body)?;
                s.body = body;
            }
        }
        let _active = self.guard()?;
        if let Some(s) = slot.as_ref() {
            let mut items = s
                .body
                .schedules
                .iter()
                .map(|row| Item {
                    id: row.id.clone(),
                    title: row.title.clone(),
                    start_at: row.start_at.clone(),
                })
                .collect::<Vec<_>>();
            items.sort_by(|a, b| a.start_at.cmp(&b.start_at).then(a.id.cmp(&b.id)));
            Ok(View {
                state: "unlocked",
                items,
            })
        } else {
            let state = if self.path.try_exists().map_err(|_| STORAGE)? {
                "locked"
            } else {
                "empty"
            };
            Ok(View {
                state,
                items: vec![],
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Request::*;

    const START: &str = "2026-12-18T14:30:00+09:00";

    fn secret(value: &str) -> Password {
        Password::new(value.to_owned())
    }

    #[test]
    fn validate_input_and_refuse_unrepresentable_data() {
        assert!(valid("연습", START));
        assert!(!valid(" ", START));
        assert!(!valid("연습", "2025-02-29T14:30:00+09:00"));
        assert!(!valid("연습", "2026-12-18T14:30:00+08:00"));
        assert!(decode(
            br#"{"schedules":[],"occurrences":[],"notifications":[],"key":"forbidden"}"#
        )
        .is_err());
        assert!(decode(br#"{"schedules":[],"occurrences":[null],"notifications":[]}"#).is_err());
    }

    #[test]
    fn vault_restart_and_backup_to_clean_profile() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("a.vault");
        let target = dir.path().join("b.vault");
        let backup = dir.path().join("backup.andomi");
        let choose = |_| Ok(backup.clone());
        let a = Store::new(original.clone());
        assert_eq!(a.execute(Status, choose).unwrap().state, "empty");
        a.execute(Create(secret("a"), secret("a")), choose).unwrap();
        a.execute(Add("모의 회의".into(), START.into()), choose)
            .unwrap();
        let content = fs::read(&original).unwrap();
        assert!(!content
            .windows("모의 회의".len())
            .any(|s| s == "모의 회의".as_bytes()));
        let locked = a.execute(Lock, choose).unwrap();
        assert_eq!(locked.state, "locked");
        assert!(locked.items.is_empty());
        assert_eq!(
            a.execute(Unlock(secret("wrong")), choose).err(),
            Some(INVALID)
        );
        a.close();
        assert_eq!(a.execute(Status, choose).err(), Some(LOCKED));

        let reopened = Store::new(original);
        let view = reopened.execute(Unlock(secret("a")), choose).unwrap();
        assert_eq!(view.items[0].title, "모의 회의");
        let export = || Export(secret("export"), secret("export"));
        assert_eq!(
            reopened.execute(export(), |_| Err("cancelled")).err(),
            Some("cancelled")
        );
        reopened.execute(export(), choose).unwrap();
        let saved = fs::read(&backup).unwrap();
        assert_eq!(
            reopened.execute(export(), choose).err(),
            Some("already_exists")
        );
        let b = Store::new(target.clone());
        b.execute(Create(secret("b"), secret("b")), choose).unwrap();
        let empty = fs::read(&target).unwrap();
        assert_eq!(b.execute(Import(secret("a")), choose).err(), Some(INVALID));
        assert_eq!(fs::read(&target).unwrap(), empty);
        let restored = b.execute(Import(secret("export")), choose).unwrap();
        assert_eq!(restored.items[0].id, view.items[0].id);
        assert_eq!(
            b.execute(Import(secret("export")), choose).err(),
            Some("already_exists")
        );
        b.execute(Lock, choose).unwrap();
        let final_view = b.execute(Unlock(secret("b")), choose).unwrap();
        assert_eq!(final_view.items[0].start_at, START);
        assert_eq!(fs::read(&backup).unwrap(), saved);

        let fresh = b.relock();
        assert_eq!(b.execute(Status, choose).err(), Some(LOCKED));
        let locked = fresh.execute(Status, choose).unwrap();
        assert_eq!(locked.state, "locked");
        assert!(locked.items.is_empty());
        assert_eq!(
            fresh
                .execute(Add("late".into(), START.into()), choose)
                .err(),
            Some(LOCKED)
        );
    }
}
