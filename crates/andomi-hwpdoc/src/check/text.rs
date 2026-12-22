// Ending rules adapted from hangeul-gosu 658db25 (MIT, © 2026 유영재).
use super::{
    At, Item,
    Kind::*,
    Report,
    Severity::{self, *},
};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

macro_rules! rx {
    ($p:literal) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($p).unwrap());
        &*RE
    }};
}
fn bounded(s: &str, r: Range<usize>) -> bool {
    !s[..r.start].ends_with(|c: char| c.is_numeric())
        && !s[r.end..].starts_with(|c: char| c.is_numeric())
}
pub(super) fn mask(s: &str, mut hit: impl FnMut(Range<usize>, Severity)) -> String {
    let mut out = String::new();
    let mut last = 0;
    // A rejected candidate can overlap the next number after a hyphen.
    for digits in rx!(r"[0-9]+").find_iter(s) {
        let start = digits.start();
        if start < last || !matches!(digits.len(), 6 | 13) {
            continue;
        }
        let Some(c) = rx!(
            r"^([0-9]{2}(?:0[1-9]|1[0-2])(?:0[1-9]|[12][0-9]|3[01]))(\s?[-–]\s?)?([1-8])[0-9]{6}"
        )
        .captures(&s[start..]) else {
            continue;
        };
        let end = start + c.get(0).unwrap().end();
        if !bounded(s, start..end) {
            continue;
        }
        out.push_str(&s[last..start]);
        let start = out.len();
        out.push_str(&format!("{}-{}******", &c[1], &c[3]));
        hit(
            start..out.len(),
            if c.get(2).is_some() { Fix } else { Review },
        );
        last = end;
    }
    out.push_str(&s[last..]);
    out
}

pub(super) fn inspect(raw: &str, at: At, official: bool, report: &mut Report) {
    let mut hits = Vec::new();
    let masked = mask(raw, |r, sev| {
        hits.push((
            r,
            Rrn,
            sev,
            1,
            if sev == Fix {
                "지우거나 생년월일만 남기세요"
            } else {
                "주민등록번호인지 확인하세요"
            },
        ))
    });
    let s = masked.as_str();
    for m in rx!(r"(?:0|\+82[-. ]?)1[016789][-. ]?[0-9]{3,4}[-. ]?[0-9]{4}").find_iter(s) {
        if bounded(s, m.range()) {
            hits.push((
                m.range(),
                Mobile,
                Review,
                1,
                "공개해도 되는 번호인지 확인하세요",
            ))
        }
    }
    for m in rx!(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").find_iter(s) {
        hits.push((
            m.range(),
            Email,
            Review,
            1,
            "공개해도 되는 주소인지 확인하세요",
        ))
    }
    if !official {
        for (re, msg) in [
            (
                rx!("기대된다|기대됩니다|기대됨|전망된다|전망됩니다"),
                "‘~한다’, ‘~할 수 있다’ 또는 ‘향상’, ‘확산’ 같은 명사형으로",
            ),
            (rx!("시사하는 바가 크|주목할 만하"), "결론을 바로 쓰세요"),
            (
                rx!("라고 (?:할|볼) 수 있(?:다|음|습니다)"),
                "‘~이다’로 바로 쓰세요",
            ),
        ] {
            for m in re.find_iter(s) {
                hits.push((m.range(), Ending, Fix, 1, msg))
            }
        }
    }
    let mut emoji =
        rx!(r".\x{FE0F}|[\x{1F1E6}-\x{1F1FF}\x{1F300}-\x{1FAFF}✅❌❗❓⭐✨⚡⛔]").find_iter(s);
    if let Some(m) = emoji.next() {
        hits.push((m.range(), Emoji, Fix, 1 + emoji.count(), "지우세요"))
    }
    let first = s.len() - s.trim_start().len();
    let mut blanks = rx!(r"○+|\[[^\]\n]{0,14}확인\]").find_iter(s).filter(|m| {
        m.as_str() != "○"
            || m.start() != first
                && s[m.end()..].starts_with(['.', '월', '일', '시', '분', '명', '원', '건', '%'])
    });
    if let Some(m) = blanks.next() {
        hits.push((
            m.range(),
            Unfilled,
            Review,
            1 + blanks.count(),
            "값을 채우거나 항목을 지우세요",
        ))
    }
    hits.sort_by_key(|h| h.0.start);
    for (r, kind, severity, count, msg) in hits {
        let start = s[..r.start]
            .char_indices()
            .rev()
            .nth(15)
            .map_or(0, |(i, _)| i);
        report.push(Item {
            kind,
            severity,
            at,
            count,
            suggestion: Some(msg),
            sum: None,
            before: s[start..r.start].into(),
            text: s[r.clone()].chars().take(40).collect(),
            after: s[r.end..].chars().take(16).collect(),
        });
    }
}
