//! Only Rust receives the path selected in the native dialog.
use super::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{fs::File, io::Read, path::Path};

pub fn render(input: &Path) -> Result<String> {
    let mut data = Vec::new();
    let limit = andomi_hwpdoc::skill::MAX_JSON_BYTES;
    File::open(input)
        .map_err(|_| "auc_read")?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "auc_read")?;
    if data.len() > limit {
        return Err("auc_size");
    }
    andomi_hwpdoc::skill::render(&data).map(|bytes| STANDARD.encode(bytes))
}
