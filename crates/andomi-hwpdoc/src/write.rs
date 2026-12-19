//! `DocOp` → rhwp calls. Every paragraph gets its paragraph and character
//! format explicitly, because rhwp copies the previous paragraph's format
//! into a new one.
use crate::units::{char_json, col_align, para_json};
use crate::{Error, Logo};
use andomi_docfmt::{Align, CharFmt, DocOp, ParaFmt, Rules};
use rhwp::document_core::TableCreationOptions;
use rhwp::model::style::Alignment;
use rhwp::DocumentCore;

pub(crate) fn fail<T>(_: T) -> Error {
    Error::Failed
}

pub(crate) struct Writer<'a> {
    pub core: &'a mut DocumentCore,
    pub sec: usize,
    /// The paragraph written last, or the empty one to write next when `fresh`.
    pub cur: usize,
    pub fresh: bool,
    pub rules: &'a Rules,
    pub logo: Option<&'a Logo>,
    pub logo_inserted: bool,
}

fn body(r: &Rules, align: Align) -> ParaFmt {
    ParaFmt {
        align,
        left: 0,
        indent: 0,
        before: 0,
        after: 0,
        spacing: r.body.line_spacing,
    }
}

impl Writer<'_> {
    fn paragraph_count(&self) -> usize {
        self.core.document().sections[self.sec].paragraphs.len()
    }

    /// An empty paragraph to write into.
    fn slot(&mut self) -> Result<usize, Error> {
        if self.fresh {
            self.fresh = false;
            return Ok(self.cur);
        }
        let at = self.cur + 1;
        self.core
            .insert_paragraph_native(self.sec, at)
            .map_err(fail)?;
        self.cur = at;
        Ok(at)
    }

    pub fn write(&mut self, ops: &[DocOp]) -> Result<(), Error> {
        for (i, op) in ops.iter().enumerate() {
            match op {
                DocOp::Paragraph {
                    runs, para, char, ..
                } => self.paragraph(runs, para, char)?,
                DocOp::Table {
                    align,
                    rows,
                    header,
                    merges,
                    ..
                } => self.table(align, rows, *header, merges)?,
                // Section breaks are written as page breaks: the default rules
                // use "page" and rhwp's section split is not verified.
                DocOp::PageBreak | DocOp::SectionBreak => {
                    if i + 1 < ops.len() {
                        self.page_break()?
                    }
                }
                DocOp::Logo { .. } => self.picture()?,
            }
        }
        Ok(())
    }

    fn paragraph(
        &mut self,
        runs: &[andomi_docfmt::Run],
        para: &ParaFmt,
        char: &CharFmt,
    ) -> Result<(), Error> {
        let at = self.slot()?;
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        let core = &mut *self.core;
        if !text.is_empty() {
            core.insert_text_native(self.sec, at, 0, &text)
                .map_err(fail)?;
        }
        core.apply_para_format_native(self.sec, at, &para_json(para))
            .map_err(fail)?;
        let len = text.chars().count();
        if len > 0 {
            core.apply_char_format_native(self.sec, at, 0, len, &char_json(char, char.bold))
                .map_err(fail)?;
            if !char.bold {
                let mut start = 0;
                for run in runs {
                    let end = start + run.text.chars().count();
                    if run.bold && end > start {
                        core.apply_char_format_native(self.sec, at, start, end, r#"{"bold":true}"#)
                            .map_err(fail)?;
                    }
                    start = end;
                }
            }
        }
        Ok(())
    }

    fn table(
        &mut self,
        align: &[andomi_docfmt::ColAlign],
        rows: &[Vec<String>],
        header: bool,
        merges: &[andomi_docfmt::Merge],
    ) -> Result<(), Error> {
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        if rows.is_empty() || cols == 0 {
            return Ok(());
        }
        let (nr, nc) = (
            u16::try_from(rows.len()).map_err(fail)?,
            u16::try_from(cols).map_err(fail)?,
        );
        let at = self.slot()?;
        let r = self.rules;
        let col = |c: usize| col_align(align.get(c).copied().unwrap_or_default());
        let options = TableCreationOptions {
            column_widths: None,
            column_alignments: Some(
                (0..cols)
                    .map(|c| match col(c) {
                        Align::Center => Alignment::Center,
                        Align::Right => Alignment::Right,
                        Align::Justify => Alignment::Justify,
                        Align::Left => Alignment::Left,
                    })
                    .collect(),
            ),
            repeat_header: Some(header),
        };
        let before = self.paragraph_count();
        let made = self
            .core
            .create_table_with_options_native(self.sec, at, 0, nr, nc, &options)
            .map_err(fail)?;
        let made: serde_json::Value = serde_json::from_str(&made).map_err(fail)?;
        let tp = made["paraIdx"].as_u64().ok_or(Error::Failed)? as usize;
        let ci = made["controlIdx"].as_u64().ok_or(Error::Failed)? as usize;
        let font = CharFmt {
            font: r.table.font.clone(),
            height: andomi_docfmt::units::pt_to_hu(r.table.size),
            bold: false,
        };
        for (ri, row) in rows.iter().enumerate() {
            for c in 0..cols {
                let cell = ri * cols + c;
                let text = row.get(c).map(String::as_str).unwrap_or("");
                let core = &mut *self.core;
                if !text.is_empty() {
                    core.insert_text_in_cell_native(self.sec, tp, ci, cell, 0, 0, text)
                        .map_err(fail)?;
                }
                core.apply_para_format_in_cell_native(
                    self.sec,
                    tp,
                    ci,
                    cell,
                    0,
                    &para_json(&body(r, col(c))),
                )
                .map_err(fail)?;
                let len = text.chars().count();
                if len > 0 {
                    let bold = header && ri == 0 && r.table.header_bold;
                    core.apply_char_format_in_cell_native(
                        self.sec,
                        tp,
                        ci,
                        cell,
                        0,
                        0,
                        len,
                        &char_json(&font, bold),
                    )
                    .map_err(fail)?;
                }
            }
        }
        for m in merges.iter().filter(|m| m.span > 1) {
            let (row, c0, c1) = (m.row as u16, m.col as u16, (m.col + m.span - 1) as u16);
            self.core
                .merge_table_cells_native(self.sec, tp, ci, row, c0, row, c1)
                .map_err(fail)?;
        }
        // rhwp adds an empty paragraph after the table; the next op uses it.
        if self.paragraph_count() > before {
            self.cur = tp + 1;
            self.fresh = true;
        } else {
            self.cur = tp;
            self.fresh = false;
        }
        Ok(())
    }

    pub fn page_break(&mut self) -> Result<(), Error> {
        let offset = if self.fresh {
            0
        } else {
            self.core.document().sections[self.sec].paragraphs[self.cur]
                .text
                .chars()
                .count()
        };
        self.core
            .insert_page_break_native(self.sec, self.cur, offset)
            .map_err(fail)?;
        self.cur += 1;
        self.fresh = true;
        Ok(())
    }

    fn picture(&mut self) -> Result<(), Error> {
        let Some(logo) = self.logo else {
            return Ok(());
        };
        let at = self.slot()?;
        let core = &mut *self.core;
        core.apply_para_format_native(self.sec, at, &para_json(&body(self.rules, Align::Center)))
            .map_err(fail)?;
        core.insert_picture_native(
            self.sec,
            at,
            0,
            &[],
            &logo.png,
            logo.width_hu,
            logo.height_hu,
            logo.px_w,
            logo.px_h,
            "png",
            "기관 로고",
            None,
            None,
        )
        .map_err(fail)?;
        self.logo_inserted = true;
        Ok(())
    }
}
