//! In-memory driver for regression tests. Mock positions count UTF-16 units.
use crate::driver::*;
use std::collections::BTreeMap;
type Result<T> = std::result::Result<T, HwpError>;
type FormatChange = (Range, &'static str, Vec<(&'static str, Value)>);

pub struct MockHwp {
    pub lines: Vec<String>,
    pub selected: Selection,
    pub actions: Vec<&'static str>,
    pub formats: Vec<FormatChange>,
    pub tables: BTreeMap<usize, Vec<Vec<String>>>,
    pub deny_logo: bool,
    cell: Option<usize>,
}
fn len(s: &str) -> i32 {
    s.encode_utf16().count() as i32
}
fn byte(s: &str, offset: i32) -> Result<usize> {
    let mut n = 0;
    for (idx, ch) in s.char_indices() {
        if n == offset {
            return Ok(idx);
        }
        n += ch.len_utf16() as i32;
    }
    (n == offset).then_some(s.len()).ok_or(HwpError::Failed)
}
impl Default for MockHwp {
    fn default() -> Self {
        Self::new("")
    }
}
impl MockHwp {
    pub fn new(text: &str) -> Self {
        Self {
            lines: text.split('\n').map(String::from).collect(),
            selected: Selection::default(),
            actions: vec![],
            formats: vec![],
            tables: BTreeMap::new(),
            deny_logo: false,
            cell: None,
        }
    }
    pub fn select_all(&mut self) {
        let end = ListPos {
            list: 0,
            para: self.lines.len() as i32 - 1,
            pos: self.lines.last().map_or(0, |l| len(l)),
        };
        self.selected.range = Range {
            start: ListPos::default(),
            end,
        }
    }
    fn at(&self) -> usize {
        self.selected.range.start.para as usize
    }
    fn go(&mut self, para: usize, pos: i32) {
        let start = ListPos {
            list: 0,
            para: para as i32,
            pos,
        };
        self.selected.range = Range { start, end: start }
    }
    fn bounds(&self, r: Range) -> Result<(usize, usize)> {
        if r.end < r.start || r.start.list != r.end.list {
            return Err(HwpError::UnsupportedSelection);
        }
        let index = |p: ListPos| {
            byte(
                self.lines.get(p.para as usize).ok_or(HwpError::Failed)?,
                p.pos,
            )
        };
        Ok((index(r.start)?, index(r.end)?))
    }
    fn splice(&mut self, s: &str) -> Result<()> {
        let r = self.selected.range;
        let (a, b) = self.bounds(r)?;
        let i = self.at();
        let j = r.end.para as usize;
        let before = &self.lines[i][..a];
        let after = &self.lines[j][b..];
        let new = format!("{before}{s}{after}");
        let shift = s.matches('\n').count();
        let pos = s
            .rsplit_once('\n')
            .map_or(r.start.pos + len(s), |(_, tail)| len(tail));
        self.tables = std::mem::take(&mut self.tables)
            .into_iter()
            .filter_map(|(k, v)| {
                if k < i || k == i && a > 0 {
                    Some((k, v))
                } else if k > j || k == j && b == 0 {
                    Some((k + shift - (j - i), v))
                } else {
                    None
                }
            })
            .collect();
        self.lines.splice(i..=j, new.split('\n').map(String::from));
        self.go(i + shift, pos);
        Ok(())
    }
}
impl HwpDriver for MockHwp {
    fn status(&mut self) -> Result<HwpStatus> {
        Ok(HwpStatus {
            hwp: HwpState::Connected,
            version: None,
            security_module: false,
        })
    }
    fn selection(&mut self) -> Result<Selection> {
        Ok(self.selected)
    }
    fn paragraph_text(&mut self, at: ParaRef) -> Result<String> {
        self.lines
            .get(at.para as usize)
            .cloned()
            .ok_or(HwpError::Failed)
    }
    fn select(&mut self, r: Range) -> Result<()> {
        self.bounds(r)?;
        self.selected.range = r;
        Ok(())
    }
    fn run(&mut self, action: &'static str) -> Result<()> {
        if !allowed_run(action) {
            return Err(HwpError::Failed);
        }
        self.actions.push(action);
        match action {
            "MoveDocBegin" => self.go(0, 0),
            "MoveDocEnd" => {
                self.select_all();
                self.selected.range.start = self.selected.range.end
            }
            "MoveParaBegin" => self.go(self.at(), 0),
            "MoveSelParaEnd" => self.selected.range.end.pos = len(&self.lines[self.at()]),
            "BreakPage" | "BreakSection" | "BreakPara" => self.splice("\n")?,
            "Delete" => self.splice("")?,
            "TableRightCell" => *self.cell.as_mut().ok_or(HwpError::Failed)? += 1,
            "Close" => self.cell = None,
            _ => {}
        }
        Ok(())
    }
    fn execute(&mut self, action: &'static str, items: &[(&'static str, Value)]) -> Result<()> {
        if !allowed_execute(action, items) {
            return Err(HwpError::Failed);
        }
        self.actions.push(action);
        if action == "TableCreate" {
            let dimension = |key| {
                items
                    .iter()
                    .find_map(|(k, v)| match v {
                        Value::Int(n) if key == *k && (1..=50).contains(n) => Some(*n as usize),
                        _ => None,
                    })
                    .ok_or(HwpError::Failed)
            };
            let rows = dimension("Rows")?;
            let cols = dimension("Cols")?;
            self.splice("\u{fffc}")?;
            self.tables
                .insert(self.at(), vec![vec![String::new(); cols]; rows]);
            self.cell = Some(0);
        } else {
            self.formats
                .push((self.selected.range, action, items.to_vec()));
        }
        Ok(())
    }
    fn insert_text(&mut self, text: &str) -> Result<()> {
        if let Some(idx) = self.cell {
            let i = self.at();
            let t = self.tables.get_mut(&i).ok_or(HwpError::Failed)?;
            let width = t[0].len();
            t.get_mut(idx / width).ok_or(HwpError::Failed)?[idx % width].push_str(text);
            Ok(())
        } else {
            self.splice(text)
        }
    }
    fn insert_picture(&mut self, _: LogoAsset, _: SizeHu) -> Result<()> {
        if self.deny_logo {
            Err(HwpError::SecurityDenied)
        } else {
            self.splice("\u{fffc}")
        }
    }
    fn read_range(&mut self, r: Range) -> Result<Vec<ReadBlock>> {
        let (a, b) = self.bounds(r)?;
        let mut blocks = vec![];
        for k in r.start.para as usize..=r.end.para as usize {
            let line = &self.lines[k];
            let start = if k == r.start.para as usize { a } else { 0 };
            let end = if k == r.end.para as usize {
                b
            } else {
                line.len()
            };
            if let Some(t) = self.tables.get(&k) {
                blocks.push(ReadBlock::Table(t.clone()))
            } else {
                blocks.push(ReadBlock::Paragraph(line[start..end].into()))
            }
        }
        Ok(blocks)
    }
}
