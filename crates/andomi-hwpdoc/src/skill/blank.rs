//! Split only direct run text. XML offsets keep nested tables and controls intact.
use super::{Result, BAD};
use std::collections::BTreeMap;

pub(super) fn apply(header: &mut String, sections: &mut [String]) -> Result<()> {
    if !sections.iter().any(|s| s.contains("○○")) {
        return Ok(());
    }
    let props: BTreeMap<usize, _> = rx!(r#"(?s)<hh:charPr id="(\d+)"[^>]*>.*?</hh:charPr>"#)
        .captures_iter(header)
        .map(|c| (c[1].parse().unwrap(), c.get(0).unwrap().as_str()))
        .collect();
    let next = props.keys().next_back().ok_or(BAD)? + 1;
    let mut ids = BTreeMap::new();
    for xml in sections {
        let doc = roxmltree::Document::parse(xml).map_err(|_| BAD)?;
        let mut out = String::new();
        let mut last = 0;
        for node in doc.descendants().filter(|n| n.is_text()) {
            let Some(t) = node.parent_element().filter(|t| t.has_tag_name("t")) else {
                continue;
            };
            let Some(run) = t.parent_element().filter(|r| r.has_tag_name("run")) else {
                continue;
            };
            let range = node.range();
            for m in rx!("○{2,}").find_iter(&xml[range.clone()]) {
                let id: usize = run
                    .attribute("charPrIDRef")
                    .ok_or(BAD)?
                    .parse()
                    .map_err(|_| BAD)?;
                let new = next + ids.len();
                let red = ids.entry(id).or_insert(new);
                let start = range.start + m.start();
                let end = range.start + m.end();
                let first = m.start() == 0 && node.prev_sibling().is_none();
                let final_text = m.end() == range.len() && node.next_sibling().is_none();
                let prefix = if first { t.range().start } else { start };
                if first && t.prev_sibling().is_none() {
                    out.push_str(&xml[last..run.range().start]);
                } else {
                    out.push_str(&xml[last..prefix]);
                    if !first {
                        out.push_str("</hp:t>")
                    }
                    out.push_str("</hp:run>");
                }
                out.push_str(&format!(
                    r#"<hp:run charPrIDRef="{red}"><hp:t>{}</hp:t>"#,
                    m.as_str()
                ));
                last = if final_text { t.range().end } else { end };
                if !final_text || t.next_sibling().is_some() {
                    out.push_str(&format!(r#"</hp:run><hp:run charPrIDRef="{id}">"#));
                    if !final_text {
                        out.push_str("<hp:t>")
                    }
                }
            }
        }
        out.push_str(&xml[last..]);
        *xml = out;
    }
    if ids.is_empty() {
        return Ok(());
    }
    let count = props.len() + ids.len();
    let mut extra = String::new();
    for (source, id) in ids {
        let pr = props.get(&source).ok_or(BAD)?.replacen(
            &format!("id=\"{source}\""),
            &format!("id=\"{id}\""),
            1,
        );
        extra.push_str(&rx!(r##"textColor="[^"]*""##).replace(&pr, r##"textColor="#FF0000""##));
    }
    header.insert_str(header.find("</hh:charProperties>").ok_or(BAD)?, &extra);
    *header = rx!(r#"<hh:charProperties itemCnt="\d+""#)
        .replace(header, format!(r#"<hh:charProperties itemCnt="{count}""#))
        .into_owned();
    Ok(())
}
