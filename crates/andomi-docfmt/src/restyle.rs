//! Decides which paragraphs of an existing document get the bullet format.
//! Only paragraphs that start with a bullet symbol from the rules (after
//! optional leading spaces) followed by one space qualify; numbered items and
//! headings are out of scope (docs/design/rhwp-migration.md §6.3).
use crate::layout::{bullet_style, CharFmt, ParaFmt};
use crate::{revert::strip_bullet, Rules};

pub fn classify(text: &str, r: &Rules) -> Option<(ParaFmt, CharFmt)> {
    let (id, _) = strip_bullet(text.trim_start(), r)?;
    Some(bullet_style(r, Some(id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{load_rules, BulletId};

    #[test]
    fn bullet_paragraphs_only() {
        let r = load_rules(None).rules;
        for id in BulletId::ALL {
            let l = r.level(id);
            let line = format!("{} 내용", l.symbol);
            assert_eq!(
                classify(&line, &r),
                Some(bullet_style(&r, Some(id))),
                "{line}"
            );
            // Leading spaces are ignored.
            assert!(classify(&format!("  {line}"), &r).is_some());
            // The symbol must be followed by a space.
            assert_eq!(classify(&format!("{}내용", l.symbol), &r), None);
        }
        for no in ["", " ", "일반 문단", "1. 번호 항목", "가. 항목"] {
            assert_eq!(classify(no, &r), None, "{no}");
        }
    }
}
