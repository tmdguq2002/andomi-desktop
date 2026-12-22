// Table checks informed by hangeul-gosu 658db25 (MIT).
use super::{text, At, Item, Kind, Severity, Sum};
use regex::Regex;
use rhwp::model::table::Table;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Clone, Copy, Default)]
struct Number<'a> {
    value: i128,
    scale: u32,
    unit: &'a str,
}
impl<'a> Number<'a> {
    fn parse(s: &'a str) -> Option<Self> {
        static RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^([-△▲]?)([0-9][0-9,]*)(?:\.([0-9]+))?\s*(원|천원|만원|백만원|억원|명|건|개|회|대|부|시간|%)?$").unwrap()
        });
        let c = RE.captures(s.trim())?;
        let frac = c.get(3).map_or("", |m| m.as_str());
        let value = format!(
            "{}{}{}",
            if c[1].is_empty() { "" } else { "-" },
            c[2].replace(',', ""),
            frac
        )
        .parse()
        .ok()?;
        Some(Self {
            value,
            scale: frac.len().try_into().ok()?,
            unit: c.get(4).map_or("", |m| m.as_str()),
        })
    }
    fn scaled(self, scale: u32) -> Option<i128> {
        self.value
            .checked_mul(10i128.checked_pow(scale - self.scale)?)
    }
    fn display(self) -> String {
        let digits = format!(
            "{:0width$}",
            self.value.unsigned_abs(),
            width = self.scale as usize + 1
        );
        let split = digits.len() - self.scale as usize;
        let mut out = String::from(if self.value < 0 { "-" } else { "" });
        for (i, c) in digits.chars().enumerate() {
            if i == split {
                out.push('.')
            } else if i > 0 && i < split && (split - i).is_multiple_of(3) {
                out.push(',')
            }
            out.push(c)
        }
        out
    }
}
#[derive(Default, Clone, Copy)]
struct Total<'a> {
    sum: Number<'a>,
    count: u128,
    invalid: bool,
}
impl<'a> Total<'a> {
    fn add(&mut self, n: Option<Number<'a>>) {
        let Some(n) = n else {
            self.invalid = true;
            return;
        };
        if self.count > 0 && self.sum.unit != n.unit {
            self.invalid = true
        }
        let scale = n.scale.max(self.sum.scale);
        let Some(value) = self
            .sum
            .scaled(scale)
            .and_then(|v| v.checked_add(n.scaled(scale)?))
        else {
            self.invalid = true;
            return;
        };
        self.sum = Number {
            value,
            scale,
            unit: n.unit,
        };
        self.count += 1;
    }
    fn matches(self, n: Number) -> Option<bool> {
        if self.invalid || self.count < 2 || self.sum.unit != n.unit {
            return None;
        }
        let scale = n.scale.max(self.sum.scale);
        let diff = self.sum.scaled(scale)?.abs_diff(n.scaled(scale)?);
        Some(diff <= if scale == 0 { 0 } else { self.count / 2 })
    }
}
#[derive(Default)]
struct Line<'a> {
    all: Total<'a>,
    subtotals: Total<'a>,
    recent: Total<'a>,
}
impl<'a> Line<'a> {
    fn step(&mut self, c: &Entry<'a>, label: Option<&str>) -> Option<(bool, String)> {
        let n = c.number.filter(|_| !c.merged);
        let Some(label) = label else {
            if !c.raw.trim().is_empty() && c.raw.trim() != "-" {
                self.all.add(n);
                self.recent.add(n)
            }
            return None;
        };
        let recent = std::mem::take(&mut self.recent);
        let sub = label.starts_with("소계");
        if sub {
            self.subtotals.add(n)
        }
        let n = n?;
        let first = if sub { recent } else { self.all };
        let correct = first.matches(n)?
            || !sub && (self.subtotals.matches(n) == Some(true) || recent.matches(n) == Some(true));
        Some((correct, first.sum.display()))
    }
}
struct Entry<'a> {
    raw: &'a str,
    number: Option<Number<'a>>,
    merged: bool,
}
type Pos = (u16, u16);
pub(super) type Issues = BTreeMap<Pos, Vec<Item>>;
fn issue(at: At, pos: Pos, label: &str, c: &Entry, added: String) -> Item {
    Item {
        kind: Kind::Sum,
        severity: Severity::Review,
        at: at.cell(pos.0, pos.1),
        before: String::new(),
        after: String::new(),
        text: text::mask(label, |_, _| {}).chars().take(40).collect(),
        count: 1,
        suggestion: None,
        sum: Some(Sum {
            written: text::mask(c.raw, |_, _| {}),
            added,
        }),
    }
}
fn excluded(header: &str, n: Option<Number>) -> bool {
    if ["평균", "점수", "지수", "단가", "순번", "번호", "연번"]
        .iter()
        .any(|s| header.contains(s))
    {
        return true;
    }
    if header.contains(['율', '률', '%']) || header.contains("구성비") {
        return !n
            .and_then(|v| {
                v.scaled(v.scale.max(1))
                    .zip(10i128.checked_pow(v.scale.max(1) - 1))
            })
            .is_some_and(|(v, k)| {
                994i128.checked_mul(k).is_some_and(|low| v >= low)
                    && v <= 1006i128.saturating_mul(k)
            });
    }
    false
}

pub(super) fn inspect(t: &Table, at: At) -> Issues {
    static LABEL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(합계|총계|소계|계)(\(.*\))?$").unwrap());
    let head = t
        .cells
        .iter()
        .filter(|c| c.row == 0)
        .map(|c| c.row_span)
        .max()
        .unwrap_or(1)
        .max(1);
    let strings: Vec<_> = t
        .cells
        .iter()
        .map(|c| {
            c.paragraphs
                .iter()
                .map(|p| p.text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    let mut rows = BTreeMap::new();
    let mut headers = BTreeMap::new();
    let mut cols = BTreeMap::new();
    let mut first_numeric = u16::MAX;
    let mut blocked = std::collections::BTreeSet::new();
    for (c, raw) in t.cells.iter().zip(&strings) {
        let compact: String = raw.split_whitespace().collect();
        if c.row < head {
            headers
                .entry(c.col)
                .or_insert_with(String::new)
                .push_str(&compact);
            if LABEL.is_match(&compact) {
                cols.insert(c.col, compact);
            }
            continue;
        }
        let number = Number::parse(raw);
        if number.is_some() {
            first_numeric = first_numeric.min(c.col);
        }
        if c.col_span > 1 && number.is_some() {
            blocked.extend(c.col..c.col.saturating_add(c.col_span));
        }
        rows.entry(c.row).or_insert_with(BTreeMap::new).insert(
            c.col,
            Entry {
                raw,
                number,
                merged: c.col_span > 1,
            },
        );
    }
    let mut issues = Issues::new();
    let mut vertical = BTreeMap::new();
    let mut matched = std::collections::BTreeSet::new();
    let mut pending = Vec::new();
    for (row, cells) in rows {
        let label = cells
            .values()
            .take_while(|c| c.number.is_none())
            .map(|c| c.raw.split_whitespace().collect::<String>())
            .find(|s| LABEL.is_match(s));
        let mut horizontal = Line::default();
        // Infer the start across rows so a missing first value is not
        // mistaken for a row heading when other rows have numbers there.
        let mut skip = false;
        for (col, c) in cells {
            let pos = (row, col);
            let header = headers.get(&col).map_or("", String::as_str);
            let line = vertical.entry(col).or_insert_with(Line::default);
            if let Some((false, added)) = line.step(&c, label.as_deref()) {
                if !blocked.contains(&col) && !excluded(header, c.number) {
                    issues.entry(pos).or_default().push(issue(
                        at,
                        pos,
                        label.as_ref().unwrap(),
                        &c,
                        added,
                    ));
                }
            }
            let total = cols.get(&col);
            if col >= first_numeric {
                skip |= excluded(header, c.number);
                if let Some((ok, added)) = horizontal.step(&c, total.map(String::as_str)) {
                    if !skip {
                        if ok {
                            matched.insert(col);
                        } else {
                            pending.push((pos, issue(at, pos, total.unwrap(), &c, added)))
                        }
                    }
                }
            }
        }
    }
    for (pos, item) in pending {
        if matched.contains(&pos.1) {
            issues.entry(pos).or_default().push(item)
        }
    }
    issues
}
