//! Single-profile test vault. Only the IPC worker thread performs I/O and Argon2.
use andomi_vault::{open, seal, Purpose};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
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
    #[serde(default)]
    completed: bool,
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
    completed: bool,
    id: String,
    title: String,
    start_at: String,
}

#[derive(Serialize)]
pub struct View {
    state: &'static str,
    items: Vec<Item>,
}

impl View {
    /// A locked view has no schedule data. Only an unlocked view can cancel
    /// reminders, including when the last schedule has been completed.
    pub fn refresh_reminders(&self, queue: &mut Vec<crate::assist::Upcoming>) {
        if let Some(items) = self.upcoming() {
            *queue = items;
        }
    }

    fn upcoming(&self) -> Option<Vec<crate::assist::Upcoming>> {
        (self.state == "unlocked").then(|| {
            self.items
                .iter()
                .filter(|item| !item.completed)
                .filter_map(|item| {
                    crate::assist::Upcoming::new(&item.id, &item.title, &item.start_at)
                })
                .collect()
        })
    }

    /// The calendar never shows the bubble's `empty`/`locked` setup states.
    pub fn unlocked(self) -> Result<Self> {
        if self.state == "unlocked" {
            Ok(self)
        } else {
            Err(LOCKED)
        }
    }
}

/// Both windows share one store. A flag covers both the construction and the
/// lifetime of its window and is cleared only by that window's `Destroyed`
/// event or by a failed construction, so a dying window can never release a
/// newer one. The store is a separate slot: revocation replaces or removes it
/// while the flags stay, and callers detect this with `check` (pointer identity).
#[derive(Default)]
pub struct Windows {
    store: Option<Arc<Store>>,
    trial: bool,
    calendar: bool,
}

impl Windows {
    /// Reserves the bubble. Reopening it while the calendar keeps the session
    /// reuses the existing store. Returns the store the new window belongs to.
    pub fn open_trial(&mut self, path: PathBuf) -> Option<Arc<Store>> {
        if self.trial {
            return None;
        }
        let store = self
            .store
            .get_or_insert_with(|| Arc::new(Store::new(path)))
            .clone();
        self.trial = true;
        Some(store)
    }

    pub fn current(&self) -> Result<Arc<Store>> {
        self.store.clone().ok_or(LOCKED)
    }

    /// Fails once the session `store` belonged to was revoked or disposed.
    pub fn check(&self, store: &Arc<Store>) -> Result<()> {
        if self.store.as_ref().is_some_and(|s| Arc::ptr_eq(s, store)) {
            Ok(())
        } else {
            Err(LOCKED)
        }
    }

    pub fn reserve_calendar(&mut self, store: &Arc<Store>) -> Result<()> {
        self.check(store)?;
        if !self.trial {
            return Err(LOCKED);
        }
        if self.calendar {
            return Err("busy");
        }
        store.require_unlocked()?;
        self.calendar = true;
        Ok(())
    }

    pub fn release(&mut self, label: &str) {
        match label {
            "trial" => self.trial = false,
            "calendar" => self.calendar = false,
            _ => return,
        }
        if !self.trial && !self.calendar {
            self.clear();
        }
    }

    pub fn clear(&mut self) {
        if let Some(store) = self.store.take() {
            store.close();
        }
    }

    pub fn lock_session(&mut self) {
        if let Some(store) = self.store.as_mut() {
            *store = Arc::new(store.relock());
        }
    }
}

pub enum Request {
    Status,
    Lock,
    Create(Password, Password),
    Unlock(Password),
    Add(String, String),
    Complete(String, bool),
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
    pub fn require_unlocked(&self) -> Result<()> {
        let session = self.session.try_lock().map_err(|_| "busy")?;
        drop(self.guard()?);
        if session.is_some() {
            Ok(())
        } else {
            Err(LOCKED)
        }
    }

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
            Request::Complete(id, completed) => {
                let s = slot.as_mut().ok_or(LOCKED)?;
                let index = s
                    .body
                    .schedules
                    .iter()
                    .position(|row| row.id == id)
                    .ok_or(INPUT)?;
                let mut body = std::mem::take(&mut s.body);
                let old = std::mem::replace(&mut body.schedules[index].completed, completed);
                let result = self.commit(s, &body);
                if result.is_err() {
                    body.schedules[index].completed = old;
                }
                s.body = body;
                result?;
            }
            Request::Add(title, start_at) => {
                let s = slot.as_mut().ok_or(LOCKED)?;
                if !valid(&title, &start_at) || s.body.schedules.len() >= MAX_ITEMS {
                    return Err(INPUT);
                }
                let mut body = std::mem::take(&mut s.body);
                body.schedules.push(Entry {
                    completed: false,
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
                    completed: row.completed,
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

    fn never(_: bool) -> Result<PathBuf> {
        Err("cancelled")
    }

    fn state(store: &Store) -> Result<&'static str> {
        store.execute(Status, never).map(|view| view.state)
    }

    #[test]
    fn calendar_input_contract() {
        assert!(valid(&"a".repeat(512), START));
        assert!(!valid(&"a".repeat(513), START));
        // Bytes, not characters: 170 Hangul syllables are 510 bytes, 171 are 513.
        assert!(valid(&"가".repeat(170), START));
        assert!(!valid(&"가".repeat(171), START));
        for blank in ["", " ", "\t\n", "\u{3000}"] {
            assert!(!valid(blank, START));
        }
        assert!(valid("<b>회의</b>", START));
        for bad in [
            "2026-12-18T14:30:01+09:00",
            "2026-12-18T14:30+09:00",
            "2026-12-18T05:30:00Z",
            "2026-12-18 14:30:00+09:00",
            "2026-13-01T14:30:00+09:00",
            "2026-12-18T24:00:00+09:00",
            "1969-12-31T23:59:00+09:00",
        ] {
            assert!(!valid("연습", bad), "{bad}");
        }
        assert!(valid("연습", "2028-02-29T00:00:00+09:00"));
    }

    #[test]
    fn first_schedule_survives_lock_for_reminders() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("v.vault"));
        store
            .execute(Create(secret("a"), secret("a")), never)
            .unwrap();
        let mut queue = Vec::new();
        store
            .execute(Add("비공개".into(), START.into()), never)
            .unwrap()
            .refresh_reminders(&mut queue);
        store
            .execute(Lock, never)
            .unwrap()
            .refresh_reminders(&mut queue);
        assert!(!format!("{queue:?}").contains("비공개"));
        let mut prefs = crate::prefs::Prefs::default();
        let now = START
            .parse::<jiff::Timestamp>()
            .unwrap()
            .checked_sub(jiff::SignedDuration::from_secs(600))
            .unwrap();
        let minutes = prefs.remind_minutes.unwrap();
        let due = crate::assist::due(now, &queue, minutes, &prefs.fired);
        assert_eq!(due[0].1, 10);
        prefs.mark_fired(due[0].0.key.clone());
        assert!(crate::assist::due(now, &queue, minutes, &prefs.fired).is_empty());
    }

    #[test]
    fn calendar_items_are_sorted_and_locked_views_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("v.vault"));
        let view = store.execute(Status, never).unwrap();
        assert_eq!(view.unlocked().err(), Some(LOCKED));
        store
            .execute(Create(secret("a"), secret("a")), never)
            .unwrap();
        let late = "2027-01-01T09:00:00+09:00";
        store
            .execute(Add("나중".into(), late.into()), never)
            .unwrap();
        let view = store
            .execute(Add("먼저".into(), START.into()), never)
            .unwrap()
            .unlocked()
            .unwrap();
        let order: Vec<_> = view.items.iter().map(|i| i.start_at.as_str()).collect();
        assert_eq!(order, [START, late]);
        assert_eq!(view.items[0].title, "먼저");
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["state"], "unlocked");
        assert_eq!(json["items"][0]["startAt"], START);
        assert_eq!(json["items"][0]["completed"], false);
        let id = view.items[0].id.clone();
        let done = store.execute(Complete(id.clone(), true), never).unwrap();
        assert_eq!(done.upcoming().unwrap().len(), 1);
        store.execute(Lock, never).unwrap();
        assert_eq!(
            store.execute(Complete(id.clone(), false), never).err(),
            Some(LOCKED)
        );
        assert!(store.execute(Unlock(secret("a")), never).unwrap().items[0].completed);
        assert_eq!(
            store
                .execute(Complete(id, false), never)
                .unwrap()
                .upcoming()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            store.execute(Add(" ".into(), START.into()), never).err(),
            Some(INPUT)
        );
        assert_eq!(store.execute(Status, never).unwrap().items.len(), 2);
        store.execute(Lock, never).unwrap();
        assert_eq!(
            store.execute(Status, never).unwrap().unlocked().err(),
            Some(LOCKED)
        );
    }

    #[test]
    fn closing_one_window_keeps_the_shared_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.vault");
        let mut windows = Windows::default();
        let store = windows.open_trial(path.clone()).unwrap();
        assert!(windows.open_trial(path.clone()).is_none());
        store
            .execute(Create(secret("a"), secret("a")), never)
            .unwrap();
        windows.reserve_calendar(&store).unwrap();
        assert_eq!(windows.reserve_calendar(&store).err(), Some("busy"));

        // Closing the bubble keeps the calendar's session, and reopening the
        // bubble reuses the store instead of replacing it.
        windows.release("trial");
        assert!(Arc::ptr_eq(&windows.current().unwrap(), &store));
        assert_eq!(state(&store), Ok("unlocked"));
        let again = windows.open_trial(path.clone()).unwrap();
        assert!(Arc::ptr_eq(&again, &store));

        // Closing the calendar keeps the bubble's session.
        windows.release("calendar");
        assert_eq!(state(&store), Ok("unlocked"));
        windows.release("unknown");
        assert_eq!(state(&store), Ok("unlocked"));

        // Both closed: the session is disposed.
        windows.release("trial");
        assert_eq!(windows.current().err(), Some(LOCKED));
        assert_eq!(windows.check(&store).err(), Some(LOCKED));
        assert_eq!(state(&store), Err(LOCKED));
        let fresh = windows.open_trial(path).unwrap();
        assert!(!Arc::ptr_eq(&fresh, &store));
        assert_eq!(state(&fresh), Ok("locked"));
    }

    #[test]
    fn calendar_reservation_rejects_locked_and_stale_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.vault");
        let mut windows = Windows::default();
        let orphan = Arc::new(Store::new(path.clone()));
        assert_eq!(windows.reserve_calendar(&orphan).err(), Some(LOCKED));
        let store = windows.open_trial(path.clone()).unwrap();
        assert_eq!(windows.reserve_calendar(&orphan).err(), Some(LOCKED));
        // Not yet created or unlocked.
        assert_eq!(windows.reserve_calendar(&store).err(), Some(LOCKED));
        store
            .execute(Create(secret("a"), secret("a")), never)
            .unwrap();
        windows.reserve_calendar(&store).unwrap();

        // Locking while the calendar is being created revokes its store.
        windows.lock_session();
        assert_eq!(windows.check(&store).err(), Some(LOCKED));
        assert_eq!(state(&store), Err(LOCKED));
        let fresh = windows.current().unwrap();
        assert_eq!(state(&fresh), Ok("locked"));
        // The failed construction releases its reservation; the bubble stays.
        windows.release("calendar");
        assert!(Arc::ptr_eq(&windows.current().unwrap(), &fresh));
        assert_eq!(windows.reserve_calendar(&store).err(), Some(LOCKED));
        assert_eq!(windows.reserve_calendar(&fresh).err(), Some(LOCKED));
        fresh.execute(Unlock(secret("a")), never).unwrap();
        windows.reserve_calendar(&fresh).unwrap();

        // Idle or quit disposes the session during creation; flags stay until
        // the windows are really destroyed.
        windows.clear();
        assert_eq!(windows.check(&fresh).err(), Some(LOCKED));
        assert_eq!(state(&fresh), Err(LOCKED));
        assert!(windows.open_trial(path.clone()).is_none());
        windows.release("calendar");
        windows.release("trial");
        let next = windows.open_trial(path).unwrap();
        assert_eq!(state(&next), Ok("locked"));
        next.execute(Unlock(secret("a")), never).unwrap();
        // The calendar always opens from the bubble.
        windows.release("trial");
        assert_eq!(windows.reserve_calendar(&next).err(), Some(LOCKED));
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
