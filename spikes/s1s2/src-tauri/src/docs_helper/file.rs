//! File dialogs and path checks (docs/design/rhwp-migration.md §5). The
//! original is read once and never written; results go through a temporary
//! file in the target folder.
use super::Result;
use andomi_hwpdoc::{Format, MAX_BYTES};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

/// File name part for a save dialog: no characters Windows refuses, 50 at most.
pub fn sanitize(name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(50)
        .collect();
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() {
        "공문서".into()
    } else {
        name.into()
    }
}

/// Appends `.ext` unless the path already ends with it (any case).
pub fn with_ext(path: PathBuf, format: Format) -> PathBuf {
    let ext = format.as_str();
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        return path;
    }
    let mut s = path.into_os_string();
    s.push(".");
    s.push(ext);
    s.into()
}

fn resolve(p: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(p).ok().or_else(|| {
        Some(
            std::fs::canonicalize(p.parent()?)
                .ok()?
                .join(p.file_name()?),
        )
    })
}

/// Whether `target` names the opened original (also when not saved yet).
pub fn same_file(original: &Path, target: &Path) -> bool {
    match (resolve(original), resolve(target)) {
        #[cfg(windows)]
        (Some(a), Some(b)) => {
            a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        }
        #[cfg(not(windows))]
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    if !matches!(ext.as_deref(), Some("hwp" | "hwpx")) {
        return Err("invalid_file");
    }
    let info = path.symlink_metadata().map_err(|_| "invalid_file")?;
    if !info.is_file() {
        return Err("invalid_file");
    }
    if info.len() > MAX_BYTES as u64 {
        return Err("too_large");
    }
    std::fs::read(path).map_err(|_| "invalid_file")
}

pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or("save_failed")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "save_failed")?;
    tmp.write_all(bytes).map_err(|_| "save_failed")?;
    tmp.as_file().sync_all().map_err(|_| "save_failed")?;
    tmp.persist(path).map_err(|_| "save_failed")?;
    Ok(())
}

#[cfg(windows)]
pub fn pick_open(win: &tauri::WebviewWindow) -> Result<PathBuf> {
    rfd::FileDialog::new()
        .set_parent(win)
        .add_filter("한글 문서(*.hwp, *.hwpx)", &["hwp", "hwpx"])
        .pick_file()
        .ok_or("cancelled")
}

#[cfg(windows)]
pub fn pick_save(
    win: &tauri::WebviewWindow,
    dir: Option<&Path>,
    file_name: &str,
    format: Format,
) -> Result<PathBuf> {
    let ext = format.as_str();
    let mut dialog = rfd::FileDialog::new()
        .set_parent(win)
        .add_filter(format!("한글 문서(*.{ext})"), &[ext])
        .set_file_name(file_name);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file().ok_or("cancelled")
}

#[cfg(not(windows))]
pub fn pick_open(_: &tauri::WebviewWindow) -> Result<PathBuf> {
    Err("save_failed")
}

#[cfg(not(windows))]
pub fn pick_save(
    _: &tauri::WebviewWindow,
    _: Option<&Path>,
    _: &str,
    _: Format,
) -> Result<PathBuf> {
    Err("save_failed")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_extensions() {
        assert_eq!(
            sanitize(r#" 2027<계획>: "안"/b\c|d?*. "#),
            "2027_계획__ _안__b_c_d__"
        );
        assert_eq!(sanitize("..."), "공문서");
        assert_eq!(sanitize(&"가".repeat(80)).chars().count(), 50);
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(with_ext(p("a"), Format::Hwpx), p("a.hwpx"));
        assert_eq!(with_ext(p("a.HWPX"), Format::Hwpx), p("a.HWPX"));
        assert_eq!(with_ext(p("a.hwp"), Format::Hwpx), p("a.hwp.hwpx"));
    }
    #[test]
    fn same_file_sees_through_paths_not_yet_saved() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("원본.hwpx");
        std::fs::write(&original, b"x").unwrap();
        assert!(same_file(
            &original,
            &dir.path().join(".").join("원본.hwpx")
        ));
        assert!(!same_file(&original, &dir.path().join("원본_서식.hwpx")));
        #[cfg(windows)]
        assert!(same_file(&original, &dir.path().join("원본.HWPX")));
        write(&dir.path().join("새.hwpx"), b"y").unwrap();
        assert_eq!(read(&dir.path().join("새.hwpx")).unwrap(), b"y");
        assert_eq!(read(&dir.path().join("x.txt")), Err("invalid_file"));
    }
}
