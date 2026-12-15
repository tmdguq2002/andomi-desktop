//! Plain text log for the spike. Lives in Documents\AndomiSpike so the tester can find
//! it (Documents is not redirected by MSIX, unlike AppData).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Logger {
    file: Mutex<Option<File>>,
    pub path: Option<PathBuf>,
}

impl Logger {
    pub fn open(dir: Option<PathBuf>) -> Self {
        let path = dir.map(|d| d.join("spike-log.txt"));
        let file = path.as_ref().and_then(|p| {
            std::fs::create_dir_all(p.parent()?).ok()?;
            OpenOptions::new().create(true).append(true).open(p).ok()
        });
        Self {
            file: Mutex::new(file),
            path,
        }
    }

    pub fn line(&self, tag: &str, msg: impl AsRef<str>) {
        let ts = jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S%.3f %:z");
        let text = format!("{ts} [{tag}] {}\r\n", msg.as_ref());
        if cfg!(debug_assertions) {
            eprint!("{text}");
        }
        if let Ok(mut guard) = self.file.lock() {
            if let Some(f) = guard.as_mut() {
                let _ = f.write_all(text.as_bytes());
                let _ = f.flush();
            }
        }
    }
}
