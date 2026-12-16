//! MOVE-02A v1 authenticated envelopes. Run these blocking calls off the UI thread.
//! The caller validates the schedule schema before sealing and after opening,
//! handles account/session locking and picks a private, trusted directory.
#![forbid(unsafe_code)]

use argon2::{Algorithm, Argon2, Block, Params, Version};
use chacha20poly1305::{aead::AeadInPlace, ChaCha20Poly1305, KeyInit};
use std::{
    io::{self, Read, Seek, Write},
    path::Path,
    sync::Mutex,
};
use zeroize::Zeroizing;

const HEADER: usize = 40;
const TAG: usize = 16;
const MAX_BODY: usize = 16 * 1024 * 1024;
const MAX_FILE: usize = HEADER + MAX_BODY + TAG;
const MEMORY_KIB: usize = 65_536;
const MAGIC_VERSION: &[u8; 7] = b"ANDOMI\x01";
static KDF_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Purpose {
    Vault = 1,
    Backup = 2,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidEnvelope,
    InvalidInput,
    LimitExceeded,
    StorageError,
    AlreadyExists,
}

type Result<T> = std::result::Result<T, Error>;

/// Intentionally does not implement Debug, Clone, Serialize or Display.
pub struct Plaintext(Zeroizing<Vec<u8>>);

impl Plaintext {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

fn valid_password(password: &str) -> bool {
    (1..=1024).contains(&password.len()) && !password.trim().is_empty()
}

fn cipher(password: Zeroizing<String>, salt: &[u8]) -> Result<ChaCha20Poly1305> {
    let _guard = KDF_LOCK.lock().map_err(|_| Error::StorageError)?;
    let params = Params::new(MEMORY_KIB as u32, 3, 1, Some(32)).map_err(|_| Error::StorageError)?;
    let mut key = Zeroizing::new([0u8; 32]);
    let mut blocks = Zeroizing::new(vec![Block::default(); MEMORY_KIB]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(password.as_bytes(), salt, &mut *key, &mut *blocks)
        .map_err(|_| Error::StorageError)?;
    drop(password);
    Ok(ChaCha20Poly1305::new((&*key).into()))
}

/// Fresh salt and nonce on every write, even for the same vault.
pub fn seal(purpose: Purpose, password: String, body: &[u8]) -> Result<Vec<u8>> {
    let password = Zeroizing::new(password);
    if !valid_password(&password) || body.is_empty() {
        return Err(Error::InvalidInput);
    }
    if body.len() > MAX_BODY {
        return Err(Error::LimitExceeded);
    }
    let mut header = [0u8; HEADER];
    header[..7].copy_from_slice(MAGIC_VERSION);
    header[7] = purpose as u8;
    getrandom::fill(&mut header[8..36]).map_err(|_| Error::StorageError)?;
    header[36..].copy_from_slice(&(body.len() as u32).to_le_bytes());
    let cipher = cipher(password, &header[8..24])?;
    let mut data = Zeroizing::new(body.to_vec());
    let tag = cipher
        .encrypt_in_place_detached((&header[24..36]).into(), &header, &mut data)
        .map_err(|_| Error::StorageError)?;
    let mut encoded = Vec::with_capacity(HEADER + body.len() + TAG);
    encoded.extend_from_slice(&header);
    encoded.extend_from_slice(&data);
    encoded.extend_from_slice(&tag);
    Ok(encoded)
}

/// Reads at most MAX_FILE + 1 bytes. Reject framing errors before running Argon2.
pub fn open(purpose: Purpose, password: String, source: impl Read) -> Result<Plaintext> {
    let password = Zeroizing::new(password);
    let mut file = Vec::new();
    source
        .take((MAX_FILE + 1) as u64)
        .read_to_end(&mut file)
        .map_err(|_| Error::StorageError)?;
    if !(HEADER + 1 + TAG..=MAX_FILE).contains(&file.len())
        || &file[..7] != MAGIC_VERSION
        || file[7] != purpose as u8
        || !valid_password(&password)
    {
        return Err(Error::InvalidEnvelope);
    }
    let (header, payload) = file.split_at(HEADER);
    let n = payload.len() - TAG;
    if header[36..] != (n as u32).to_le_bytes() {
        return Err(Error::InvalidEnvelope);
    }
    let cipher = cipher(password, &header[8..24])?;
    let mut data = Zeroizing::new(payload[..n].to_vec());
    cipher
        .decrypt_in_place_detached(
            (&header[24..36]).into(),
            header,
            &mut data,
            (&payload[n..]).into(),
        )
        .map_err(|_| Error::InvalidEnvelope)?;
    Ok(Plaintext(data))
}

/// Create a new portable backup. Only ciphertext reaches disk. Read it back
/// through the same handle before publication and never replace an existing entry.
pub fn export_new(path: &Path, password: String, body: &[u8]) -> Result<()> {
    let encoded = seal(Purpose::Backup, password, body)?;
    let dir = path.parent().ok_or(Error::InvalidInput)?;
    let mut staging = tempfile::NamedTempFile::new_in(dir).map_err(|_| Error::StorageError)?;
    let file = staging.as_file_mut();
    file.write_all(&encoded).map_err(|_| Error::StorageError)?;
    file.sync_all().map_err(|_| Error::StorageError)?;
    file.rewind().map_err(|_| Error::StorageError)?;
    let mut actual = Vec::new();
    file.take((encoded.len() + 1) as u64)
        .read_to_end(&mut actual)
        .map_err(|_| Error::StorageError)?;
    if actual != encoded {
        return Err(Error::StorageError);
    }
    staging
        .persist_noclobber(path)
        .map_err(|failure| match failure.error.kind() {
            io::ErrorKind::AlreadyExists => Error::AlreadyExists,
            _ => Error::StorageError,
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Purpose::{Backup, Vault};

    const PASSWORD: &str = "Andomi-test-2026!";
    const BODY: &[u8] = br#"{"schedules":[],"occurrences":[],"notifications":[]}"#;

    // docs/move-format.md §5. libargon2 + libsodium, independent of RustCrypto.
    fn reference() -> Vec<u8> {
        let hex = concat!(
            "414e444f4d490102000102030405060708090a0b0c0d0e0f101112131415161718191a1b34000000",
            "e2fb4eb792df62cca98dd26e29b2317e0925b0516adb61b8ea6cca92f3f64fa7",
            "9e978cc8c141fa27b17b244f9ce803529665a8d36374cd77ede1f61269b6888b8ead5425"
        );
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn reject(purpose: Purpose, password: &str, bytes: &[u8]) {
        assert!(matches!(
            open(purpose, password.into(), bytes),
            Err(Error::InvalidEnvelope)
        ));
    }

    #[test]
    fn reference_and_authentication() {
        let bytes = reference();
        assert_eq!(
            open(Backup, PASSWORD.into(), bytes.as_slice())
                .unwrap()
                .as_bytes(),
            BODY
        );
        reject(Backup, &format!("{PASSWORD} "), &bytes);
        reject(Vault, PASSWORD, &bytes);
        let mut changed = bytes.clone();
        changed[7] = Vault as u8;
        reject(Vault, PASSWORD, &changed);
        for index in [HEADER, bytes.len() - 1] {
            let mut changed = bytes.clone();
            changed[index] ^= 1;
            reject(Backup, PASSWORD, &changed);
        }
    }

    #[test]
    fn framing_and_read_limit() {
        let mut bytes = reference();
        for n in [0, 1, HEADER, HEADER + TAG, bytes.len() - 1] {
            reject(Backup, PASSWORD, &bytes[..n]);
        }
        for index in [0, 6] {
            let mut changed = bytes.clone();
            changed[index] ^= 1;
            reject(Backup, PASSWORD, &changed);
        }
        bytes.push(0);
        reject(Backup, PASSWORD, &bytes);
        bytes.pop();
        bytes[36..40].fill(255);
        reject(Backup, PASSWORD, &bytes);
        let mut source = io::repeat(0).take((MAX_FILE + 10) as u64);
        assert!(matches!(
            open(Backup, PASSWORD.into(), &mut source),
            Err(Error::InvalidEnvelope)
        ));
        assert_eq!(source.limit(), 9);
    }

    #[test]
    fn input_bounds() {
        for bad in ["", "　 ", &"가".repeat(342)] {
            assert_eq!(seal(Backup, bad.into(), BODY), Err(Error::InvalidInput));
        }
        assert!(valid_password(&"a".repeat(1024)));
        assert_eq!(seal(Vault, PASSWORD.into(), &[]), Err(Error::InvalidInput));
        assert_eq!(
            seal(Vault, PASSWORD.into(), &vec![0; MAX_BODY + 1]),
            Err(Error::LimitExceeded)
        );
    }

    #[test]
    fn fresh_randomness_and_vault_round_trip() {
        let pass = "  모의 비밀번호  ";
        let first = seal(Vault, pass.into(), BODY).unwrap();
        let next = seal(Vault, pass.into(), BODY).unwrap();
        assert_ne!(first[8..24], next[8..24]);
        assert_ne!(first[24..36], next[24..36]);
        assert_eq!(
            open(Vault, pass.into(), first.as_slice())
                .unwrap()
                .as_bytes(),
            BODY
        );
        reject(Backup, pass, &next);
    }

    #[test]
    fn portable_backup_refuses_existing_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("예시.andomi");
        export_new(&path, PASSWORD.into(), BODY).unwrap();
        let encoded = std::fs::read(&path).unwrap();
        assert!(!encoded.windows(BODY.len()).any(|window| window == BODY));
        assert_eq!(
            open(Backup, PASSWORD.into(), encoded.as_slice())
                .unwrap()
                .as_bytes(),
            BODY
        );
        assert_eq!(
            export_new(&path, PASSWORD.into(), BODY),
            Err(Error::AlreadyExists)
        );
        assert_eq!(std::fs::read(path).unwrap(), encoded);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
