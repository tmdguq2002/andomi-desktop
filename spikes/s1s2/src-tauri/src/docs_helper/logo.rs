//! The cover logo: `%LOCALAPPDATA%\kr.or.auc.andomi.spike-s1s2\docs-logo.png`
//! (moved from hwp_com.rs). The whole image is decoded once before use.
use andomi_docfmt::SizeHu;
use andomi_hwpdoc::Logo;
use std::{fs::Metadata, io::Cursor, path::PathBuf};

const MAX_BYTES: u64 = 2 * 1024 * 1024;

#[cfg(windows)]
fn reparse(m: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x400 != 0
}
#[cfg(not(windows))]
fn reparse(m: &Metadata) -> bool {
    m.file_type().is_symlink()
}

/// Pixel size of a complete, still PNG up to 4096×4096.
fn decode(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().ok()?;
    let (width, height) = reader.info().size();
    if width > 4096 || height > 4096 || reader.info().animation_control.is_some() {
        return None;
    }
    while reader.next_row().ok()?.is_some() {}
    Some((width, height))
}

fn read() -> Option<(Vec<u8>, u32, u32)> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("kr.or.auc.andomi.spike-s1s2");
    let path = dir.join("docs-logo.png");
    if !path.is_absolute() || reparse(&dir.symlink_metadata().ok()?) {
        return None;
    }
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || reparse(&info) || info.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let (w, h) = decode(&bytes)?;
    Some((bytes, w, h))
}

/// `width_mm` wide, height from the image ratio, in HWPUNIT.
fn fit(width_mm: f64, px_w: u32, px_h: u32) -> Option<SizeHu> {
    if !(1.0..=200.0).contains(&width_mm) {
        return None;
    }
    let width = (width_mm * 7200.0 / 25.4).round() as i32;
    let height = (f64::from(width) * f64::from(px_h) / f64::from(px_w)).round() as i32;
    (1..=56700)
        .contains(&height)
        .then_some(SizeHu { width, height })
}

pub fn size(width_mm: f64) -> Option<SizeHu> {
    let (_, w, h) = read()?;
    fit(width_mm, w, h)
}

pub fn load(width_mm: f64) -> Option<Logo> {
    let (png, px_w, px_h) = read()?;
    let size = fit(width_mm, px_w, px_h)?;
    Some(Logo {
        png,
        width_hu: size.width as u32,
        height_hu: size.height as u32,
        px_w,
        px_h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn size_keeps_the_ratio_and_rejects_bad_widths() {
        let s = fit(40.0, 200, 100).unwrap();
        assert_eq!((s.width, s.height), (11339, 5670));
        assert!(fit(0.5, 200, 100).is_none());
        assert!(fit(40.0, 1, 4096).is_none());
        assert!(decode(b"not a png").is_none());
    }
}
