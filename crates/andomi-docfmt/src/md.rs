//! andomi-md v1 parser (§5.1, §5.2). Line based; anything not listed in the
//! dialect is body text. Issues carry only a line number and a code, never
//! the input text.

use serde::{Deserialize, Serialize};

use crate::layout::{ColAlign, Run};
use crate::rules::Rules;

pub const MAX_CHARS: usize = 20_000;
pub const MAX_BLOCKS: usize = 400;
pub const MAX_TABLE_ROWS: usize = 30;
pub const MAX_TABLE_COLS: usize = 10;
pub const MAX_CELL_CHARS: usize = 500;
pub const MAX_ORG_NODES: usize = 40;
pub const MAX_ORG_DEPTH: usize = 4;
pub const ORGCHART_INFO: &str = "조직도";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BulletId {
    L1,
    L2,
    L3,
    L4,
    Note,
    Ref,
}

impl BulletId {
    pub const ALL: [BulletId; 6] = [
        BulletId::L1,
        BulletId::L2,
        BulletId::L3,
        BulletId::L4,
        BulletId::Note,
        BulletId::Ref,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            BulletId::L1 => "l1",
            BulletId::L2 => "l2",
            BulletId::L3 => "l3",
            BulletId::L4 => "l4",
            BulletId::Note => "note",
            BulletId::Ref => "ref",
        }
    }

    pub fn from_id(s: &str) -> Option<BulletId> {
        BulletId::ALL.into_iter().find(|b| b.as_str() == s)
    }

    /// `l1..l4` -> 1..4.
    pub fn depth(self) -> Option<usize> {
        match self {
            BulletId::L1 => Some(1),
            BulletId::L2 => Some(2),
            BulletId::L3 => Some(3),
            BulletId::L4 => Some(4),
            _ => None,
        }
    }

    pub fn from_depth(d: usize) -> BulletId {
        match d {
            0 | 1 => BulletId::L1,
            2 => BulletId::L2,
            3 => BulletId::L3,
            _ => BulletId::L4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrgNode {
    pub name: String,
    pub sub: Option<String>,
    pub children: Vec<OrgNode>,
}

impl OrgNode {
    pub fn leaves(&self) -> usize {
        if self.children.is_empty() {
            1
        } else {
            self.children.iter().map(OrgNode::leaves).sum()
        }
    }

    pub fn depth(&self) -> usize {
        1 + self.children.iter().map(OrgNode::depth).max().unwrap_or(0)
    }
}

/// Parsed blocks. Headings already carry their rendered number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    Title {
        runs: Vec<Run>,
    },
    Heading {
        level: u8,
        number: String,
        runs: Vec<Run>,
    },
    Bullet {
        id: BulletId,
        runs: Vec<Run>,
    },
    Body {
        runs: Vec<Run>,
    },
    Table {
        align: Vec<ColAlign>,
        header: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    OrgChart {
        root: OrgNode,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueCode {
    // errors
    ControlChar,
    TitleNotFirst,
    HeadingOverflow,
    TableShape,
    TableTooLarge,
    CellTooLong,
    OrgchartShape,
    OrgchartTooLarge,
    TooLarge,
    // warnings
    LevelSkip,
    IndentRounded,
    EmptyTableCellRow,
}

impl IssueCode {
    pub fn severity(self) -> Severity {
        match self {
            IssueCode::LevelSkip | IssueCode::IndentRounded | IssueCode::EmptyTableCellRow => {
                Severity::Warning
            }
            _ => Severity::Error,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            IssueCode::ControlChar => "control_char",
            IssueCode::TitleNotFirst => "title_not_first",
            IssueCode::HeadingOverflow => "heading_overflow",
            IssueCode::TableShape => "table_shape",
            IssueCode::TableTooLarge => "table_too_large",
            IssueCode::CellTooLong => "cell_too_long",
            IssueCode::OrgchartShape => "orgchart_shape",
            IssueCode::OrgchartTooLarge => "orgchart_too_large",
            IssueCode::TooLarge => "too_large",
            IssueCode::LevelSkip => "level_skip",
            IssueCode::IndentRounded => "indent_rounded",
            IssueCode::EmptyTableCellRow => "empty_table_cell_row",
        }
    }
}

/// One issue. `line` is 1-based; `0` means the whole input (`too_large` by size).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub line: u32,
    pub severity: Severity,
    pub code: IssueCode,
}

impl Issue {
    fn new(line: usize, code: IssueCode) -> Issue {
        Issue {
            line: line as u32,
            severity: code.severity(),
            code,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    pub headings: u32,
    pub bullets: u32,
    pub tables: u32,
    pub orgcharts: u32,
    pub paragraphs: u32,
}

/// `docs_md_check` result shape (§5.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckResult {
    pub ok: bool,
    pub issues: Vec<Issue>,
    pub stats: Stats,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    /// Blocks are produced even when there are errors (best effort); only
    /// apply them when `ok()`.
    pub blocks: Vec<Block>,
    pub issues: Vec<Issue>,
    pub stats: Stats,
}

impl Parsed {
    pub fn ok(&self) -> bool {
        !self.issues.iter().any(|i| i.severity == Severity::Error)
    }

    pub fn check(&self) -> CheckResult {
        CheckResult {
            ok: self.ok(),
            issues: self.issues.clone(),
            stats: self.stats,
        }
    }
}

/// Inline `**bold**`. Unmatched `**` stays literal. Adjacent runs with the
/// same weight are merged; empty runs dropped.
pub fn parse_inline(text: &str) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("**") {
        let after = &rest[open + 2..];
        match after.find("**") {
            Some(close) if close > 0 => {
                push_run(&mut runs, &rest[..open], false);
                push_run(&mut runs, &after[..close], true);
                rest = &after[close + 2..];
            }
            _ => break,
        }
    }
    push_run(&mut runs, rest, false);
    runs
}

pub(crate) fn push_run(runs: &mut Vec<Run>, text: &str, bold: bool) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if last.bold == bold {
            last.text.push_str(text);
            return;
        }
    }
    runs.push(Run {
        text: text.to_string(),
        bold,
    });
}

fn plain(text: &str) -> Vec<Run> {
    let mut v = Vec::new();
    push_run(&mut v, text, false);
    v
}

/// Normalize line endings and tabs. Returns the lines (without `\n`).
fn normalize(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\t', "    ")
}

pub fn parse(input: &str, rules: &Rules) -> Parsed {
    let mut issues = Vec::new();
    let mut stats = Stats::default();
    if input.chars().count() > MAX_CHARS {
        return Parsed {
            blocks: Vec::new(),
            issues: vec![Issue::new(0, IssueCode::TooLarge)],
            stats,
        };
    }
    let text = normalize(input);
    let lines: Vec<&str> = text.split('\n').collect();

    // Control characters: reported once per line, the line is still parsed.
    for (i, l) in lines.iter().enumerate() {
        if l.chars().any(char::is_control) {
            issues.push(Issue::new(i + 1, IssueCode::ControlChar));
        }
    }

    let schemes = rules.scheme_patterns();
    let mut counters = [0u32; 4];
    let mut last_heading_level = 0usize;
    let mut blocks: Vec<Block> = Vec::new();
    let mut block_lines: Vec<usize> = Vec::new();

    let mut i = 0;
    while i < lines.len() {
        let lineno = i + 1;
        let raw = lines[i].trim_end();
        if raw.trim().is_empty() {
            i += 1;
            continue;
        }

        // Escape: literal body.
        if let Some(rest) = raw.strip_prefix('\\') {
            let t = rest.trim();
            if !t.is_empty() {
                blocks.push(Block::Body { runs: plain(t) });
                block_lines.push(lineno);
                stats.paragraphs += 1;
            }
            i += 1;
            continue;
        }

        // Org chart fence.
        if raw.trim() == format!("```{ORGCHART_INFO}") {
            let start = i;
            let mut j = i + 1;
            while j < lines.len() && lines[j].trim() != "```" {
                j += 1;
            }
            if j >= lines.len() {
                issues.push(Issue::new(lineno, IssueCode::OrgchartShape));
                i = lines.len();
                continue;
            }
            match parse_orgchart(&lines[start + 1..j], start + 2) {
                Ok(root) => {
                    blocks.push(Block::OrgChart { root });
                    block_lines.push(lineno);
                    stats.orgcharts += 1;
                }
                Err(issue) => issues.push(issue),
            }
            i = j + 1;
            continue;
        }

        // Table: a `|` line followed by a separator row.
        if raw.trim_start().starts_with('|')
            && i + 1 < lines.len()
            && is_separator(lines[i + 1].trim())
        {
            let mut j = i + 2;
            while j < lines.len() && lines[j].trim_start().starts_with('|') {
                j += 1;
            }
            let block = parse_table(&lines[i..j], lineno, &mut issues);
            if let Some(b) = block {
                blocks.push(b);
                block_lines.push(lineno);
                stats.tables += 1;
            }
            i = j;
            continue;
        }

        // Title / headings.
        let hashes = raw.bytes().take_while(|b| *b == b'#').count();
        if (1..=5).contains(&hashes) && raw[hashes..].starts_with(' ') {
            let content = raw[hashes..].trim();
            if !content.is_empty() {
                if hashes == 1 {
                    if !blocks.is_empty() {
                        issues.push(Issue::new(lineno, IssueCode::TitleNotFirst));
                    }
                    blocks.push(Block::Title {
                        runs: parse_inline(content),
                    });
                    block_lines.push(lineno);
                } else {
                    let level = hashes - 1; // 1..=4
                    if level > last_heading_level + 1 {
                        issues.push(Issue::new(lineno, IssueCode::LevelSkip));
                    }
                    last_heading_level = level;
                    counters[level - 1] += 1;
                    for c in counters.iter_mut().skip(level) {
                        *c = 0;
                    }
                    let number = match schemes[level - 1].render(counters[level - 1]) {
                        Some(n) => n,
                        None => {
                            issues.push(Issue::new(lineno, IssueCode::HeadingOverflow));
                            String::new()
                        }
                    };
                    blocks.push(Block::Heading {
                        level: level as u8,
                        number,
                        runs: parse_inline(content),
                    });
                    block_lines.push(lineno);
                    stats.headings += 1;
                }
                i += 1;
                continue;
            }
        }

        // Bullets, notes, refs.
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        let body = &raw[indent..];
        if let Some(content) = body.strip_prefix("- ").map(str::trim) {
            if !content.is_empty() {
                let mut depth = indent / 2 + 1;
                if !indent.is_multiple_of(2) || depth > 4 {
                    issues.push(Issue::new(lineno, IssueCode::IndentRounded));
                    depth = depth.min(4);
                }
                blocks.push(Block::Bullet {
                    id: BulletId::from_depth(depth),
                    runs: parse_inline(content),
                });
                block_lines.push(lineno);
                stats.bullets += 1;
                i += 1;
                continue;
            }
        }
        if let Some(content) = body.strip_prefix("* ").map(str::trim) {
            if !content.is_empty() {
                blocks.push(Block::Bullet {
                    id: BulletId::Note,
                    runs: parse_inline(content),
                });
                block_lines.push(lineno);
                stats.bullets += 1;
                i += 1;
                continue;
            }
        }
        if indent == 0 {
            if let Some(content) = body.strip_prefix("※ ").map(str::trim) {
                if !content.is_empty() {
                    blocks.push(Block::Bullet {
                        id: BulletId::Ref,
                        runs: parse_inline(content),
                    });
                    block_lines.push(lineno);
                    stats.bullets += 1;
                    i += 1;
                    continue;
                }
            }
        }

        // Body.
        blocks.push(Block::Body {
            runs: parse_inline(raw.trim()),
        });
        block_lines.push(lineno);
        stats.paragraphs += 1;
        i += 1;
    }

    if blocks.len() > MAX_BLOCKS {
        issues.push(Issue::new(block_lines[MAX_BLOCKS], IssueCode::TooLarge));
    }
    issues.sort_by_key(|i| i.line);
    Parsed {
        blocks,
        issues,
        stats,
    }
}

fn is_separator(line: &str) -> bool {
    if !line.starts_with('|') && !line.contains('|') {
        return false;
    }
    let cells = split_cells(line);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let c = c.trim();
            let core = c.trim_start_matches(':').trim_end_matches(':');
            !core.is_empty() && core.chars().all(|ch| ch == '-') && c.len() - core.len() <= 2
        })
}

/// Split a pipe row. `\|` is a literal pipe; outer pipes are optional.
pub fn split_cells(line: &str) -> Vec<String> {
    let mut s = line.trim();
    if let Some(r) = s.strip_prefix('|') {
        s = r;
    }
    let ends_escaped = s.ends_with("\\|");
    if !ends_escaped {
        if let Some(r) = s.strip_suffix('|') {
            s = r;
        }
    }
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            cur.push('|');
            chars.next();
        } else if c == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn col_align(sep: &str) -> ColAlign {
    let s = sep.trim();
    match (s.starts_with(':'), s.ends_with(':')) {
        (true, true) => ColAlign::Center,
        (true, false) => ColAlign::Left,
        (false, true) => ColAlign::Right,
        (false, false) => ColAlign::Default,
    }
}

fn parse_table(lines: &[&str], first_line: usize, issues: &mut Vec<Issue>) -> Option<Block> {
    let header = split_cells(lines[0]);
    let sep = split_cells(lines[1]);
    let cols = header.len();
    let mut ok = true;
    if sep.len() != cols {
        issues.push(Issue::new(first_line + 1, IssueCode::TableShape));
        ok = false;
    }
    if cols > MAX_TABLE_COLS || lines.len() - 1 > MAX_TABLE_ROWS {
        issues.push(Issue::new(first_line, IssueCode::TableTooLarge));
        return None;
    }
    let align: Vec<ColAlign> = (0..cols)
        .map(|c| sep.get(c).map(|s| col_align(s)).unwrap_or_default())
        .collect();
    let mut rows = Vec::new();
    for (k, l) in lines[2..].iter().enumerate() {
        let lineno = first_line + 2 + k;
        let mut cells = split_cells(l);
        if cells.len() > cols {
            issues.push(Issue::new(lineno, IssueCode::TableShape));
            ok = false;
            continue;
        }
        cells.resize(cols, String::new());
        if cells.iter().all(String::is_empty) {
            issues.push(Issue::new(lineno, IssueCode::EmptyTableCellRow));
        }
        if cells.iter().any(|c| c.chars().count() > MAX_CELL_CHARS) {
            issues.push(Issue::new(lineno, IssueCode::CellTooLong));
            ok = false;
        }
        rows.push(cells);
    }
    if header.iter().any(|c| c.chars().count() > MAX_CELL_CHARS) {
        issues.push(Issue::new(first_line, IssueCode::CellTooLong));
        ok = false;
    }
    ok.then_some(Block::Table {
        align,
        header,
        rows,
    })
}

fn parse_orgchart(lines: &[&str], first_line: usize) -> Result<OrgNode, Issue> {
    // (depth, node) stack building.
    let mut items: Vec<(usize, OrgNode, usize)> = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        let lineno = first_line + k;
        let l = l.trim_end();
        if l.trim().is_empty() {
            continue;
        }
        let indent = l.len() - l.trim_start_matches(' ').len();
        let shape = || Issue::new(lineno, IssueCode::OrgchartShape);
        if indent % 2 != 0 {
            return Err(shape());
        }
        let content = l[indent..].strip_prefix("- ").ok_or_else(shape)?;
        let (name, sub) = match content.split_once('|') {
            Some((n, s)) => (n.trim(), Some(s.trim())),
            None => (content.trim(), None),
        };
        if name.is_empty() || sub.is_some_and(str::is_empty) {
            return Err(shape());
        }
        let depth = indent / 2;
        if depth >= MAX_ORG_DEPTH {
            return Err(Issue::new(lineno, IssueCode::OrgchartTooLarge));
        }
        match items.last() {
            None if depth != 0 => return Err(shape()),
            Some((prev, _, _)) if depth > prev + 1 => return Err(shape()),
            Some(_) if depth == 0 => return Err(shape()), // second root
            _ => {}
        }
        if items.len() >= MAX_ORG_NODES {
            return Err(Issue::new(lineno, IssueCode::OrgchartTooLarge));
        }
        items.push((
            depth,
            OrgNode {
                name: name.to_string(),
                sub: sub.map(str::to_string),
                children: Vec::new(),
            },
            lineno,
        ));
    }
    if items.is_empty() {
        return Err(Issue::new(
            first_line.saturating_sub(1),
            IssueCode::OrgchartShape,
        ));
    }
    // Fold the flat list into a tree.
    let mut stack: Vec<(usize, OrgNode)> = Vec::new();
    for (depth, node, _) in items {
        while stack.last().is_some_and(|(d, _)| *d >= depth) {
            let (_, done) = stack.pop().expect("non-empty");
            stack.last_mut().expect("root stays").1.children.push(done);
        }
        stack.push((depth, node));
    }
    while stack.len() > 1 {
        let (_, done) = stack.pop().expect("non-empty");
        stack.last_mut().expect("root").1.children.push(done);
    }
    Ok(stack.pop().expect("root").1)
}
