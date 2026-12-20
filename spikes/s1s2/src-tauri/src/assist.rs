//! Tauri-free helpers for the chat: schedule requests in plain Korean and
//! reminder timing. Everything EXAONE returns is checked here before the user
//! sees it in a confirmation card.
use jiff::civil::{Date, Time};
use jiff::{Timestamp, ToSpan, Zoned};
use serde::Serialize;
use serde_json::Value;

pub const ZONE: &str = "Asia/Seoul";
/// Title suffix the chat card adds to all-day entries (see trial.js).
pub const ALL_DAY: &str = " (종일)";
const MAX_TITLE: usize = 100;

/// Proposed schedule shown in the confirmation card. Times are Seoul time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub title: String,
    /// `YYYY-MM-DD`
    pub date: String,
    /// `HH:MM`; `None` for all-day entries.
    pub start: Option<String>,
    pub end: Option<String>,
    pub all_day: bool,
}

const ACTIONS: [&str; 8] = [
    "등록",
    "추가",
    "잡아",
    "넣어",
    "예약",
    "기록해",
    "저장해",
    "만들어",
];
const WHEN: [&str; 12] = [
    "오늘",
    "내일",
    "모레",
    "글피",
    "다음 주",
    "다음주",
    "이번 주",
    "이번주",
    "요일",
    "오전",
    "오후",
    "정오",
];

/// Local pre-filter: only messages that ask to add something and mention a
/// day or time go through the extraction prompt. Everything else is a plain
/// chat request, so ordinary questions cost no extra call.
pub fn wants_schedule(message: &str) -> bool {
    let compact: String = message.split_whitespace().collect::<Vec<_>>().join(" ");
    if !ACTIONS.iter().any(|a| compact.contains(a)) {
        return false;
    }
    if WHEN.iter().any(|w| compact.contains(w)) {
        return true;
    }
    // A number directly followed by 일, 시 or 월 ("18일", "13 시", "3월").
    let chars: Vec<char> = compact.chars().collect();
    chars.iter().enumerate().any(|(i, c)| {
        c.is_ascii_digit()
            && chars[i + 1..]
                .iter()
                .find(|n| **n != ' ')
                .is_some_and(|n| matches!(n, '일' | '시' | '월'))
    })
}

fn weekday(date: Date) -> &'static str {
    ["월", "화", "수", "목", "금", "토", "일"][date.weekday().to_monday_zero_offset() as usize]
}

/// One request that decides the intent, extracts the fields and, for the
/// chat (`chat == true`), also answers anything that is not a schedule, so a
/// message never needs a second request.
pub fn extraction_prompt(message: &str, now: &Zoned, chat: bool) -> String {
    let today = now.date();
    let other = if chat {
        "일정 등록 요청이 아니면 JSON을 쓰지 말고 사용자 문장에 대한 일반 답변만 한국어로 쓴다."
    } else {
        "일정 등록 요청이 아니면 {\"intent\":\"chat\"}만 출력한다."
    };
    format!(
        "너는 일정 등록 요청을 해석하는 도구다. 오늘은 {today} ({}요일), 현재 시각은 {}, 시간대는 {ZONE}이다.\n\
         아래 [사용자 문장]이 새 일정을 등록해 달라는 요청이면 JSON 객체 하나만 출력한다. 설명, 코드 블록, 다른 글자는 쓰지 않는다.\n\
         {{\"intent\":\"schedule\",\"title\":\"일정 제목\",\"date\":\"YYYY-MM-DD\",\"start\":\"HH:MM\",\"end\":null,\"allDay\":false}}\n\
         규칙:\n\
         - 연도나 월을 말하지 않았으면 오늘 이후 가장 가까운 날짜로 정한다(오늘 포함).\n\
         - 시각은 24시간제 HH:MM으로 쓴다. \"오후 1시\"와 \"13시\"는 13:00이다.\n\
         - 시각을 말하지 않았으면 \"allDay\":true, \"start\":null로 쓴다.\n\
         - 끝나는 시각을 말했을 때만 \"end\"에 HH:MM을 쓰고, 아니면 null로 쓴다.\n\
         - 제목은 사용자가 말한 일정 이름만 짧게 쓴다(날짜, 시각, '등록' 같은 말은 빼고).\n\
         {other}\n\
         [사용자 문장]\n{message}",
        weekday(today),
        now.strftime("%H:%M"),
    )
}

/// What one extraction reply means.
#[derive(Debug, PartialEq, Eq)]
pub enum Extracted {
    Schedule(Draft),
    /// A plain answer (only asked for in the chat prompt).
    Chat(String),
    /// JSON that is not a valid schedule, or an empty reply.
    Unclear,
}

/// Some models preface a schedule object with prose. Keep malformed intent
/// objects out of chat and validate the entire object before showing a card.
pub fn read_extraction(reply: &str, today: Date) -> Extracted {
    let text = reply.trim();
    let json = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .unwrap_or(text)
        .trim_start();
    if json.starts_with('{') || (json.contains('{') && json.contains(r#""intent""#)) {
        return parse_draft(text, today).map_or(Extracted::Unclear, Extracted::Schedule);
    }
    if text.is_empty() {
        Extracted::Unclear
    } else {
        Extracted::Chat(text.to_owned())
    }
}

fn hhmm(value: &Value) -> Result<Option<Time>, ()> {
    match value {
        Value::Null => Ok(None),
        Value::String(s) => {
            let b = s.as_bytes();
            if b.len() != 5
                || b[2] != b':'
                || !b
                    .iter()
                    .enumerate()
                    .all(|(i, c)| i == 2 || c.is_ascii_digit())
            {
                return Err(());
            }
            let (h, m): (i8, i8) = (s[..2].parse().map_err(drop)?, s[3..].parse().map_err(drop)?);
            Time::new(h, m, 0, 0).map(Some).map_err(drop)
        }
        _ => Err(()),
    }
}

/// Parses the model reply. `None` means "treat the message as normal chat":
/// not a schedule, malformed JSON, unknown fields or values out of range.
pub fn parse_draft(reply: &str, today: Date) -> Option<Draft> {
    let text = reply.trim();
    // `get` also rejects a `}` that comes before the first `{`.
    let json = text.get(text.find('{')?..=text.rfind('}')?)?;
    let Value::Object(map) = serde_json::from_str::<Value>(json).ok()? else {
        return None;
    };
    const KNOWN: [&str; 6] = ["intent", "title", "date", "start", "end", "allDay"];
    if map.keys().any(|k| !KNOWN.contains(&k.as_str())) || map.get("intent")? != "schedule" {
        return None;
    }
    let title = map.get("title")?.as_str()?.trim().to_owned();
    if title.is_empty() || title.chars().count() > MAX_TITLE || title.chars().any(char::is_control)
    {
        return None;
    }
    let date_text = map.get("date")?.as_str()?;
    let shape = date_text.len() == 10
        && date_text.bytes().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
    let date: Date = if shape {
        date_text.parse().ok()?
    } else {
        return None;
    };
    if date < today.checked_sub(1.year()).ok()? || date > today.checked_add(5.years()).ok()? {
        return None;
    }
    let all_day = match map.get("allDay") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        _ => return None,
    };
    let start = hhmm(map.get("start").unwrap_or(&Value::Null)).ok()?;
    let end = hhmm(map.get("end").unwrap_or(&Value::Null)).ok()?;
    let (start, end) = if all_day {
        (None, None)
    } else {
        let start = start?;
        if end.is_some_and(|e| e <= start) {
            return None;
        }
        (Some(start), end)
    };
    let fmt = |t: Time| t.strftime("%H:%M").to_string();
    Some(Draft {
        title,
        date: date.to_string(),
        start: start.map(fmt),
        end: end.map(fmt),
        all_day,
    })
}

/// A schedule as the reminder thread sees it (from an unlocked vault view).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upcoming {
    pub id: String,
    pub title: String,
    pub start_at: String,
}

/// FNV-1a: stable across Rust versions and reveals neither the id nor the time.
pub fn reminder_key(item: &Upcoming) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in item.id.bytes().chain(*b"@").chain(item.start_at.bytes()) {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Reminders to show now: the alert time (`minutes` before the start) has
/// come, the schedule has not started more than a minute ago and this one was
/// not shown before. All-day entries (stored at 00:00 with the `ALL_DAY`
/// title suffix) get no reminder. Returns the item and the whole minutes left.
pub fn due<'a>(
    now: Timestamp,
    items: &'a [Upcoming],
    minutes: u32,
    fired: &[String],
) -> Vec<(&'a Upcoming, i64)> {
    items
        .iter()
        .filter_map(|item| {
            if item.title.ends_with(ALL_DAY) {
                return None;
            }
            let start: Timestamp = item.start_at.parse().ok()?;
            let alert = start
                .checked_sub((i64::from(minutes) * 60).seconds())
                .ok()?;
            let late = start.checked_add(60.seconds()).ok()?;
            if now < alert || now >= late || fired.contains(&reminder_key(item)) {
                return None;
            }
            let left = (start.as_second() - now.as_second()).max(0);
            Some((item, (left + 59) / 60))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn prefilter_needs_an_action_and_a_time() {
        for yes in [
            "18일 13시에 주간회의 일정 등록해줘",
            "내일 오후 3시 회의 잡아줘",
            "12월 24일 송년회 추가해 줘",
            "금요일에 보고 일정 넣어줘",
            "3 시에 면담 예약",
        ] {
            assert!(wants_schedule(yes), "{yes}");
        }
        for no in [
            "회의 준비하는 방법 알려줘",
            "등록 절차가 궁금해",
            "18일에 뭐 하면 좋을까",
            "보고서 요약해줘",
        ] {
            assert!(!wants_schedule(no), "{no}");
        }
    }

    #[test]
    fn prompt_carries_today_weekday_time_and_zone() {
        let now = date(2026, 12, 19).at(1, 5, 0, 0).in_tz(ZONE).unwrap();
        let p = extraction_prompt("18일 13시에 주간회의 일정 등록해줘", &now, true);
        assert!(p.contains("일반 답변만"));
        assert!(extraction_prompt("x", &now, false).contains(r#"{"intent":"chat"}만"#));
        assert!(p.contains("2026-12-19 (토요일)"));
        assert!(p.contains("01:05"));
        assert!(p.contains("Asia/Seoul"));
        assert!(p.ends_with("[사용자 문장]\n18일 13시에 주간회의 일정 등록해줘"));
    }

    #[test]
    fn strict_parsing() {
        let today = date(2026, 12, 19);
        let ok = r#"{"intent":"schedule","title":" 주간회의 ","date":"2027-01-18","start":"13:00","end":null,"allDay":false}"#;
        assert_eq!(
            parse_draft(ok, today),
            Some(Draft {
                title: "주간회의".into(),
                date: "2027-01-18".into(),
                start: Some("13:00".into()),
                end: None,
                all_day: false
            })
        );
        // Code fences and surrounding words are tolerated; the object is not.
        assert!(parse_draft(&format!("```json\n{ok}\n```"), today).is_some());
        let with_end = r#"{"intent":"schedule","title":"교육","date":"2026-12-22","start":"09:30","end":"11:00"}"#;
        assert_eq!(
            parse_draft(with_end, today).unwrap().end.as_deref(),
            Some("11:00")
        );
        let all_day = r#"{"intent":"schedule","title":"워크숍","date":"2026-12-24","start":null,"allDay":true}"#;
        let d = parse_draft(all_day, today).unwrap();
        assert!(d.all_day && d.start.is_none());
        for bad in [
            r#"{"intent":"chat"}"#,
            "일정이 아닙니다",
            r#"{"intent":"schedule","title":"","date":"2026-12-22","start":"09:00"}"#,
            r#"{"intent":"schedule","title":"a","date":"2026-02-30","start":"09:00"}"#,
            r#"{"intent":"schedule","title":"a","date":"2026-12-22","start":"9:00"}"#,
            r#"{"intent":"schedule","title":"a","date":"2026-12-22","start":"24:00"}"#,
            r#"{"intent":"schedule","title":"a","date":"2026-12-22"}"#,
            r#"{"intent":"schedule","title":"a","date":"2026-12-22","start":"10:00","end":"09:00"}"#,
            r#"{"intent":"schedule","title":"a","date":"2026/12/22","start":"10:00"}"#,
            r#"{"intent":"schedule","title":"a","date":"2040-12-22","start":"10:00"}"#,
            r#"{"intent":"schedule","title":"a","date":"2026-12-22","start":"10:00","url":"x"}"#,
            r#"{"intent":"schedule","title":"a\u0007","date":"2026-12-22","start":"10:00"}"#,
            r#"{"intent":"schedule","title":"a","date":"2026-12-22","start":"10:00","allDay":"no"}"#,
            r#"["schedule"]"#,
        ] {
            assert_eq!(parse_draft(bad, today), None, "{bad}");
        }
        let long = format!(
            r#"{{"intent":"schedule","title":"{}","date":"2026-12-22","start":"10:00"}}"#,
            "가".repeat(101)
        );
        assert_eq!(parse_draft(&long, today), None);
    }

    #[test]
    fn one_reply_is_a_schedule_an_answer_or_unclear() {
        let today = date(2026, 12, 19);
        let ok = r#"{"intent":"schedule","title":"회의","date":"2026-12-22","start":"13:00"}"#;
        assert!(matches!(read_extraction(ok, today), Extracted::Schedule(_)));
        assert!(matches!(
            read_extraction(&format!("일정을 정리했어요.\n```json\n{ok}\n```"), today),
            Extracted::Schedule(_)
        ));
        assert_eq!(
            read_extraction(r#"확인하세요. {"intent":"schedule"}"#, today),
            Extracted::Unclear
        );
        assert!(matches!(
            read_extraction(&format!("```json\n{ok}\n```"), today),
            Extracted::Schedule(_)
        ));
        assert_eq!(
            read_extraction(" 18일은 금요일이에요. ", today),
            Extracted::Chat("18일은 금요일이에요.".into())
        );
        for unclear in [
            r#"{"intent":"chat"}"#,
            r#"{"intent":"schedule","title":""}"#,
            "  ",
            "{",
        ] {
            assert_eq!(
                read_extraction(unclear, today),
                Extracted::Unclear,
                "{unclear}"
            );
        }
    }

    #[test]
    fn closing_brace_before_opening_brace_is_not_a_panic() {
        let today = date(2026, 12, 19);
        for reply in [
            "} 일정 {",
            "}{",
            "}",
            "{",
            "끝} 그리고 {\"intent\":\"schedule\"",
        ] {
            assert_eq!(parse_draft(reply, today), None, "{reply}");
        }
    }

    #[test]
    fn reminders_fire_once_inside_the_window() {
        let item = Upcoming {
            id: "6f1c2f9e-3a52-4b8e-9d7e-2f0c6a1b5c3d".into(),
            title: "주간회의".into(),
            start_at: "2026-12-19T13:00:00+09:00".into(),
        };
        let items = [item.clone()];
        let at = |h: i8, m: i8, s: i8| {
            date(2026, 12, 19)
                .at(h, m, s, 0)
                .in_tz(ZONE)
                .unwrap()
                .timestamp()
        };
        assert!(due(at(12, 49, 59), &items, 10, &[]).is_empty());
        assert_eq!(due(at(12, 50, 0), &items, 10, &[])[0].1, 10);
        assert_eq!(due(at(12, 55, 30), &items, 10, &[])[0].1, 5);
        // On time (0 minutes) and one minute of grace after the start.
        assert_eq!(due(at(13, 0, 0), &items, 0, &[])[0].1, 0);
        assert_eq!(due(at(13, 0, 59), &items, 0, &[]).len(), 1);
        assert!(due(at(13, 1, 0), &items, 0, &[]).is_empty());
        // Already shown: never again, also after a restart.
        let fired = vec![reminder_key(&item)];
        assert!(due(at(12, 55, 0), &items, 10, &fired).is_empty());
        // Moving the schedule gives it a new key.
        let moved = Upcoming {
            start_at: "2026-12-19T14:00:00+09:00".into(),
            ..item.clone()
        };
        assert_ne!(reminder_key(&moved), reminder_key(&item));
        assert_eq!(reminder_key(&item).len(), 16);
        assert!(!reminder_key(&item).contains("2026"));
        // All-day entries sit at 00:00 and are never reminded.
        let all_day = [Upcoming {
            title: "워크숍 (종일)".into(),
            start_at: "2026-12-20T00:00:00+09:00".into(),
            ..item.clone()
        }];
        let midnight = date(2026, 12, 20)
            .at(0, 0, 0, 0)
            .in_tz(ZONE)
            .unwrap()
            .timestamp();
        assert!(due(midnight, &all_day, 0, &[]).is_empty());
    }
}
