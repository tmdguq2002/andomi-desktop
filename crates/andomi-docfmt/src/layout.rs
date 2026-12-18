//! Compile validated blocks into an explicit, unit-converted plan.
use crate::{
    md::{Block, BulletId, OrgNode},
    rules::{BreakAfter, Rules},
    units::{mm_to_hu, pt_to_hu as hu},
    DocError, SizeHu,
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    Center,
    Right,
    Justify,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ColAlign {
    #[default]
    Default,
    Left,
    Center,
    Right,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    pub bold: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ParaFmt {
    pub align: Align,
    pub left: i32,
    pub indent: i32,
    pub before: i32,
    pub after: i32,
    pub spacing: u16,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CharFmt {
    pub font: String,
    pub height: i32,
    pub bold: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Role {
    Title,
    Heading(u8),
    Bullet(BulletId),
    Body,
    Table,
    OrgChart,
    Cover,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Merge {
    pub row: usize,
    pub col: usize,
    pub span: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum DocOp {
    Paragraph {
        runs: Vec<Run>,
        para: ParaFmt,
        char: CharFmt,
        role: Role,
    },
    Table {
        align: Vec<ColAlign>,
        rows: Vec<Vec<String>>,
        header: bool,
        role: Role,
        merges: Vec<Merge>,
        fallback: Vec<Vec<String>>,
    },
    PageBreak,
    SectionBreak,
    Logo {
        width_mm: f64,
    },
}
fn text(s: &str) -> Run {
    Run {
        text: s.into(),
        bold: false,
    }
}
pub(crate) fn body(r: &Rules) -> ParaFmt {
    ParaFmt {
        align: Align::Justify,
        left: 0,
        indent: 0,
        before: 0,
        after: 0,
        spacing: r.body.line_spacing,
    }
}
pub(crate) fn style(font: &str, size: f64, bold: bool) -> CharFmt {
    CharFmt {
        font: font.into(),
        height: hu(size),
        bold,
    }
}
pub(crate) fn bullet_style(r: &Rules, id: Option<BulletId>) -> (ParaFmt, CharFmt) {
    let mut para = body(r);
    if let Some(id) = id {
        let l = r.level(id);
        para.left = hu(l.left + l.hanging);
        para.indent = -hu(l.hanging);
        para.before = hu(l.prev_spacing);
        (para, style(&l.font, l.size, false))
    } else {
        (para, style(&r.body.font, r.body.size, false))
    }
}
fn prefix(s: &str, runs: &[Run]) -> Vec<Run> {
    let mut result = vec![text(&format!("{s} "))];
    result.extend_from_slice(runs);
    result
}
fn chart(root: &OrgNode) -> DocOp {
    let cols = root.leaves();
    let mut rows = vec![vec![String::new(); cols]; root.depth()];
    let mut merges = vec![];
    let mut fallback = vec![vec!["수준".into(), "이름".into()]];
    fn fill(
        node: &OrgNode,
        row: usize,
        col: usize,
        rows: &mut [Vec<String>],
        merges: &mut Vec<Merge>,
        fallback: &mut Vec<Vec<String>>,
    ) {
        let label = match &node.sub {
            Some(sub) => format!("{} ({sub})", node.name),
            None => node.name.clone(),
        };
        rows[row][col] = label.clone();
        fallback.push(vec![(row + 1).to_string(), label]);
        let span = node.leaves();
        if span > 1 {
            merges.push(Merge { row, col, span })
        }
        let mut x = col;
        for child in &node.children {
            fill(child, row + 1, x, rows, merges, fallback);
            x += child.leaves();
        }
    }
    fill(root, 0, 0, &mut rows, &mut merges, &mut fallback);
    DocOp::Table {
        align: vec![ColAlign::Center; cols],
        rows,
        header: true,
        role: Role::OrgChart,
        merges,
        fallback,
    }
}
pub fn plan(blocks: &[Block], r: &Rules) -> Vec<DocOp> {
    blocks
        .iter()
        .map(|b| {
            let mut para = body(r);
            match b {
                Block::Title { runs } => {
                    let t = &r.headings.title;
                    para.align = t.align;
                    para.after = hu(t.next_spacing);
                    DocOp::Paragraph {
                        runs: runs.clone(),
                        para,
                        char: style(&t.font, t.size, t.bold),
                        role: Role::Title,
                    }
                }
                Block::Heading {
                    level,
                    number,
                    runs,
                } => {
                    let h = &r.headings.styles[usize::from(*level) - 1];
                    para.left = hu(h.left);
                    DocOp::Paragraph {
                        runs: prefix(number, runs),
                        para,
                        char: style(&h.font, h.size, h.bold),
                        role: Role::Heading(*level),
                    }
                }
                Block::Body { runs } => DocOp::Paragraph {
                    runs: runs.clone(),
                    para,
                    char: style(&r.body.font, r.body.size, false),
                    role: Role::Body,
                },
                Block::Bullet { id, runs } => {
                    let (para, char) = bullet_style(r, Some(*id));
                    DocOp::Paragraph {
                        runs: prefix(&r.level(*id).symbol, runs),
                        para,
                        char,
                        role: Role::Bullet(*id),
                    }
                }
                Block::Table {
                    align,
                    header,
                    rows,
                } => DocOp::Table {
                    align: align.clone(),
                    rows: std::iter::once(header.clone())
                        .chain(rows.clone())
                        .collect(),
                    header: true,
                    role: Role::Table,
                    merges: vec![],
                    fallback: vec![],
                },
                Block::OrgChart { root } => chart(root),
            }
        })
        .collect()
}
pub fn plain(s: &str, r: &Rules) -> Vec<DocOp> {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(|line| DocOp::Paragraph {
            runs: vec![text(line)],
            para: body(r),
            char: style(&r.body.font, r.body.size, false),
            role: Role::Body,
        })
        .collect()
}
pub struct Cover {
    pub title: String,
    pub subtitle: Option<String>,
    pub date: String,
    pub org: Option<String>,
    pub logo: Option<SizeHu>,
}
fn date_label(date: &str) -> Option<String> {
    if date.len() != 10 || !date.is_ascii() {
        return None;
    }
    let mut parts = date.split('-');
    let mut part = |len| {
        let s = parts.next()?;
        (s.len() == len && s.bytes().all(|c| c.is_ascii_digit()))
            .then(|| s.parse::<usize>().ok())
            .flatten()
    };
    let (y, m, d) = (part(4)?, part(2)?, part(2)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let max = *[
        0,
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ]
    .get(m)?;
    (y > 0 && d > 0 && d <= max).then(|| format!("{y:04}. {m}. {d}."))
}
pub fn cover(c: &Cover, r: &Rules) -> Result<Vec<DocOp>, DocError> {
    let f = &r.cover;
    let title = c.title.trim();
    let subtitle = c.subtitle.as_deref().unwrap_or("").trim();
    let org = c
        .org
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&f.org);
    if title.is_empty()
        || [title, subtitle, org]
            .iter()
            .any(|s| s.chars().count() > 100 || s.chars().any(char::is_control))
    {
        return Err(DocError::InvalidInput);
    }
    let date = date_label(&c.date).ok_or(DocError::InvalidInput)?;
    let row = |label: &str, font: &str, size: f64, bold: bool, before: i32| DocOp::Paragraph {
        runs: vec![text(label)],
        para: ParaFmt {
            align: Align::Center,
            before,
            ..body(r)
        },
        char: style(font, size, bold),
        role: Role::Cover,
    };
    let mut ops = vec![row(
        title,
        &f.title_font,
        f.title_size,
        true,
        mm_to_hu(f.top_margin_mm),
    )];
    if !subtitle.is_empty() {
        ops.push(row(subtitle, &r.body.font, f.subtitle_size, false, 0))
    }
    ops.push(row(&date, &r.body.font, f.date_size, false, 0));
    if f.logo.use_logo && c.logo.is_some() {
        ops.push(DocOp::Logo {
            width_mm: f.logo.width_mm,
        })
    }
    ops.push(row(org, &r.body.font, f.org_size, true, 0));
    ops.push(match f.break_after {
        BreakAfter::Page => DocOp::PageBreak,
        BreakAfter::Section => DocOp::SectionBreak,
    });
    Ok(ops)
}
