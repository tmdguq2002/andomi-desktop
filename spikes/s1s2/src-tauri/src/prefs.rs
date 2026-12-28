//! Plain settings next to the vault. Only epoch seconds leave the schedule.
use crate::trial_ai::Provider;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Minutes before the start; `None` sends no reminders.
pub const REMIND_CHOICES: [u32; 6] = [0, 5, 10, 15, 30, 60];
const MAX_FIRED: usize = 500;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    pub ai_consent: bool,
    pub ai_consent_provider: Option<Provider>,
    pub remind_minutes: Option<u32>,
    pub reminder_chosen: bool,
    pub reminder_starts: Vec<i64>,
    /// `reminder_key` of reminders already shown, oldest first.
    pub fired: Vec<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            ai_consent: false,
            ai_consent_provider: None,
            remind_minutes: Some(10),
            reminder_chosen: false,
            reminder_starts: Vec::new(),
            fired: Vec::new(),
        }
    }
}

impl Prefs {
    pub fn set_ai_consent(&mut self, provider: Option<Provider>) {
        self.ai_consent = provider.is_some();
        self.ai_consent_provider = provider;
    }

    pub fn allows(&self, provider: Provider, saved: Provider) -> bool {
        // Older versions asked for consent to the saved credential's destination.
        self.ai_consent && self.ai_consent_provider.unwrap_or(saved) == provider
    }

    fn load(path: &Path) -> Result<Self, &'static str> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err("알림 설정 읽기 실패"),
        };
        let mut prefs: Prefs = serde_json::from_slice(&bytes).map_err(|_| "알림 설정 형식 오류")?;
        // Before the choice flag, null was also the automatic default.
        if prefs.remind_minutes.is_none() && !prefs.reminder_chosen && prefs.fired.is_empty() {
            prefs.remind_minutes = Some(10);
        }
        if prefs
            .remind_minutes
            .is_some_and(|m| !REMIND_CHOICES.contains(&m))
        {
            prefs.remind_minutes = None;
        }
        Ok(prefs)
    }

    pub fn save(&self, path: &Path) -> Result<(), &'static str> {
        let dir = path.parent().ok_or("storage_error")?;
        std::fs::create_dir_all(dir).map_err(|_| "storage_error")?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "storage_error")?;
        tmp.write_all(&serde_json::to_vec(self).map_err(|_| "storage_error")?)
            .map_err(|_| "storage_error")?;
        tmp.as_file().sync_all().map_err(|_| "storage_error")?;
        tmp.persist(path).map(drop).map_err(|_| "storage_error")
    }

    pub fn mark_fired(&mut self, key: String) {
        if !self.fired.contains(&key) {
            self.fired.push(key);
        }
        let extra = self.fired.len().saturating_sub(MAX_FIRED);
        self.fired.drain(..extra);
    }
}

/// Settings shared by the IPC commands and the reminder thread.
#[derive(Default)]
pub struct Settings {
    pub load_failure: Option<&'static str>,
    path: Option<PathBuf>,
    data: Mutex<Prefs>,
}

impl Settings {
    pub fn open(path: Option<PathBuf>) -> Self {
        let loaded = path
            .as_deref()
            .ok_or("알림 저장 위치 없음")
            .and_then(Prefs::load);
        Self {
            path,
            load_failure: loaded.as_ref().err().copied(),
            data: Mutex::new(loaded.unwrap_or_default()),
        }
    }

    pub fn get(&self) -> Prefs {
        self.data.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Applies `change` and writes the file. On a failed write the change is
    /// rolled back so memory and disk agree.
    pub fn update(&self, change: impl FnOnce(&mut Prefs)) -> Result<Prefs, &'static str> {
        let mut data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = data.clone();
        change(&mut next);
        if let Some(path) = &self.path {
            next.save(path)?;
        }
        *data = next.clone();
        Ok(next)
    }
    /// Like `update`, but memory keeps the change when the write fails, so a
    /// shown reminder is not shown again every few seconds.
    pub fn record(&self, change: impl FnOnce(&mut Prefs)) {
        let _ = self.record_checked(change);
    }
    pub fn record_checked(&self, change: impl FnOnce(&mut Prefs)) -> Result<(), &'static str> {
        let mut data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        change(&mut data);
        data.save(self.path.as_deref().ok_or("storage_error")?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_and_reminder_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let first = Settings::open(Some(path.clone()));
        assert_eq!(first.get(), Prefs::default());
        first
            .update(|p| {
                p.ai_consent = true;
                p.remind_minutes = Some(10);
            })
            .unwrap();
        let second = Settings::open(Some(path.clone()));
        assert!(second.get().ai_consent);
        assert_eq!(second.get().remind_minutes, Some(10));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.to_lowercase().contains("key\""));
    }

    #[test]
    fn broken_or_unknown_values_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, br#"{"remindMinutes":null}"#).unwrap();
        assert_eq!(Prefs::load(&path).unwrap().remind_minutes, Some(10));
        std::fs::write(&path, br#"{"remindMinutes":null,"fired":["previous"]}"#).unwrap();
        assert_eq!(Prefs::load(&path).unwrap().remind_minutes, None);
        let mut explicit = Prefs {
            remind_minutes: None,
            reminder_chosen: true,
            ..Prefs::default()
        };
        explicit.reminder_starts.push(1797652800);
        explicit.save(&path).unwrap();
        assert_eq!(Prefs::load(&path).unwrap(), explicit);
        std::fs::write(&path, b"{not json").unwrap();
        let broken = Settings::open(Some(path.clone()));
        assert!(broken.load_failure.is_some());
        assert_eq!(broken.get(), Prefs::default());
        std::fs::write(&path, br#"{"aiConsent":true,"remindMinutes":7}"#).unwrap();
        let prefs = Prefs::load(&path).unwrap();
        assert!(prefs.ai_consent);
        assert_eq!(prefs.remind_minutes, None);
    }

    #[test]
    fn failed_write_keeps_memory_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        // The parent is a file, so the write fails.
        let blocker = dir.path().join("file");
        std::fs::write(&blocker, b"x").unwrap();
        let settings = Settings::open(Some(blocker.join("settings.json")));
        assert!(settings.update(|p| p.ai_consent = true).is_err());
        assert!(!settings.get().ai_consent);
    }

    #[test]
    fn fired_list_is_bounded() {
        let mut prefs = Prefs::default();
        for i in 0..(MAX_FIRED + 20) {
            prefs.mark_fired(i.to_string());
        }
        assert_eq!(prefs.fired.len(), MAX_FIRED);
        assert_eq!(prefs.fired[0], "20");
        prefs.mark_fired("519".into());
        assert_eq!(prefs.fired.len(), MAX_FIRED);
    }
}
