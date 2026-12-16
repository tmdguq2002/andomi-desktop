//! Worker-side output contract. Processors write to an anonymous file, so even
//! a killed converter leaves no named partial output. The final bounded-buffer
//! copy and no-clobber publication are separate from the expensive conversion.
//! If killed during that last copy, a sibling .tmp may remain. Never sweep
//! user directories by name. A future supervisor must verify file ownership.
use andomi_api::{
    naming::{self, NamingError, OutputName},
    ErrorCode, FileKind, JobError, JobId, OnConflict, OutputFile, OutputRole,
};
use same_file::Handle;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::NamedTempFile;

fn failure(code: ErrorCode, message: &str) -> JobError {
    JobError {
        code,
        message: message.into(),
        retryable: false,
        detail: None,
        hint: None,
        input_path: None,
    }
}

fn output_error(err: io::Error) -> JobError {
    match err.kind() {
        io::ErrorKind::AlreadyExists => NamingError::AlreadyExists.into(),
        io::ErrorKind::StorageFull => failure(ErrorCode::OutputDiskFull, "저장 공간이 부족해요"),
        io::ErrorKind::Unsupported => failure(
            ErrorCode::OutputDenied,
            "덮어쓰기를 지원하지 않아요. 다른 이름으로 저장해 주세요",
        ),
        _ => failure(ErrorCode::OutputDenied, "결과 파일을 저장할 수 없어요"),
    }
}

fn checkpoint(cancel: &AtomicBool) -> Result<(), JobError> {
    if cancel.load(Ordering::Acquire) {
        return Err(failure(ErrorCode::Cancelled, "작업을 취소했어요"));
    }
    Ok(())
}

/// A stage owns only the file it created, never an existing sibling.
/// If its path was replaced or cannot be verified, leave that path alone.
struct Stage(Option<NamedTempFile>);

impl Stage {
    fn create(path: &Path, job: &JobId, number: u32) -> io::Result<Self> {
        let file = tempfile::Builder::new()
            .prefix(&naming::temp_file_name(job, number))
            .rand_bytes(0)
            .tempfile_in(path)?;
        Ok(Self(Some(file)))
    }

    fn verify(file: &NamedTempFile) -> io::Result<()> {
        if file.path().symlink_metadata()?.is_file()
            && Handle::from_file(file.as_file().try_clone()?)? == Handle::from_path(file.path())?
        {
            Ok(())
        } else {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }

    fn publish(&mut self, target: &Path) -> io::Result<()> {
        Self::verify(self.0.as_ref().unwrap())?;
        let file = self.0.take().unwrap();
        file.persist_noclobber(target).map(drop).map_err(|err| {
            self.0 = Some(err.file);
            err.error
        })
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(file) = &mut self.0 {
            if Self::verify(file).is_err() {
                file.disable_cleanup(true);
            }
        }
    }
}

/// The caller supplies all input paths and previously published outputs.
pub struct OutputPlan<'a> {
    pub dir: &'a Path,
    pub job: &'a JobId,
    pub number: u32,
    pub name: OutputName,
    pub policy: OnConflict,
    pub protected: &'a [PathBuf],
    pub kind: FileKind,
    pub role: OutputRole,
}

impl OutputPlan<'_> {
    /// Render exactly once. During long calculations the processor must also
    /// check the cancellation flag between pages. Do not retain file handles.
    pub fn write(
        self,
        cancel: &AtomicBool,
        render: impl FnOnce(&mut File) -> Result<(), JobError>,
    ) -> Result<OutputFile, JobError> {
        checkpoint(cancel)?;
        let dir = self.dir.to_str().ok_or(NamingError::InvalidPath)?;
        if !self.dir.is_absolute() {
            return Err(NamingError::InvalidPath.into());
        }
        #[cfg(windows)]
        let disk_dir = PathBuf::from(naming::to_fs_path(dir)?);
        #[cfg(not(windows))]
        let disk_dir = PathBuf::from(dir);
        let mut scratch = tempfile::tempfile_in(&disk_dir).map_err(output_error)?;
        render(&mut scratch)?;
        checkpoint(cancel)?;
        scratch.rewind().map_err(output_error)?;
        let mut stage = Stage::create(&disk_dir, self.job, self.number).map_err(output_error)?;
        let file = stage.0.as_mut().unwrap().as_file_mut();
        let mut buf = vec![0; 128 * 1024];
        loop {
            checkpoint(cancel)?;
            let n = scratch.read(&mut buf).map_err(output_error)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(output_error)?;
        }
        drop(scratch);
        file.sync_all().map_err(output_error)?;
        let size_bytes = file.metadata().map_err(output_error)?.len();
        self.commit(stage, cancel, size_bytes)
    }

    fn commit(
        self,
        mut stage: Stage,
        cancel: &AtomicBool,
        size_bytes: u64,
    ) -> Result<OutputFile, JobError> {
        // The shared naming API uses Windows paths even in Linux fixture tests.
        #[cfg(windows)]
        let dir = self.dir.to_str().ok_or(NamingError::InvalidPath)?;
        #[cfg(not(windows))]
        let dir = r"C:\fixture";
        let mut protected: Vec<String> = self
            .protected
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let mut policy = self.policy;
        loop {
            checkpoint(cancel)?;
            let resolved =
                naming::resolve_output_path(dir, &self.name, policy, &protected, |candidate| {
                    if cancel.load(Ordering::Acquire) {
                        return false;
                    }
                    // A preflight hint only. persist_noclobber decides races.
                    self.dir
                        .join(naming::file_name(candidate))
                        .symlink_metadata()
                        .is_ok()
                })?;
            let name = naming::file_name(&resolved).to_owned();
            let display = self.dir.join(&name);
            #[cfg(windows)]
            let target = PathBuf::from(naming::to_fs_path(&resolved)?);
            #[cfg(not(windows))]
            let target = display.clone();
            checkpoint(cancel)?;
            if policy == OnConflict::Overwrite {
                match target.symlink_metadata() {
                    Ok(m) if m.is_file() => {
                        // Even an unrelated target may be swapped after the ID
                        // check. No destructive overwrite until that is solved.
                        let mut alias = false;
                        for source in self.protected {
                            if same_file::is_same_file(source, &target).map_err(output_error)? {
                                alias = true;
                                break;
                            }
                        }
                        if !alias {
                            return Err(output_error(io::ErrorKind::Unsupported.into()));
                        }
                        policy = OnConflict::Rename;
                        protected.push(resolved);
                        continue;
                    }
                    Ok(_) => return Err(NamingError::AlreadyExists.into()),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    Err(e) => return Err(output_error(e)),
                }
            }
            checkpoint(cancel)?;
            match stage.publish(&target) {
                Ok(()) => {
                    return Ok(OutputFile {
                        path: display.to_string_lossy().into_owned(),
                        name,
                        kind: self.kind,
                        size_bytes,
                        role: self.role,
                    })
                }
                Err(e)
                    if e.kind() == io::ErrorKind::AlreadyExists && policy == OnConflict::Rename =>
                {
                    protected.push(resolved);
                }
                Err(e) => return Err(output_error(e)),
            }
        }
    }
}

fn sample<'a>(dir: &'a Path, job: &'a JobId) -> OutputPlan<'a> {
    OutputPlan {
        dir,
        job,
        number: 1,
        name: naming::pdf_split_page("보고서.pdf", 1, 10, None).unwrap(),
        policy: OnConflict::Rename,
        protected: &[],
        kind: FileKind::Pdf,
        role: OutputRole::Primary,
    }
}

pub fn selftest() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let job = JobId::try_from("00000000000000000000000000".to_owned()).unwrap();
    let original = dir.path().join("보고서_01.pdf");
    fs::write(&original, b"old")?;
    let out = sample(dir.path(), &job)
        .write(&AtomicBool::new(false), |file| {
            file.write_all(b"worker").map_err(output_error)
        })
        .map_err(|_| io::ErrorKind::InvalidData)?;
    if out.name != "보고서_01 (2).pdf"
        || fs::read(original)? != b"old"
        || fs::read(out.path)? != b"worker"
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn job() -> JobId {
        JobId::try_from("00000000000000000000000000".to_owned()).unwrap()
    }

    fn write_new(file: &mut File) -> Result<(), JobError> {
        file.write_all(b"new").map_err(output_error)
    }

    #[test]
    fn automatic_rename_uses_shared_hwp_fallback_and_renders_once() {
        let dir = tempfile::tempdir().unwrap();
        let job = job();
        let mut plan = sample(dir.path(), &job);
        plan.name = naming::hwp_to_pdf("업무.hwp", None).unwrap();
        let output = plan
            .write(&AtomicBool::new(false), |file| {
                write_new(file)?;
                for name in ["업무.pdf", "업무_변환.pdf", "업무_변환 (2).pdf"] {
                    fs::write(dir.path().join(name), b"old").unwrap();
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(output.name, "업무_변환 (3).pdf");
        assert_eq!(output.size_bytes, 3);
        assert_eq!(fs::read(output.path).unwrap(), b"new");
        assert_eq!(fs::read(dir.path().join("업무.pdf")).unwrap(), b"old");
        assert_eq!(dir.path().read_dir().unwrap().count(), 4);
        selftest().unwrap();
    }

    #[test]
    fn late_creation_is_not_clobbered_and_stage_is_reusable() {
        let dir = tempfile::tempdir().unwrap();
        let mut stage = Stage::create(dir.path(), &job(), 1).unwrap();
        write_new(stage.0.as_mut().unwrap().as_file_mut()).unwrap();
        let target = dir.path().join("보고서_01.pdf");
        fs::write(&target, b"old").unwrap();
        assert_eq!(
            stage.publish(&target).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        let out = sample(dir.path(), &job())
            .commit(stage, &AtomicBool::new(false), 3)
            .unwrap();
        assert_eq!(out.name, "보고서_01 (2).pdf");
        assert_eq!(fs::read(out.path).unwrap(), b"new");
        assert_eq!(fs::read(target).unwrap(), b"old");
    }

    #[test]
    fn fail_and_unavailable_overwrite_keep_existing_contents() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("보고서_01.pdf");
        fs::write(&target, b"old").unwrap();
        let job = job();
        for (policy, code) in [
            (OnConflict::Fail, ErrorCode::OutputExists),
            (OnConflict::Overwrite, ErrorCode::OutputDenied),
        ] {
            let mut plan = sample(dir.path(), &job);
            plan.policy = policy;
            let err = plan.write(&AtomicBool::new(false), write_new).unwrap_err();
            assert_eq!(err.code, code);
            assert!(!err.retryable);
            assert_eq!(fs::read(&target).unwrap(), b"old");
            assert_eq!(dir.path().read_dir().unwrap().count(), 1);
        }
    }

    #[test]
    fn hard_link_of_input_is_renamed_even_when_overwrite_requested() {
        let dir = tempfile::tempdir().unwrap();
        let job = job();
        let original = dir.path().join("input.pdf");
        let alias = dir.path().join("보고서_01.pdf");
        fs::write(&original, b"old").unwrap();
        fs::hard_link(&original, &alias).unwrap();
        let mut plan = sample(dir.path(), &job);
        plan.policy = OnConflict::Overwrite;
        plan.protected = std::slice::from_ref(&original);
        let output = plan.write(&AtomicBool::new(false), write_new).unwrap();
        assert_eq!(output.name, "보고서_01 (2).pdf");
        assert_eq!(fs::read(original).unwrap(), b"old");
        assert_eq!(fs::read(alias).unwrap(), b"old");
    }

    #[test]
    fn cancel_and_processor_failure_leave_no_files() {
        let dir = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let job = job();
        let error = sample(dir.path(), &job)
            .write(&cancel, |file| {
                write_new(file)?;
                Err(output_error(io::ErrorKind::StorageFull.into()))
            })
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::OutputDiskFull);
        let cancelled = sample(dir.path(), &job)
            .write(&cancel, |file| {
                write_new(file)?;
                cancel.store(true, Ordering::Release);
                Ok(())
            })
            .unwrap_err();
        assert_eq!(cancelled.code, ErrorCode::Cancelled);
        let stage = Stage::create(dir.path(), &job, 1).unwrap();
        assert_eq!(
            sample(dir.path(), &job)
                .commit(stage, &cancel, 0)
                .unwrap_err()
                .code,
            ErrorCode::Cancelled
        );
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn existing_or_substituted_temp_is_never_claimed() {
        let dir = tempfile::tempdir().unwrap();
        let job = job();
        let mut stage = Stage::create(dir.path(), &job, 1).unwrap();
        let temp = dir.path().join(naming::temp_file_name(&job, 1));
        fs::rename(&temp, dir.path().join("moved")).unwrap();
        fs::write(&temp, b"unrelated").unwrap();
        assert!(stage.publish(&dir.path().join("out")).is_err());
        drop(stage);
        assert!(sample(dir.path(), &job)
            .write(&AtomicBool::new(false), write_new)
            .is_err());
        assert_eq!(fs::read(temp).unwrap(), b"unrelated");
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    }

    #[test]
    fn killed_during_render_releases_scratch() {
        use std::io::{BufRead, BufReader};
        const ENV: &str = "ANDOMI_TEST_KILL_DURING_RENDER";
        if let Some(path) = std::env::var_os(ENV) {
            sample(Path::new(&path), &job())
                .write(&AtomicBool::new(false), |file| {
                    write_new(file)?;
                    println!("render-ready");
                    io::stdout().flush().unwrap();
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    panic!("parent failed to terminate the child")
                })
                .unwrap();
            panic!("render never exited");
        }
        let dir = tempfile::tempdir().unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--nocapture",
                "--exact",
                "output::tests::killed_during_render_releases_scratch",
            ])
            .env(ENV, dir.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let ready = BufReader::new(child.stdout.take().unwrap())
            .lines()
            .any(|line| line.unwrap().contains("render-ready"));
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());
        assert!(ready);
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
}
