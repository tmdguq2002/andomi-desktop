//! Execute locally planned operations. Never delete a range without verifying
//! the selection, and stop on the first transport or action failure.
use crate::{
    driver::*,
    layout::{self, Cover, *},
    md::{self, BulletId},
    revert::{self, History, Reverted},
    DocError, Rules,
};
use serde::Serialize;
type Result<T> = std::result::Result<T, DocError>;
fn checked(d: &mut dyn HwpDriver) -> Result<Selection> {
    let s = d.selection()?;
    let Range { start, end } = s.range;
    if start.list != end.list || end < start || start.para < 0 || start.pos < 0 || end.pos < 0 {
        return Err(HwpError::UnsupportedSelection.into());
    }
    Ok(s)
}
fn caret(at: ListPos) -> Range {
    Range { start: at, end: at }
}
fn remove(d: &mut dyn HwpDriver, key: u64, range: Range) -> Result<()> {
    if range.start == range.end {
        return Err(DocError::NoSelection);
    }
    if checked(d)?.doc_key != key {
        return Err(HwpError::NotRunning.into());
    }
    d.select(range)?;
    let actual = checked(d)?;
    if actual.doc_key != key || actual.range != range {
        return Err(HwpError::UnsupportedSelection.into());
    }
    d.run("Delete")?;
    Ok(())
}
fn para(d: &mut dyn HwpDriver, p: &ParaFmt) -> Result<()> {
    use Value::Int;
    d.execute(
        "ParagraphShape",
        &[
            ("LeftMargin", Int(p.left)),
            ("Indentation", Int(p.indent)),
            ("PrevSpacing", Int(p.before)),
            ("NextSpacing", Int(p.after)),
            ("LineSpacingType", Int(0)),
            ("LineSpacing", Int(p.spacing.into())),
        ],
    )?;
    d.run(match p.align {
        Align::Left => "ParagraphShapeAlignLeft",
        Align::Center => "ParagraphShapeAlignCenter",
        Align::Right => "ParagraphShapeAlignRight",
        Align::Justify => "ParagraphShapeAlignJustify",
    })?;
    Ok(())
}
fn font(d: &mut dyn HwpDriver, c: &CharFmt, bold: bool) -> Result<()> {
    d.execute(
        "CharShape",
        &[
            ("FaceNameHangul", Value::Text(c.font.clone())),
            ("FaceNameLatin", Value::Text(c.font.clone())),
            ("Height", Value::Int(c.height)),
            ("Bold", Value::Bool(c.bold || bold)),
        ],
    )?;
    Ok(())
}
pub fn bullet(d: &mut dyn HwpDriver, r: &Rules, level: &str) -> Result<usize> {
    let id = if level == "none" {
        None
    } else {
        Some(BulletId::from_id(level).ok_or(DocError::InvalidInput)?)
    };
    let prefix = id
        .map(|l| format!("{} ", r.level(l).symbol))
        .unwrap_or_default();
    let (p, c) = layout::bullet_style(r, id);
    let s = checked(d)?;
    let mut restore = s.range;
    let Range { start, end } = s.range;
    let last = if end.para > start.para && end.pos == 0 {
        end.para - 1
    } else {
        end.para
    };
    if last - start.para >= 500 {
        return Err(DocError::TooLarge);
    }
    let mut count = 0;
    for idx in start.para..=last {
        let at = ListPos {
            list: start.list,
            para: idx,
            pos: 0,
        };
        let line = d.paragraph_text(ParaRef {
            list: at.list,
            para: idx,
        })?;
        if line.trim().is_empty() {
            continue;
        }
        let old =
            revert::strip_bullet(&line, r).map_or("", |(_, tail)| &line[..line.len() - tail.len()]);
        let old_len = old.encode_utf16().count() as i32;
        if checked(d)?.doc_key != s.doc_key {
            return Err(HwpError::NotRunning.into());
        }
        if old != prefix {
            if old_len != 0 {
                remove(
                    d,
                    s.doc_key,
                    Range {
                        start: at,
                        end: ListPos { pos: old_len, ..at },
                    },
                )?;
            }
            if !prefix.is_empty() {
                d.select(caret(at))?;
                d.insert_text(&prefix)?;
            }
            for point in [&mut restore.start, &mut restore.end] {
                if point.para == idx && point.pos > 0 {
                    point.pos = (point.pos - old_len)
                        .max(0)
                        .saturating_add(prefix.encode_utf16().count() as i32);
                }
            }
        }
        d.select(caret(at))?;
        para(d, &p)?;
        d.run("MoveSelParaEnd")?;
        font(d, &c, false)?;
        count += 1;
    }
    d.select(restore)?;
    Ok(count)
}
fn table(
    d: &mut dyn HwpDriver,
    r: &Rules,
    rows: &[Vec<String>],
    align: &[ColAlign],
    merges: &[Merge],
) -> Result<()> {
    let cols = rows[0].len();
    d.execute(
        "TableCreate",
        &[
            ("Rows", Value::Int(rows.len() as i32)),
            ("Cols", Value::Int(cols as i32)),
            ("WidthType", Value::Int(0)),
        ],
    )?;
    for (i, row) in rows.iter().enumerate() {
        let mut col = 0;
        while col < cols {
            if i != 0 || col != 0 {
                d.run("TableRightCell")?;
            }
            if let Some(m) = merges.iter().find(|m| m.row == i && m.col == col) {
                d.run("TableCellBlock")?;
                d.run("TableCellBlockExtend")?;
                for _ in 1..m.span {
                    d.run("TableRightCell")?;
                }
                d.run("TableMergeCell")?;
            }
            let mut p = layout::body(r);
            p.align = match align.get(col) {
                Some(ColAlign::Center) => Align::Center,
                Some(ColAlign::Right) => Align::Right,
                _ => Align::Left,
            };
            para(d, &p)?;
            font(
                d,
                &layout::style(&r.table.font, r.table.size, i == 0 && r.table.header_bold),
                false,
            )?;
            if !row[col].is_empty() {
                d.insert_text(&row[col])?
            }
            col += merges
                .iter()
                .find(|m| m.row == i && m.col == col)
                .map_or(1, |m| m.span);
        }
    }
    d.run("Close")?;
    Ok(())
}
fn execute(
    d: &mut dyn HwpDriver,
    r: &Rules,
    ops: &[DocOp],
    logo: Option<SizeHu>,
) -> Result<&'static str> {
    let mut state = "skipped";
    for (idx, op) in ops.iter().enumerate() {
        if idx != 0 && !matches!(op, DocOp::PageBreak | DocOp::SectionBreak) {
            d.run("BreakPara")?;
        }
        match op {
            DocOp::Paragraph {
                runs,
                para: p,
                char: c,
                ..
            } => {
                para(d, p)?;
                for run in runs {
                    font(d, c, run.bold)?;
                    if !run.text.is_empty() {
                        d.insert_text(&run.text)?
                    }
                }
            }
            DocOp::Table {
                rows,
                align,
                merges,
                fallback,
                ..
            } => {
                if !merges.is_empty() && !d.supports_merge() {
                    table(d, r, fallback, &[], &[])?
                } else {
                    table(d, r, rows, align, merges)?
                }
            }
            DocOp::PageBreak => d.run("BreakPage")?,
            DocOp::SectionBreak => d.run("BreakSection")?,
            DocOp::Logo { .. } => {
                if let Some(size) = logo {
                    state = match d.insert_picture(LogoAsset::Organization, size) {
                        Ok(()) => "inserted",
                        Err(HwpError::SecurityDenied) => "denied",
                        Err(e) => return Err(e.into()),
                    };
                }
            }
        }
    }
    Ok(state)
}
pub fn same_title(d: &mut dyn HwpDriver, title: &str) -> Result<bool> {
    Ok(d.paragraph_text(ParaRef::default())?.trim() == title.trim())
}
pub fn cover(d: &mut dyn HwpDriver, r: &Rules, c: &Cover) -> Result<&'static str> {
    let mut ops = layout::cover(c, r)?;
    let page = ops.pop().ok_or(DocError::InvalidInput)?;
    // Split before applying any styles, so the old first paragraph stays intact.
    let s = checked(d)?;
    d.select(caret(s.range.start))?;
    d.run("MoveDocBegin")?;
    execute(d, r, &[page], None)?;
    d.run("MoveDocBegin")?;
    let logo = execute(d, r, &ops, c.logo)?;
    let last = checked(d)?.range.end;
    d.select(caret(ListPos {
        para: last.para.checked_add(1).ok_or(HwpError::Failed)?,
        pos: 0,
        ..last
    }))?;
    Ok(logo)
}
pub fn import(d: &mut dyn HwpDriver) -> Result<String> {
    let range = checked(d)?.range;
    if range.start == range.end {
        return Err(DocError::NoSelection);
    }
    let blocks = d.read_range(range)?;
    let lines: Vec<_> = blocks
        .iter()
        .map(|b| match b {
            ReadBlock::Paragraph(s) => s.clone(),
            ReadBlock::Table(rows) => rows
                .iter()
                .map(|row| row.join("\t"))
                .collect::<Vec<_>>()
                .join("\n"),
        })
        .collect();
    let s = lines.join("\n");
    if s.trim().is_empty() {
        return Err(DocError::NoSelection);
    }
    if s.chars().count() > md::MAX_CHARS {
        return Err(DocError::TooLarge);
    }
    Ok(s)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub record_id: u64,
    pub paragraphs: usize,
    pub tables: usize,
    pub warnings: Vec<&'static str>,
}
pub fn apply(
    d: &mut dyn HwpDriver,
    r: &Rules,
    h: &mut History,
    markdown: &str,
    target: &str,
) -> Result<Applied> {
    let parsed = md::parse(markdown, r);
    if parsed
        .issues
        .iter()
        .any(|i| i.code == md::IssueCode::TooLarge)
    {
        return Err(DocError::TooLarge);
    }
    if !parsed.ok() || parsed.blocks.is_empty() {
        return Err(DocError::InvalidMarkdown);
    }
    let ops = layout::plan(&parsed.blocks, r);
    let mut warnings = vec![];
    if !d.supports_merge()
        && ops
            .iter()
            .any(|op| matches!(op,DocOp::Table{merges,..} if !merges.is_empty()))
    {
        warnings.push("orgchart_fallback")
    }
    let s = checked(d)?;
    let start = s.range.start;
    match target {
        "selection" => remove(d, s.doc_key, s.range)?,
        "cursor" => d.select(caret(start))?,
        _ => return Err(DocError::InvalidInput),
    }
    execute(d, r, &ops, None)?;
    let after = checked(d)?;
    let end = after.range.end;
    if s.doc_key != after.doc_key || start.list != end.list || start >= end {
        return Err(HwpError::Failed.into());
    }
    let range = Range { start, end };
    let blocks = d.read_range(range)?;
    if blocks.is_empty() {
        return Err(HwpError::Failed.into());
    }
    let record_id = h.record(s.doc_key, range, &blocks, markdown);
    let tables = ops
        .iter()
        .filter(|op| matches!(op, DocOp::Table { .. }))
        .count();
    Ok(Applied {
        record_id,
        paragraphs: ops.len() - tables,
        tables,
        warnings,
    })
}
pub fn revert(d: &mut dyn HwpDriver, r: &Rules, h: &mut History, write: bool) -> Result<Reverted> {
    let s = checked(d)?;
    let selected = s.range.start != s.range.end;
    let range = if selected {
        s.range
    } else {
        h.latest(s.doc_key).ok_or(DocError::RevertUnavailable)?
    };
    let blocks = d.read_range(range)?;
    if blocks.is_empty() {
        return Err(DocError::RevertUnavailable);
    }
    let result = match h.lookup(s.doc_key, range, &blocks) {
        Some(source) => Reverted {
            markdown: source.into(),
            exact: true,
            warnings: vec![],
        },
        // Inferring headings can discard literal numbers even in an explicit selection.
        None if write => return Err(DocError::RevertUnavailable),
        None => revert::canonical(&blocks, r),
    };
    if result.markdown.trim().is_empty() {
        return Err(DocError::RevertUnavailable);
    }
    if result.markdown.chars().count() > md::MAX_CHARS {
        return Err(DocError::TooLarge);
    }
    if write {
        let ops = layout::plain(&result.markdown, r);
        if d.read_range(range)? != blocks {
            return Err(DocError::RevertUnavailable);
        }
        remove(d, s.doc_key, range)?;
        execute(d, r, &ops, None)?;
    }
    Ok(result)
}
