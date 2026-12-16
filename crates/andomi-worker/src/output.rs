//! Staging primitives for processors. A conflict returns the staged file to
//! the caller so it can choose another name without repeating the conversion.
use andomi_api::{naming, JobId, OnConflict};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::NamedTempFile;

struct Staged(NamedTempFile);

impl Staged {
    fn new(dir: &Path, job: &JobId, number: u32) -> io::Result<Self> {
        tempfile::Builder::new()
            .prefix(&naming::temp_file_name(job, number))
            .rand_bytes(0)
            .tempfile_in(dir)
            .map(Self)
    }

    fn publish(
        self,
        target: &Path,
        policy: OnConflict,
        protected: &[&Path],
        cancel: &AtomicBool,
    ) -> Result<(), (Self, io::Error)> {
        if let Err(e) = self.0.as_file().sync_all() {
            return Err((self, e));
        }
        if self.0.path().parent() != target.parent() {
            return Err((self, io::Error::from(io::ErrorKind::InvalidInput)));
        }
        // Development selftest only. Another process may swap the target after
        // the file ID check. Until write protection spans publication, only
        // no-clobber is allowed. Report protected aliases as conflicts.
        if policy == OnConflict::Overwrite {
            match target.symlink_metadata() {
                Ok(m) if m.is_file() => {
                    let tmp = self.0.path().to_owned();
                    for source in protected.iter().copied().chain([tmp.as_path()]) {
                        match same_file::is_same_file(source, target) {
                            Ok(false) => (),
                            Ok(true) => {
                                return Err((self, io::Error::from(io::ErrorKind::AlreadyExists)))
                            }
                            Err(e) => return Err((self, e)),
                        }
                    }
                    return Err((self, io::Error::from(io::ErrorKind::Unsupported)));
                }
                Ok(_) => return Err((self, io::Error::from(io::ErrorKind::AlreadyExists))),
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err((self, e)),
            }
        }
        if cancel.load(Ordering::Acquire) {
            return Err((self, io::Error::from(io::ErrorKind::Interrupted)));
        }
        let result = self.0.persist_noclobber(target);
        result.map(drop).map_err(|e| (Self(e.file), e.error))
    }
}

pub fn selftest() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let job = JobId::try_from("00000000000000000000000000".to_owned()).unwrap();
    let mut staged = Staged::new(dir.path(), &job, 0)?;
    staged.0.write_all(b"worker")?;
    let output = dir.path().join("result");
    staged
        .publish(&output, OnConflict::Rename, &[], &AtomicBool::new(false))
        .map_err(|(_, e)| e)?;
    if std::fs::read(output)? != b"worker" {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn stage(dir: &Path) -> Staged {
        let job = JobId::try_from("00000000000000000000000000".to_owned()).unwrap();
        let mut staged = Staged::new(dir, &job, 1).unwrap();
        staged.0.write_all(b"new").unwrap();
        staged
    }
    #[test]
    fn concurrent_creation_does_not_clobber() {
        for policy in [OnConflict::Rename, OnConflict::Fail] {
            let dir = tempfile::tempdir().unwrap();
            let staged = stage(dir.path());
            let wanted = dir.path().join("out.pdf");
            fs::write(&wanted, b"old").unwrap();
            let cancel = AtomicBool::new(false);
            let (staged, e) = staged.publish(&wanted, policy, &[], &cancel).unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(fs::read(&wanted).unwrap(), b"old");
            if policy == OnConflict::Rename {
                let next = dir.path().join("out (2).pdf");
                staged
                    .publish(&next, policy, &[], &cancel)
                    .map_err(|(_, e)| e)
                    .unwrap();
                assert_eq!(fs::read(next).unwrap(), b"new");
            }
        }
    }
    #[test]
    fn unrelated_overwrite_is_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let wanted = dir.path().join("other");
        fs::write(&wanted, b"old").unwrap();
        let (_, e) = stage(dir.path())
            .publish(&wanted, OnConflict::Overwrite, &[], &AtomicBool::new(false))
            .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Unsupported);
        assert_eq!(fs::read(wanted).unwrap(), b"old");
    }
    #[test]
    fn hard_link_and_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let alias = dir.path().join("alias");
        fs::write(&source, b"old").unwrap();
        fs::hard_link(&source, &alias).unwrap();
        let staged = stage(dir.path());
        let tmp = staged.0.path().to_owned();
        let (staged, e) = staged
            .publish(
                &alias,
                OnConflict::Overwrite,
                &[&source],
                &AtomicBool::new(false),
            )
            .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(alias).unwrap(), b"old");
        let target = dir.path().join("target");
        let (staged, e) = staged
            .publish(&target, OnConflict::Rename, &[], &AtomicBool::new(true))
            .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Interrupted);
        drop(staged);
        assert!(!tmp.exists());
        assert!(!target.exists());
    }
}
