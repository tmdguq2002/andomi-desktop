//! HWP/HWPX documents for the 공문서 도우미, built with rhwp
//! (docs/design/rhwp-migration.md §3.1). Bytes and values in, bytes out:
//! no Tauri, file system or network. rhwp's renderer and web font loader
//! stay unused; CI checks this with a text search (ci.yml).
use andomi_docfmt::{restyle::classify, DocOp, Rules};
use rhwp::model::control::Control;
use rhwp::DocumentCore;

pub mod auc;
pub mod check;
mod evidence;
pub mod skill;
mod units;
mod write;

pub use evidence::{digest, paragraph, polish_targets, Paragraph, MAX_TARGET_CHARS};

use units::{font_json, restyle_para_json};
use write::{fail, Writer};

/// Largest file `inspect` and `restyle` accept.
pub const MAX_BYTES: usize = 50 * 1024 * 1024;

pub struct Logo {
    pub png: Vec<u8>,
    pub width_hu: u32,
    pub height_hu: u32,
    pub px_w: u32,
    pub px_h: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Hwpx,
    Hwp,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Hwpx => "hwpx",
            Format::Hwp => "hwp",
        }
    }
}

#[derive(Debug)]
pub struct Built {
    pub bytes: Vec<u8>,
    pub paragraphs: usize,
    pub tables: usize,
    pub formatted: usize,
    /// `"inserted"` or `"skipped"`.
    pub logo: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    pub format: Format,
    pub paragraphs: usize,
    pub targets: usize,
    pub tables: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    YojiOverflow,
    InvalidFile,
    TooLarge,
    /// Saving would drop this many reported elements; nothing is written.
    ContentLoss(usize),
    /// The paragraph has controls, fields, mixed character shapes or is too long.
    Unsupported,
    Failed,
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::YojiOverflow => "auc_pages",
            Error::InvalidFile => "invalid_file",
            Error::TooLarge => "too_large",
            Error::ContentLoss(_) => "content_loss",
            Error::Unsupported => "target_unsupported",
            Error::Failed => "save_failed",
        }
    }
}

fn open(bytes: &[u8]) -> Result<DocumentCore, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    DocumentCore::from_bytes(bytes).map_err(|_| Error::InvalidFile)
}

fn counts(core: &DocumentCore) -> (usize, usize) {
    let sections = &core.document().sections;
    let paragraphs = sections.iter().map(|s| s.paragraphs.len()).sum();
    let tables = sections
        .iter()
        .flat_map(|s| &s.paragraphs)
        .flat_map(|p| &p.controls)
        .filter(|c| matches!(c, Control::Table(_)))
        .count();
    (paragraphs, tables)
}

fn save(
    mut core: DocumentCore,
    format: Format,
    formatted: usize,
    logo: bool,
) -> Result<Built, Error> {
    core.end_batch_native().map_err(fail)?;
    let saved = match format {
        Format::Hwpx => core.export_hwpx_native_with_report(),
        Format::Hwp => core.export_hwp_with_adapter_snapshot_with_report(),
    }
    .map_err(fail)?;
    let lost = saved.content_loss().len();
    if lost > 0 {
        return Err(Error::ContentLoss(lost));
    }
    let (paragraphs, tables) = counts(&core);
    Ok(Built {
        bytes: saved.into_bytes(),
        paragraphs,
        tables,
        formatted,
        logo: if logo { "inserted" } else { "skipped" },
    })
}

/// (a) A new HWPX document from planned ops (cover ops first, if any).
pub fn create(ops: &[DocOp], rules: &Rules, logo: Option<&Logo>) -> Result<Built, Error> {
    let mut core = DocumentCore::new_empty();
    core.create_blank_document_native().map_err(fail)?;
    core.begin_batch_native().map_err(fail)?;
    let mut w = Writer {
        core: &mut core,
        sec: 0,
        cur: 0,
        fresh: true,
        rules,
        logo,
        logo_inserted: false,
    };
    w.write(ops)?;
    let inserted = w.logo_inserted;
    save(core, Format::Hwpx, 0, inserted)
}

/// Body paragraphs (no table cells, headers or notes) that get the bullet format.
fn targets(core: &DocumentCore, rules: &Rules) -> Vec<(usize, usize)> {
    core.document()
        .sections
        .iter()
        .enumerate()
        .flat_map(|(s, sec)| {
            sec.paragraphs
                .iter()
                .enumerate()
                .filter(|(_, p)| classify(&p.text, rules).is_some())
                .map(move |(i, _)| (s, i))
        })
        .collect()
}

/// (b) Summary before saving. The input bytes are not changed.
pub fn inspect(bytes: &[u8], rules: &Rules) -> Result<Summary, Error> {
    let core = open(bytes)?;
    let (paragraphs, tables) = counts(&core);
    Ok(Summary {
        format: if bytes.starts_with(b"PK") {
            Format::Hwpx
        } else {
            Format::Hwp
        },
        paragraphs,
        targets: targets(&core, rules).len(),
        tables,
    })
}

/// (b) Bullet paragraphs get the rules' paragraph and font format (text and
/// bold stay); `cover` goes in front, followed by a page break.
pub fn restyle(
    bytes: &[u8],
    rules: &Rules,
    cover: Option<&[DocOp]>,
    logo: Option<&Logo>,
    format: Format,
) -> Result<Built, Error> {
    transform(bytes, rules, cover, logo, format, true)
}
/// Insert a cover without changing the body formatting.
pub fn insert_cover(
    bytes: &[u8],
    rules: &Rules,
    cover: &[DocOp],
    logo: Option<&Logo>,
) -> Result<Built, Error> {
    transform(bytes, rules, Some(cover), logo, Format::Hwpx, false)
}
fn transform(
    bytes: &[u8],
    rules: &Rules,
    cover: Option<&[DocOp]>,
    logo: Option<&Logo>,
    format: Format,
    style: bool,
) -> Result<Built, Error> {
    let mut core = open(bytes)?;
    core.begin_batch_native().map_err(fail)?;
    let found = if style {
        targets(&core, rules)
    } else {
        Vec::new()
    };
    for &(s, i) in &found {
        let text = core.document().sections[s].paragraphs[i].text.clone();
        let (para, char) = classify(&text, rules).ok_or(Error::Failed)?;
        core.apply_para_format_native(s, i, &restyle_para_json(&para))
            .map_err(fail)?;
        let len = text.chars().count();
        core.apply_char_format_native(s, i, 0, len, &font_json(&char))
            .map_err(fail)?;
    }
    let mut inserted = false;
    if let Some(ops) = cover.filter(|ops| !ops.is_empty()) {
        core.insert_paragraph_native(0, 0).map_err(fail)?;
        let mut w = Writer {
            core: &mut core,
            sec: 0,
            cur: 0,
            fresh: true,
            rules,
            logo,
            logo_inserted: false,
        };
        w.write(ops)?;
        // `write` drops a trailing break; here the original text follows, so
        // split after the last cover line. The new empty paragraph carries the
        // page break and opens page 2 above the original first paragraph.
        if matches!(ops.last(), Some(DocOp::PageBreak | DocOp::SectionBreak)) {
            w.page_break()?;
        }
        inserted = w.logo_inserted;
    }
    save(core, format, found.len(), inserted)
}

#[cfg(test)]
mod tests;
