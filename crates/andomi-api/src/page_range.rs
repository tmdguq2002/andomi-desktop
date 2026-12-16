//! Page range parser for `pdf-split` (`"1-3,5,7-"`, architecture.md §7.3).
//!
//! Grammar: comma-separated items, each `N`, `N-M` or `N-` (to the last page). Pages are
//! 1-based and ranges inclusive. Whitespace around numbers, `-` and `,` is ignored. The order
//! of the items is kept, and so are repeated and overlapping pages: `1-3,3-5` puts page 3
//! into both parts. Anything else is an error, nothing is silently corrected.

use std::fmt;

use crate::{ErrorCode, JobError};

/// Most pages one input may select, counting repeats. A longer document raises the limit to its
/// own page count.
pub const MAX_SELECTED_PAGES: u32 = 10_000;

/// Inclusive, 1-based. Displays as `1-3`, or `5` for a single page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PageRange {
    start: u32,
    end: u32,
}

impl PageRange {
    /// `None` unless `1 <= start <= end`.
    pub fn new(start: u32, end: u32) -> Option<Self> {
        (1 <= start && start <= end).then_some(Self { start, end })
    }

    pub fn start(self) -> u32 {
        self.start
    }

    pub fn end(self) -> u32 {
        self.end
    }
}

impl fmt::Display for PageRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.start == self.end {
            write!(f, "{}", self.start)
        } else {
            write!(f, "{}-{}", self.start, self.end)
        }
    }
}

/// `item` is the offending part of the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageRangeError {
    /// Empty or whitespace only.
    Empty,
    Syntax {
        item: String,
    },
    /// Page 0.
    Zero {
        item: String,
    },
    /// `5-3`
    Reversed {
        item: String,
    },
    OutOfRange {
        item: String,
        total_pages: u32,
    },
    /// All items together select more pages than allowed.
    TooManyPages {
        limit: u32,
    },
}

impl fmt::Display for PageRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("쪽 범위를 입력해 주세요"),
            Self::Syntax { item } => write!(f, "쪽 범위를 읽을 수 없어요: \"{item}\""),
            Self::Zero { item } => write!(f, "쪽 번호는 1부터 시작해요: \"{item}\""),
            Self::Reversed { item } => {
                write!(f, "쪽 범위는 작은 번호부터 적어 주세요: \"{item}\"")
            }
            Self::OutOfRange { item, total_pages } => {
                write!(f, "이 문서는 {total_pages}쪽까지 있어요: \"{item}\"")
            }
            Self::TooManyPages { limit } => {
                write!(f, "한 번에 {limit}쪽까지만 만들 수 있어요")
            }
        }
    }
}

impl std::error::Error for PageRangeError {}

impl From<PageRangeError> for JobError {
    fn from(error: PageRangeError) -> Self {
        JobError {
            code: ErrorCode::OptionInvalid,
            message: error.to_string(),
            hint: Some("예: 1-3, 5, 7-".to_owned()),
            detail: None,
            retryable: false,
            input_path: None,
        }
    }
}

/// Parses `input` for a document with `total_pages` pages.
pub fn parse_page_ranges(input: &str, total_pages: u32) -> Result<Vec<PageRange>, PageRangeError> {
    if input.trim().is_empty() {
        return Err(PageRangeError::Empty);
    }
    let ranges = input
        .split(',')
        .map(|item| parse_item(item.trim(), total_pages))
        .collect::<Result<Vec<_>, _>>()?;

    // Stops inputs like "1-,1-,1-,..." from producing endless output.
    let limit = MAX_SELECTED_PAGES.max(total_pages);
    let selected: u64 = ranges
        .iter()
        .map(|range| u64::from(range.end - range.start) + 1)
        .sum();
    if selected > u64::from(limit) {
        return Err(PageRangeError::TooManyPages { limit });
    }
    Ok(ranges)
}

fn parse_item(item: &str, total_pages: u32) -> Result<PageRange, PageRangeError> {
    let owned = || item.to_owned();
    let number = |text: &str| -> Result<u32, PageRangeError> {
        let text = text.trim();
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(PageRangeError::Syntax { item: owned() });
        }
        // Only digits are left, so a parse failure means overflow: larger than any document.
        text.parse().map_err(|_| PageRangeError::OutOfRange {
            item: owned(),
            total_pages,
        })
    };

    let (start, end) = match item.split_once('-') {
        None => {
            let page = number(item)?;
            (page, Some(page))
        }
        Some((start, end)) if end.trim().is_empty() => (number(start)?, None),
        Some((start, end)) => (number(start)?, Some(number(end)?)),
    };
    if start == 0 || end == Some(0) {
        return Err(PageRangeError::Zero { item: owned() });
    }
    if end.is_some_and(|end| end < start) {
        return Err(PageRangeError::Reversed { item: owned() });
    }
    let end = end.unwrap_or(total_pages);
    if start > total_pages || end > total_pages {
        return Err(PageRangeError::OutOfRange {
            item: owned(),
            total_pages,
        });
    }
    Ok(PageRange { start, end })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &str, total: u32) -> Result<String, PageRangeError> {
        parse_page_ranges(input, total).map(|ranges| {
            ranges
                .iter()
                .map(|r| format!("{}..{}", r.start(), r.end()))
                .collect::<Vec<_>>()
                .join(" ")
        })
    }

    #[test]
    fn accepts_the_documented_syntax() {
        assert_eq!(parse("1-3,5,7-", 12).unwrap(), "1..3 5..5 7..12");
        assert_eq!(parse("1-3, 5, 7-", 12).unwrap(), "1..3 5..5 7..12");
        assert_eq!(parse(" 1 - 3 ,\t5 , 7 - ", 12).unwrap(), "1..3 5..5 7..12");
        assert_eq!(parse("12", 12).unwrap(), "12..12");
        assert_eq!(parse("12-", 12).unwrap(), "12..12");
        assert_eq!(parse("3-3", 12).unwrap(), "3..3");
        assert_eq!(parse("01-02", 12).unwrap(), "1..2");
    }

    #[test]
    fn keeps_the_requested_order() {
        assert_eq!(parse("7-9,1-2", 12).unwrap(), "7..9 1..2");
    }

    #[test]
    fn rejects_empty_and_whitespace() {
        for input in ["", " ", "\t \n", "\u{3000}"] {
            assert_eq!(parse(input, 12), Err(PageRangeError::Empty), "{input:?}");
        }
    }

    #[test]
    fn rejects_bad_syntax() {
        for input in [
            "a", "1,,3", "1,", ",1", "-", "-3", "1-2-3", "1 2", "+1", "1.5", "1~3", "1–3", "１",
            "1，2", "1;2",
        ] {
            let result = parse(input, 12);
            assert!(
                matches!(result, Err(PageRangeError::Syntax { .. })),
                "{input:?}: {result:?}"
            );
        }
    }

    #[test]
    fn rejects_zero() {
        for input in ["0", "0-3", "3-0", "0-", "1,0", "00"] {
            let result = parse(input, 12);
            assert!(
                matches!(result, Err(PageRangeError::Zero { .. })),
                "{input:?}: {result:?}"
            );
        }
    }

    #[test]
    fn rejects_reversed() {
        assert_eq!(
            parse("1,5-3", 12),
            Err(PageRangeError::Reversed { item: "5-3".into() })
        );
    }

    #[test]
    fn rejects_pages_after_the_end() {
        for input in ["13", "1-13", "13-", "99999999999999999999", "1-4294967296"] {
            let result = parse(input, 12);
            assert!(
                matches!(
                    result,
                    Err(PageRangeError::OutOfRange {
                        total_pages: 12,
                        ..
                    })
                ),
                "{input:?}: {result:?}"
            );
        }
        assert!(parse("1", 0).is_err());
        assert!(parse("1-", 0).is_err());
    }

    #[test]
    fn rejects_overflow_even_for_the_largest_document() {
        assert_eq!(
            parse("4294967295", u32::MAX).unwrap(),
            "4294967295..4294967295"
        );
        for input in ["4294967296", "1-4294967296", "4294967296-"] {
            assert_eq!(
                parse(input, u32::MAX),
                Err(PageRangeError::OutOfRange {
                    item: input.into(),
                    total_pages: u32::MAX,
                })
            );
        }
    }

    #[test]
    fn keeps_duplicates_and_overlaps() {
        assert_eq!(parse("1-3,3", 12).unwrap(), "1..3 3..3");
        assert_eq!(parse("1-3,3-5", 12).unwrap(), "1..3 3..5");
        assert_eq!(parse("1,1,2", 12).unwrap(), "1..1 1..1 2..2");
        assert_eq!(parse("5,1-", 6).unwrap(), "5..5 1..6");
    }

    #[test]
    fn limits_the_number_of_selected_pages() {
        let error = |limit| Err(PageRangeError::TooManyPages { limit });
        // Short document: 10,000 pages in total.
        let hundred_times = vec!["1-"; 100].join(",");
        assert!(parse(&hundred_times, 100).is_ok());
        assert_eq!(parse(&format!("{hundred_times},1"), 100), error(10_000));
        // Long document: every page once.
        assert!(parse("1-", 10_001).is_ok());
        assert_eq!(parse("1-,1", 10_001), error(10_001));
        // The sum does not fit into u32.
        assert_eq!(parse("1-,1-", u32::MAX), error(u32::MAX));
        let job_error = JobError::from(parse_page_ranges("1-,1", 10_001).unwrap_err());
        assert_eq!(job_error.code, ErrorCode::OptionInvalid);
    }

    #[test]
    fn maps_to_option_invalid() {
        let error = JobError::from(parse_page_ranges("5-3", 12).unwrap_err());
        assert_eq!(error.code, ErrorCode::OptionInvalid);
        assert_eq!(
            error.message,
            "쪽 범위는 작은 번호부터 적어 주세요: \"5-3\""
        );
    }
}
