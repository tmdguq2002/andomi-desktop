//! Formatting rules (§4). The embedded default lives in
//! `rules/default.v1.json`; a user file is deep-merged over it, then the
//! result is deserialized strictly and validated. Any failure falls back to
//! the default and reports `RulesSource::UserInvalid`.

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::fmt;

use crate::layout::Align;

pub const RULES_SCHEMA: &str = "andomi.docs-rules/1";
pub const DEFAULT_RULES_JSON: &str = include_str!("../rules/default.v1.json");
/// User rule files larger than this are rejected without parsing.
pub const MAX_USER_RULES_BYTES: usize = 64 * 1024;
/// Status-line text shown when the user file is rejected (§4).
pub const USER_INVALID_WARNING: &str = "서식 파일 오류로 기본값 사용";

/// Ids of the bullet levels, in palette order. The rules file must define each once.
pub const LEVEL_IDS: [&str; 6] = ["l1", "l2", "l3", "l4", "note", "ref"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rules {
    pub schema: String,
    pub name: String,
    pub body: BodyRule,
    pub levels: Vec<LevelRule>,
    pub headings: Headings,
    pub table: TableRule,
    pub cover: CoverRule,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BodyRule {
    pub font: String,
    pub size: f64,
    /// Percent line spacing (160 = 160 %).
    pub line_spacing: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LevelRule {
    pub id: String,
    pub symbol: String,
    pub font: String,
    pub size: f64,
    /// Absolute left indent from the body edge, pt.
    pub left: f64,
    /// Hanging indent (symbol + one space width), pt.
    pub hanging: f64,
    pub prev_spacing: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Headings {
    pub title: TitleRule,
    /// Numbering pattern per heading level, e.g. `["1.", "가.", "1)", "가)"]`.
    pub scheme: Vec<String>,
    pub styles: Vec<HeadingStyle>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TitleRule {
    pub font: String,
    pub size: f64,
    pub bold: bool,
    pub align: Align,
    pub next_spacing: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeadingStyle {
    pub font: String,
    pub size: f64,
    pub bold: bool,
    pub left: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableRule {
    pub font: String,
    pub size: f64,
    pub header_bold: bool,
    /// Only `"page"` in v1.
    pub width_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CoverRule {
    pub title_size: f64,
    pub title_font: String,
    pub subtitle_size: f64,
    pub date_size: f64,
    pub org: String,
    pub org_size: f64,
    pub logo: CoverLogo,
    pub top_margin_mm: f64,
    pub break_after: BreakAfter,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CoverLogo {
    #[serde(rename = "use")]
    pub use_logo: bool,
    pub width_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BreakAfter {
    Page,
    Section,
}

/// Why a rules document was rejected. `path` is a JSON-ish location; the
/// message never echoes user values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesError {
    pub path: String,
    pub reason: &'static str,
}

impl fmt::Display for RulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rules invalid at {}: {}", self.path, self.reason)
    }
}

impl std::error::Error for RulesError {}

fn err(path: impl Into<String>, reason: &'static str) -> RulesError {
    RulesError {
        path: path.into(),
        reason,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RulesSource {
    Default,
    User,
    UserInvalid,
}

#[derive(Debug, Clone)]
pub struct LoadedRules {
    pub rules: Rules,
    pub source: RulesSource,
    /// `Some(USER_INVALID_WARNING)` when the user file was rejected.
    pub warning: Option<&'static str>,
    /// Detail for logs (path + reason only).
    pub error: Option<RulesError>,
}

/// Load rules: `user_json = None` means no user file. A present but invalid
/// file falls back to the default (never an error).
pub fn load_rules(user_json: Option<&str>) -> LoadedRules {
    let Some(user) = user_json else {
        return LoadedRules {
            rules: Rules::default_rules(),
            source: RulesSource::Default,
            warning: None,
            error: None,
        };
    };
    match Rules::from_user_override(user) {
        Ok(rules) => LoadedRules {
            rules,
            source: RulesSource::User,
            warning: None,
            error: None,
        },
        Err(e) => LoadedRules {
            rules: Rules::default_rules(),
            source: RulesSource::UserInvalid,
            warning: Some(USER_INVALID_WARNING),
            error: Some(e),
        },
    }
}

/// Deep merge: objects merge key by key; arrays whose elements are all objects
/// with a string `id` merge by id (user entries override, unknown ids are
/// appended and then rejected by validation); every other value is replaced.
pub fn merge_json(base: &mut Json, over: &Json) {
    match (base, over) {
        (Json::Object(b), Json::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(slot) => merge_json(slot, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (Json::Array(b), Json::Array(o)) if all_have_id(b) && all_have_id(o) => {
            for item in o {
                let id = item.get("id").and_then(Json::as_str);
                match b
                    .iter_mut()
                    .find(|x| x.get("id").and_then(Json::as_str) == id)
                {
                    Some(slot) => merge_json(slot, item),
                    None => b.push(item.clone()),
                }
            }
        }
        (slot, v) => *slot = v.clone(),
    }
}

fn all_have_id(items: &[Json]) -> bool {
    !items.is_empty()
        && items
            .iter()
            .all(|x| x.get("id").and_then(Json::as_str).is_some())
}

impl Rules {
    /// The embedded default. It is validated by tests, so this cannot fail.
    pub fn default_rules() -> Rules {
        Rules::from_json(DEFAULT_RULES_JSON).expect("embedded default rules are valid")
    }

    /// Parse a complete rules document strictly and validate it.
    pub fn from_json(text: &str) -> Result<Rules, RulesError> {
        let rules: Rules =
            serde_json::from_str(text).map_err(|_| err("$", "not a valid rules document"))?;
        rules.validate()?;
        Ok(rules)
    }

    /// Merge a (possibly partial) user document over the default and validate.
    pub fn from_user_override(user: &str) -> Result<Rules, RulesError> {
        if user.len() > MAX_USER_RULES_BYTES {
            return Err(err("$", "file too large"));
        }
        let over: Json = serde_json::from_str(user).map_err(|_| err("$", "not JSON"))?;
        if !over.is_object() {
            return Err(err("$", "not an object"));
        }
        let mut base: Json =
            serde_json::from_str(DEFAULT_RULES_JSON).expect("embedded default is JSON");
        merge_json(&mut base, &over);
        let rules: Rules =
            serde_json::from_value(base).map_err(|_| err("$", "unknown or mistyped field"))?;
        rules.validate()?;
        Ok(rules)
    }

    pub fn validate(&self) -> Result<(), RulesError> {
        if self.schema != RULES_SCHEMA {
            return Err(err("schema", "unsupported schema"));
        }
        check_text("name", &self.name, 100)?;
        check_font("body.font", &self.body.font)?;
        check_size("body.size", self.body.size)?;
        if !(50..=500).contains(&self.body.line_spacing) {
            return Err(err("body.lineSpacing", "out of range 50..=500"));
        }
        if self.levels.len() != LEVEL_IDS.len() {
            return Err(err("levels", "must define l1..l4, note, ref exactly once"));
        }
        for id in LEVEL_IDS {
            if self.levels.iter().filter(|l| l.id == id).count() != 1 {
                return Err(err("levels", "must define l1..l4, note, ref exactly once"));
            }
        }
        for (i, l) in self.levels.iter().enumerate() {
            let p = |f: &str| format!("levels[{i}].{f}");
            let n = l.symbol.chars().count();
            if n == 0
                || n > 3
                || l.symbol
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(err(p("symbol"), "1..3 visible characters"));
            }
            if l.symbol.contains('\\') || l.symbol.contains('#') || l.symbol.contains('|') {
                return Err(err(p("symbol"), "reserved character"));
            }
            check_font(&p("font"), &l.font)?;
            check_size(&p("size"), l.size)?;
            check_len(&p("left"), l.left)?;
            check_len(&p("hanging"), l.hanging)?;
            check_len(&p("prevSpacing"), l.prev_spacing)?;
        }
        for (i, a) in self.levels.iter().enumerate() {
            for b in &self.levels[i + 1..] {
                if a.symbol == b.symbol || a.symbol.starts_with(&b.symbol) {
                    return Err(err("levels", "symbols must be distinct"));
                }
                if b.symbol.starts_with(&a.symbol) {
                    return Err(err("levels", "symbols must be distinct"));
                }
            }
        }
        let h = &self.headings;
        check_font("headings.title.font", &h.title.font)?;
        check_size("headings.title.size", h.title.size)?;
        check_len("headings.title.nextSpacing", h.title.next_spacing)?;
        if h.scheme.len() != 4 {
            return Err(err("headings.scheme", "exactly 4 entries"));
        }
        for (i, s) in h.scheme.iter().enumerate() {
            if NumberPattern::parse(s).is_none() {
                return Err(err(
                    format!("headings.scheme[{i}]"),
                    "needs exactly one counter (1, 가, Ⅰ, ①, a, A)",
                ));
            }
        }
        if h.styles.len() != 4 {
            return Err(err("headings.styles", "exactly 4 entries"));
        }
        for (i, s) in h.styles.iter().enumerate() {
            check_font(&format!("headings.styles[{i}].font"), &s.font)?;
            check_size(&format!("headings.styles[{i}].size"), s.size)?;
            check_len(&format!("headings.styles[{i}].left"), s.left)?;
        }
        check_font("table.font", &self.table.font)?;
        check_size("table.size", self.table.size)?;
        if self.table.width_type != "page" {
            return Err(err("table.widthType", "only \"page\" is supported"));
        }
        let c = &self.cover;
        check_size("cover.titleSize", c.title_size)?;
        check_font("cover.titleFont", &c.title_font)?;
        check_size("cover.subtitleSize", c.subtitle_size)?;
        check_size("cover.dateSize", c.date_size)?;
        check_text("cover.org", &c.org, 100)?;
        check_size("cover.orgSize", c.org_size)?;
        if !(1.0..=200.0).contains(&c.logo.width_mm) {
            return Err(err("cover.logo.widthMm", "out of range 1..=200"));
        }
        if !(0.0..=250.0).contains(&c.top_margin_mm) {
            return Err(err("cover.topMarginMm", "out of range 0..=250"));
        }
        Ok(())
    }

    pub fn level(&self, id: crate::md::BulletId) -> &LevelRule {
        let key = id.as_str();
        self.levels
            .iter()
            .find(|l| l.id == key)
            .expect("validated rules define every level")
    }

    pub fn scheme_patterns(&self) -> Vec<NumberPattern> {
        self.headings
            .scheme
            .iter()
            .map(|s| NumberPattern::parse(s).expect("validated scheme"))
            .collect()
    }

    /// Data for `docs_rules()` (§8).
    pub fn summary(&self) -> RulesSummary {
        RulesSummary {
            name: self.name.clone(),
            levels: LEVEL_IDS
                .iter()
                .map(|id| {
                    let l = self.levels.iter().find(|l| l.id == *id).expect("validated");
                    LevelSummary {
                        id: l.id.clone(),
                        symbol: l.symbol.clone(),
                        font: l.font.clone(),
                        size: l.size,
                    }
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RulesSummary {
    pub name: String,
    pub levels: Vec<LevelSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelSummary {
    pub id: String,
    pub symbol: String,
    pub font: String,
    pub size: f64,
}

fn check_text(path: &str, s: &str, max: usize) -> Result<(), RulesError> {
    let n = s.chars().count();
    if n == 0 || n > max || s.chars().any(char::is_control) {
        return Err(err(path, "empty, too long or control characters"));
    }
    Ok(())
}

fn check_font(path: &str, s: &str) -> Result<(), RulesError> {
    check_text(path, s, 64)
}

fn check_size(path: &str, v: f64) -> Result<(), RulesError> {
    if !(v.is_finite() && (1.0..=200.0).contains(&v)) {
        return Err(err(path, "size out of range 1..=200 pt"));
    }
    Ok(())
}

fn check_len(path: &str, v: f64) -> Result<(), RulesError> {
    if !(v.is_finite() && (0.0..=200.0).contains(&v)) {
        return Err(err(path, "length out of range 0..=200 pt"));
    }
    Ok(())
}

// ---------------------------------------------------------------- numbering

/// Counter kinds supported in `headings.scheme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counter {
    /// 1, 2, 3 … (unbounded)
    Arabic,
    /// 가 나 다 … 하 (14)
    Hangul,
    /// Ⅰ Ⅱ … Ⅻ (12)
    Roman,
    /// ① … ⑳ (20)
    Circled,
    /// a … z (26)
    LatinLower,
    /// A … Z (26)
    LatinUpper,
}

pub const HANGUL_SEQ: [char; 14] = [
    '가', '나', '다', '라', '마', '바', '사', '아', '자', '차', '카', '타', '파', '하',
];

impl Counter {
    fn from_marker(c: char) -> Option<Counter> {
        match c {
            '1' => Some(Counter::Arabic),
            '가' => Some(Counter::Hangul),
            'Ⅰ' => Some(Counter::Roman),
            '①' => Some(Counter::Circled),
            'a' => Some(Counter::LatinLower),
            'A' => Some(Counter::LatinUpper),
            _ => None,
        }
    }

    /// Largest representable value, `None` if unbounded.
    pub fn max(self) -> Option<u32> {
        match self {
            Counter::Arabic => None,
            Counter::Hangul => Some(14),
            Counter::Roman => Some(12),
            Counter::Circled => Some(20),
            Counter::LatinLower | Counter::LatinUpper => Some(26),
        }
    }

    /// Render `n` (1-based). Returns `None` on overflow.
    pub fn render(self, n: u32) -> Option<String> {
        if n == 0 || self.max().is_some_and(|m| n > m) {
            return None;
        }
        let i = n - 1;
        Some(match self {
            Counter::Arabic => n.to_string(),
            Counter::Hangul => HANGUL_SEQ[i as usize].to_string(),
            Counter::Roman => char::from_u32(0x2160 + i)?.to_string(),
            Counter::Circled => char::from_u32(0x2460 + i)?.to_string(),
            Counter::LatinLower => char::from_u32('a' as u32 + i)?.to_string(),
            Counter::LatinUpper => char::from_u32('A' as u32 + i)?.to_string(),
        })
    }

    /// Length in bytes of a counter value at the start of `s`, if any.
    fn match_prefix(self, s: &str) -> Option<usize> {
        let first = s.chars().next()?;
        match self {
            Counter::Arabic => {
                let n = s.bytes().take_while(u8::is_ascii_digit).count();
                (n > 0 && n <= 4).then_some(n)
            }
            Counter::Hangul => HANGUL_SEQ.contains(&first).then(|| first.len_utf8()),
            Counter::Roman => ('\u{2160}'..='\u{216B}')
                .contains(&first)
                .then(|| first.len_utf8()),
            Counter::Circled => ('\u{2460}'..='\u{2473}')
                .contains(&first)
                .then(|| first.len_utf8()),
            Counter::LatinLower => first.is_ascii_lowercase().then_some(1),
            Counter::LatinUpper => first.is_ascii_uppercase().then_some(1),
        }
    }
}

/// A numbering pattern such as `"1."` or `"(가)"`: prefix + counter + suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberPattern {
    pub prefix: String,
    pub counter: Counter,
    pub suffix: String,
}

impl NumberPattern {
    pub fn parse(s: &str) -> Option<NumberPattern> {
        if s.is_empty() || s.chars().count() > 8 || s.chars().any(char::is_whitespace) {
            return None;
        }
        let mut found = None;
        for (i, c) in s.char_indices() {
            if let Some(k) = Counter::from_marker(c) {
                if found.is_some() {
                    return None;
                }
                found = Some((i, c.len_utf8(), k));
            }
        }
        let (i, len, counter) = found?;
        let prefix = &s[..i];
        let suffix = &s[i + len..];
        let bad = |t: &str| {
            t.chars()
                .any(|c| c.is_alphanumeric() || c == '\\' || c == '#' || c == '|')
        };
        if bad(prefix) || bad(suffix) {
            return None;
        }
        Some(NumberPattern {
            prefix: prefix.to_string(),
            counter,
            suffix: suffix.to_string(),
        })
    }

    pub fn render(&self, n: u32) -> Option<String> {
        Some(format!(
            "{}{}{}",
            self.prefix,
            self.counter.render(n)?,
            self.suffix
        ))
    }

    /// If `s` starts with this pattern followed by whitespace, return the rest
    /// with the whitespace removed.
    pub fn strip<'a>(&self, s: &'a str) -> Option<&'a str> {
        let s1 = s.strip_prefix(self.prefix.as_str())?;
        let n = self.counter.match_prefix(s1)?;
        let s2 = s1[n..].strip_prefix(self.suffix.as_str())?;
        if !s2.starts_with(char::is_whitespace) {
            return None;
        }
        let rest = s2.trim_start();
        (!rest.is_empty()).then_some(rest)
    }
}
