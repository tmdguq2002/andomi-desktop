//! Local pre-submission checks. Locations always refer to a top-level paragraph.
use crate::{open, Error};
use rhwp::model::{control::Control, paragraph::Paragraph, shape::ShapeObject};
use serde_json::{json, Value};
mod sums;
#[cfg(test)]
mod tests;
mod text;

#[derive(Debug, Default)]
pub struct Report {
    pub items: Vec<Item>,
    pub fix: usize,
    pub review: usize,
    pub unfilled: usize,
    pub truncated: bool,
}
#[derive(Debug)]
pub struct Item {
    pub kind: Kind,
    pub severity: Severity,
    pub at: At,
    pub before: String,
    pub text: String,
    pub after: String,
    pub count: usize,
    pub suggestion: Option<&'static str>,
    pub sum: Option<Sum>,
}
#[derive(Debug)]
pub struct Sum {
    pub written: String,
    pub added: String,
}
#[derive(Debug, Clone, Copy)]
pub struct At {
    pub section: usize,
    pub paragraph: usize,
    pub length: usize,
    pub part: Part,
    pub cell: Option<(u16, u16)>,
    pub movable: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rrn,
    Mobile,
    Email,
    Sum,
    Ending,
    Emoji,
    Unfilled,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Fix,
    Review,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Body,
    Table,
    Textbox,
    Note,
    Header,
    Footer,
}

impl Report {
    pub fn to_json(&self) -> Value {
        let items: Vec<_> = self
            .items
            .iter()
            .map(|i| {
                let a = i.at;
                json!({
                    "kind": format!("{:?}", i.kind).to_lowercase(),
                    "severity": format!("{:?}", i.severity).to_lowercase(),
                    "at": {
                        "section": a.section, "paragraph": a.paragraph, "length": a.length,
                        "part": format!("{:?}", a.part).to_lowercase(), "movable": a.movable,
                        "cell": a.cell.map(|(row,col)| json!({"row": row, "col": col})),
                    },
                    "before": i.before, "text": i.text, "after": i.after,
                    "count": i.count, "suggestion": i.suggestion,
                    "sum": i.sum.as_ref().map(|s| json!({"written": s.written, "added": s.added}))
                })
            })
            .collect();
        json!({
            "items": items, "fix": self.fix, "review": self.review,
            "unfilled": self.unfilled, "truncated": self.truncated
        })
    }

    fn push(&mut self, item: Item) {
        if item.kind == Kind::Unfilled {
            self.unfilled += item.count;
        }
        match item.severity {
            Severity::Fix => self.fix += 1,
            Severity::Review => self.review += 1,
        }
        if self.items.len() == 200 {
            self.truncated = true;
            if item.severity == Severity::Review || self.fix > 200 {
                return;
            }
            self.items.pop();
        }
        if item.severity == Severity::Fix {
            self.items.insert(self.fix - 1, item)
        } else {
            self.items.push(item)
        }
    }
}

impl At {
    fn nested(self, part: Part) -> Self {
        if !matches!(self.part, Part::Header | Part::Footer) {
            Self {
                part,
                movable: self.movable && !matches!(part, Part::Header | Part::Footer),
                ..self
            }
        } else {
            self
        }
    }
    fn cell(self, row: u16, col: u16) -> Self {
        Self {
            cell: self.cell.or(Some((row, col))),
            ..self
        }
    }
}

#[derive(Default)]
struct Scan {
    recipient: bool,
    end: bool,
    report: Option<Report>,
}
impl Scan {
    fn shape(&mut self, s: &ShapeObject, a: At, depth: usize) {
        if depth > 16 {
            return;
        }
        if let Some(b) = s.drawing().and_then(|d| d.text_box.as_ref()) {
            self.visit(&b.paragraphs, a, depth)
        }
        if let ShapeObject::Group(g) = s {
            for child in &g.children {
                self.shape(child, a, depth + 1)
            }
        }
    }
    fn visit(&mut self, ps: &[Paragraph], a: At, depth: usize) {
        for p in ps {
            if let Some(report) = &mut self.report {
                text::inspect(&p.text, a, self.recipient && self.end, report)
            } else {
                let compact: String = p.text.split_whitespace().collect();
                self.recipient |= compact.starts_with("수신");
                self.end |= compact.ends_with("끝.");
            }
            if depth >= 16 {
                continue;
            }
            for c in &p.controls {
                let next = depth + 1;
                match c {
                    Control::Table(t) => {
                        let at = a.nested(Part::Table);
                        let mut issues = self
                            .report
                            .as_ref()
                            .map(|_| sums::inspect(t, at))
                            .unwrap_or_default();
                        for cell in &t.cells {
                            if let (Some(r), Some(items)) =
                                (&mut self.report, issues.remove(&(cell.row, cell.col)))
                            {
                                for item in items {
                                    r.push(item)
                                }
                            }
                            self.visit(&cell.paragraphs, at.cell(cell.row, cell.col), next);
                        }
                        if let Some(cap) = &t.caption {
                            self.visit(&cap.paragraphs, at, next)
                        }
                    }
                    Control::Shape(s) => self.shape(s, a.nested(Part::Textbox), next),
                    Control::Footnote(n) => self.visit(&n.paragraphs, a.nested(Part::Note), next),
                    Control::Endnote(n) => self.visit(&n.paragraphs, a.nested(Part::Note), next),
                    Control::Header(h) => self.visit(&h.paragraphs, a.nested(Part::Header), next),
                    Control::Footer(h) => self.visit(&h.paragraphs, a.nested(Part::Footer), next),
                    _ => {}
                }
            }
        }
    }
}
pub fn check(bytes: &[u8]) -> Result<Report, Error> {
    let core = open(bytes)?;
    let mut scan = Scan::default();
    // Determine the document type before emitting any endings.
    for pass in 0..2 {
        if pass == 1 {
            scan.report = Some(Report::default())
        }
        for (section, s) in core.document().sections.iter().enumerate() {
            for (paragraph, p) in s.paragraphs.iter().enumerate() {
                let length = p.text.chars().count();
                scan.visit(
                    std::slice::from_ref(p),
                    At {
                        section,
                        paragraph,
                        length,
                        part: Part::Body,
                        cell: None,
                        movable: length <= 4000,
                    },
                    0,
                )
            }
        }
    }
    Ok(scan.report.unwrap())
}
