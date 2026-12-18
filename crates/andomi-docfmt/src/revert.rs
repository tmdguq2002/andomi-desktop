//! Scoped in-memory history. No persistence and no Debug on records.
use crate::{BulletId, Range, ReadBlock, Rules};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
const MAX_BYTES: usize = 1024 * 1024;
const MAX_RECORDS: usize = 20;
#[derive(Serialize)]
pub struct Reverted {
    pub markdown: String,
    pub exact: bool,
    pub warnings: Vec<&'static str>,
}
struct Record {
    key: u64,
    range: Range,
    digest: [u8; 32],
    source: String,
}
#[derive(Default)]
pub struct History {
    entries: VecDeque<Record>,
    bytes: usize,
    next: u64,
}
pub fn fingerprint(blocks: &[ReadBlock]) -> [u8; 32] {
    Sha256::digest(serde_json::to_vec(blocks).expect("strings and arrays")).into()
}
impl History {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
    pub fn latest(&self, key: u64) -> Option<Range> {
        self.entries
            .iter()
            .rev()
            .find(|r| r.key == key)
            .map(|r| r.range)
    }
    pub fn record(&mut self, key: u64, range: Range, blocks: &[ReadBlock], source: &str) -> u64 {
        self.next = self.next.wrapping_add(1);
        if source.len() > MAX_BYTES {
            return self.next;
        }
        if self.entries.iter().filter(|e| e.key == key).count() >= MAX_RECORDS {
            if let Some(idx) = self.entries.iter().position(|e| e.key == key) {
                self.bytes -= self.entries.remove(idx).unwrap().source.len();
            }
        }
        while self.bytes + source.len() > MAX_BYTES {
            self.bytes -= self.entries.pop_front().unwrap().source.len();
        }
        self.bytes += source.len();
        self.entries.push_back(Record {
            key,
            range,
            digest: fingerprint(blocks),
            source: source.into(),
        });
        self.next
    }
    pub fn lookup(&self, key: u64, range: Range, blocks: &[ReadBlock]) -> Option<&str> {
        let digest = fingerprint(blocks);
        self.entries
            .iter()
            .rev()
            .find(|r| r.key == key && r.range == range && r.digest == digest)
            .map(|r| r.source.as_str())
    }
}
pub(crate) fn strip_bullet<'a>(s: &'a str, r: &Rules) -> Option<(BulletId, &'a str)> {
    BulletId::ALL.iter().find_map(|&id| {
        s.strip_prefix(&r.level(id).symbol)?
            .strip_prefix(' ')
            .map(|tail| (id, tail))
    })
}
fn row(cells: &[String]) -> String {
    format!(
        "| {} |",
        cells
            .iter()
            .map(|s| s.replace('|', "\\|"))
            .collect::<Vec<_>>()
            .join(" | ")
    )
}
pub fn canonical(blocks: &[ReadBlock], r: &Rules) -> Reverted {
    let schemes = r.scheme_patterns();
    let mut lines = vec![];
    let mut warnings = vec!["bold_lost"];
    for block in blocks {
        match block {
            ReadBlock::Paragraph(s) => {
                let line = if let Some((id, text)) = strip_bullet(s, r) {
                    match id {
                        BulletId::Note => format!("* {text}"),
                        BulletId::Ref => format!("※ {text}"),
                        _ => format!("{}- {text}", "  ".repeat(id.depth().unwrap() - 1)),
                    }
                } else if let Some(heading) =
                    schemes.iter().enumerate().find_map(|(idx, scheme)| {
                        scheme
                            .strip(s)
                            .map(|t| format!("{} {t}", "#".repeat(idx + 2)))
                    })
                {
                    heading
                } else if s.starts_with(['#', '|', '\\'])
                    || s.trim_start().starts_with("- ")
                    || s.contains("**")
                    || s.starts_with("```")
                {
                    format!("\\{s}")
                } else {
                    s.clone()
                };
                lines.push(line);
            }
            ReadBlock::Table(rows) => {
                if let Some((header, rest)) = rows.split_first() {
                    if !lines.is_empty() {
                        lines.push(String::new())
                    }
                    lines.push(row(header));
                    lines.push(row(&vec!["---".into(); header.len()]));
                    lines.extend(rest.iter().map(|cells| row(cells)));
                    lines.push(String::new());
                    if header == &["수준", "이름"] && !warnings.contains(&"orgchart_as_table") {
                        warnings.push("orgchart_as_table")
                    }
                }
            }
        }
    }
    Reverted {
        markdown: lines.join("\n").trim_end_matches('\n').into(),
        exact: false,
        warnings,
    }
}
