//! Plain settings file next to the vault (`settings.json`). It never holds the
//! key, schedule titles or times: only the AI chat consent, the reminder lead
//! time and hashes of reminders that were already shown.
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
    pub remind_minutes: Option<u32>,
    /// `reminder_key` of reminders already shown, oldest first.
    pub fired: Vec<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            ai_consent: false,
            remind_minutes: Some(10),
            fired: Vec::new(),
        }
    }
}

impl Prefs {
    /// A missing or unreadable file yields the defaults (no consent, ten minutes).
    pub fn load(path: &Path) -> Self {
        let mut prefs: Prefs = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if prefs
            .remind_minutes
            .is_some_and(|m| !REMIND_CHOICES.contains(&m))
        {
            prefs.remind_minutes = None;
        }
        prefs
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
    path: Option<PathBuf>,
    data: Mutex<Prefs>,
}

impl Settings {
    pub fn open(path: Option<PathBuf>) -> Self {
        let data = path.as_deref().map(Prefs::load).unwrap_or_default();
        Self {
            path,
            data: Mutex::new(data),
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
        let mut data = self.data.lock().unwrap_or_else(|e| e.into_inner());
        change(&mut data);
        if let Some(path) = &self.path {
            let _ = data.save(path);
        }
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
        assert_eq!(Prefs::load(&path).remind_minutes, None);
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(Prefs::load(&path), Prefs::default());
        std::fs::write(&path, br#"{"aiConsent":true,"remindMinutes":7}"#).unwrap();
        let prefs = Prefs::load(&path);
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
