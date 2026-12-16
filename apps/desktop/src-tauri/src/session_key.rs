//! Session-only EXAONE credential. Never derive Debug or Serialize here.
use std::sync::Mutex;

pub type Status = Result<&'static str, &'static str>;

struct Secret(Vec<u8>);

impl Drop for Secret {
    fn drop(&mut self) {
        // Best effort for the owned buffer. IPC and WebView copies are outside this type.
        self.0.fill(0);
        std::hint::black_box(&self.0);
    }
}

#[derive(Default)]
pub struct SessionKey(Mutex<Option<Secret>>);

impl SessionKey {
    pub fn status(&self) -> Status {
        let slot = self.0.lock().map_err(|_| "storage_error")?;
        Ok(if slot.is_some() { "session" } else { "none" })
    }

    pub fn save(&self, input: String) -> Status {
        let raw = Secret(input.into_bytes());
        let key = std::str::from_utf8(&raw.0)
            .map_err(|_| "invalid_key")?
            .trim();
        if !(1..=1024).contains(&key.len())
            || key == "PENDING_USER_INPUT"
            || !key.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err("invalid_key");
        }
        *self.0.lock().map_err(|_| "storage_error")? = Some(Secret(key.as_bytes().to_vec()));
        Ok("session")
    }

    pub fn delete(&self) -> Status {
        *self.0.lock().map_err(|_| "storage_error")? = None;
        Ok("none")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_lifecycle() {
        let keys = SessionKey::default();
        assert_eq!(keys.status(), Ok("none"));
        assert_eq!(keys.delete(), Ok("none"));
        assert_eq!(keys.save(" \t!\r\n".into()), Ok("session"));
        assert!(keys.0.lock().unwrap().as_ref().unwrap().0 == b"!");
        assert_eq!(keys.save("~".repeat(1024)), Ok("session"));
        assert!(keys.0.lock().unwrap().as_ref().unwrap().0 == vec![b'~'; 1024]);
        assert_eq!(keys.status(), Ok("session"));
        assert_eq!(keys.delete(), Ok("none"));
        assert_eq!(keys.status(), Ok("none"));
        assert_eq!(keys.save("fake".into()), Ok("session"));
        drop(keys);
        assert_eq!(SessionKey::default().status(), Ok("none"));
    }

    #[test]
    fn reject_invalid_replacement_and_keep_old_value() {
        let keys = SessionKey::default();
        keys.save("fake".into()).unwrap();
        for value in [
            "",
            " \t",
            " PENDING_USER_INPUT ",
            "a b",
            "a\nb",
            "키",
            "a\0",
            "\x7f",
            &"a".repeat(1025),
        ] {
            assert_eq!(keys.save(value.into()), Err("invalid_key"));
            assert!(keys.0.lock().unwrap().as_ref().unwrap().0 == b"fake");
        }
    }

    #[test]
    fn lock_failure_is_reported() {
        let keys = SessionKey::default();
        let _ = std::panic::catch_unwind(|| {
            let _guard = keys.0.lock().unwrap();
            panic!("poison test");
        });
        assert_eq!(keys.status(), Err("storage_error"));
        assert_eq!(keys.save("fake".into()), Err("storage_error"));
        assert_eq!(keys.delete(), Err("storage_error"));
    }
}
