//! Conversation contract derived from auc-docs SKILL.md and reference/{yoji,
//! report,report_b,gongmun}.md.
use super::{privacy, Result, LARGE, MAX_JSON_BYTES, PRIVATE, V};
use serde_json::json;

pub fn check(value: &V) -> Result<()> {
    if privacy::json(value) {
        Err(PRIVATE)
    } else {
        Ok(())
    }
}

// Only fixed codes leave this parser. Never log a serde error or model text.
fn alias(v: &mut V, from: &str, to: &str) {
    if v[to].is_null() && !v[from].is_null() {
        let value = v.as_object_mut().unwrap().remove(from).unwrap();
        v[to] = value;
    }
}

fn placeholder(v: &mut V, key: &str) {
    if v[key].is_null() || v[key].as_str().is_some_and(|s| s.trim().is_empty()) {
        v[key] = json!("○○");
    }
}

fn lines(v: &mut V, default: &str) -> Result<()> {
    if v.is_string() {
        *v = V::Array(vec![v.take()]);
    }
    let items = v
        .as_array_mut()
        .filter(|a| !a.is_empty())
        .ok_or("auc_json_blocks")?;
    for item in items {
        if item.is_string() {
            let key = if default == "yoji" { "circle" } else { default };
            *item = json!({(key):item});
        } else if !item.is_object() {
            return Err("auc_json_block");
        } else if default == "text" {
            alias(item, "content", "text");
            if !item["sub"].is_null() && item["sub"] != json!([]) {
                lines(&mut item["sub"], "text")?;
            }
            if item.get("text").is_none() && item.get("box").is_none() {
                return Err("auc_json_body");
            }
        } else if item.get("table").is_some() {
            let table = &mut item["table"];
            alias(table, "headers", "header");
            let n = table["header"].as_array().map_or(0, Vec::len);
            if n == 0
                || !table["rows"].as_array().is_some_and(|rows| {
                    rows.iter()
                        .all(|r| r.as_array().is_some_and(|a| a.len() == n))
                })
            {
                return Err("auc_json_table");
            }
        } else if let Some(photo) = item.get_mut("photo") {
            // Report A has one caption for four slots. Yoji has two separate captions.
            match (default, &*photo) {
                ("circle", V::Array(values)) => {
                    let mut captions = Vec::new();
                    for value in values.iter().filter(|v| !v.is_null()) {
                        let caption = super::string(value)?.trim();
                        if !caption.is_empty() {
                            captions.push(caption);
                        }
                    }
                    *photo = V::String(captions.join(", "));
                }
                ("circle", V::Bool(true) | V::Null) => *photo = json!(""),
                ("yoji", V::Bool(true)) => *photo = json!([]),
                _ => (),
            }
        } else {
            let allowed: &[&str] = match default {
                "square" => &["square", "agenda", "bullet", "num", "dash", "note"],
                "yoji" => &["circle", "dash", "note"],
                _ => &["circle", "num", "dash", "note"],
            };
            let fallback = allowed[0];
            let kind = item["type"]
                .as_str()
                .filter(|k| allowed.contains(k))
                .unwrap_or(fallback)
                .to_owned();
            alias(item, "content", "text");
            alias(item, "text", &kind);
            if !allowed.iter().any(|k| item.get(*k).is_some()) {
                for key in ["circle", "square", "bullet", "agenda", "num"] {
                    alias(item, key, fallback);
                }
                if item.get(fallback).is_none() {
                    return Err("auc_json_block");
                }
            }
        }
    }
    Ok(())
}

fn pair(v: &V) -> bool {
    v.as_array()
        .is_some_and(|a| a.len() == 2 && a[0].is_string() && a[1].is_boolean())
}
pub(super) fn normalize(v: &mut V) {
    match v {
        V::Object(o) => {
            for (k, value) in o {
                match k.as_str() {
                    "title" | "subtitle" | "summary" | "purpose" | "text" | "circle" | "square"
                    | "agenda" | "dash" | "bullet" | "num" | "note" => {
                        if pair(value) {
                            *value = V::Array(vec![value.take()])
                        } else if let Some(a) = value.as_array_mut().filter(|a| a.iter().any(pair))
                        {
                            for part in a.iter_mut().filter(|p| p.is_string()) {
                                *part = json!([part, false])
                            }
                        }
                    }
                    "sections" | "blocks" | "body" | "sub" | "box" => normalize(value),
                    _ => (),
                }
            }
        }
        V::Array(a) => a.iter_mut().for_each(normalize),
        _ => (),
    }
}

pub(super) fn extract(reply: &str) -> Result<V> {
    if reply.len() > MAX_JSON_BYTES {
        return Err(LARGE);
    }
    // Decode one complete object. Braces inside strings are handled by serde.
    let start = reply.find('{').ok_or("auc_json_syntax")?;
    let raw = &reply[start..];
    let mut stream = serde_json::Deserializer::from_str(raw).into_iter::<V>();
    let v = stream
        .next()
        .ok_or("auc_json_syntax")?
        .map_err(|_| "auc_json_syntax")?;
    if raw[stream.byte_offset()..].contains('{') {
        return Err("auc_json_multiple");
    }
    Ok(v)
}

pub fn parse(reply: &str) -> Result<V> {
    let mut v = extract(reply)?;
    v.as_object_mut().unwrap().remove("questions");
    let mut decided = v.as_object_mut().unwrap().remove("decided");
    if let Some(inner) = v.get_mut("document").and_then(V::as_object_mut) {
        inner.remove("questions");
        let nested = inner.remove("decided");
        decided = decided.or(nested);
    }
    check(&v)?;
    if v["document"].is_object() && v["type"].is_null() {
        v = v["document"].take();
    }
    v.as_object_mut()
        .unwrap()
        .retain(|_, value| !value.is_null());
    alias(&mut v, "document_type", "type");
    alias(&mut v, "department", "dept");
    let kind = match v["type"].as_str() {
        Some("report_b") => {
            v["style"] = json!("b");
            "report"
        }
        Some("report" | "report_a" | "보고서") => "report",
        Some("yoji" | "요지") => "yoji",
        Some("gongmun" | "공문" | "시행문") => "gongmun",
        None if v["sections"].is_array() => "report",
        None if v["blocks"].is_array() => "yoji",
        None if v["body"].is_array() => "gongmun",
        _ => return Err("auc_json_type"),
    };
    v["type"] = json!(kind);
    placeholder(&mut v, "title");
    match kind {
        "report" => {
            let b = matches!(v["style"].as_str(), Some("b" | "B"))
                || (v["style"].is_null() && !v["summary"].is_null() && v["purpose"].is_null());
            if b {
                v["style"] = json!("b");
            }
            placeholder(&mut v, "dept");
            placeholder(&mut v, if b { "summary" } else { "purpose" });
            let sections = v["sections"]
                .as_array_mut()
                .filter(|a| (1..=10).contains(&a.len()))
                .ok_or("auc_json_sections")?;
            for sec in sections {
                if !sec.is_object() {
                    return Err("auc_json_section");
                }
                alias(sec, "heading", "title");
                placeholder(sec, "title");
                alias(sec, "items", "blocks");
                alias(sec, "content", "blocks");
                lines(&mut sec["blocks"], if b { "square" } else { "circle" })?;
            }
        }
        "yoji" => lines(&mut v["blocks"], "yoji")?,
        _ => lines(&mut v["body"], "text")?,
    }
    check(&v)?;
    normalize(&mut v);
    check(&v)?;
    let decided: Vec<_> = decided
        .as_ref()
        .and_then(V::as_array)
        .into_iter()
        .flatten()
        .filter(|v| !privacy::json(v))
        .filter_map(V::as_str)
        .take(5)
        .map(|s| s.chars().take(80).collect::<String>())
        .collect();
    Ok(json!({"document":v,"decided":decided}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_forms_render() {
        for reply in [
            "설명\n```JSON\n{\"document\":{\"type\":\"요지\",\"blocks\":[\"결과 {확인}\",{\"text\":\"세부\"}]}}\n```\n끝",
            r#"{"document_type":"report_b","department":"기획부","sections":[{"heading":"결과","items":[{"type":"bullet","text":"안건"},{"circle":"세부"}]}]}"#,
            r#"{"sections":[{"content":"논의 결과"}],"approvers":null}"#,
            r#"{"type":"report","style":"B","sections":[{"blocks":[{"table":{"headers":["구분","내용"],"rows":[["계획","○○"]]}}]}]}"#,
            r#"{"type":"공문","body":["내용",{"text":"안내","sub":["세부"]}]}"#,
        ] {
            let doc = parse(reply).unwrap()["document"].take();
            assert_eq!(doc["title"],"○○");
            super::super::render_detailed(doc.to_string().as_bytes()).unwrap();
        }
    }

    #[test]
    fn rejects_unusable_or_private_replies() {
        for (reply, code) in [
            ("보통 문장", "auc_json_syntax"),
            (r#"{"type":"yoji""#, "auc_json_syntax"),
            ("{} {}", "auc_json_multiple"),
            (r#"{"question":"목적은?"}"#, "auc_json_type"),
            (r#"{"type":"report","title":"회의"}"#, "auc_json_sections"),
            (r#"{"type":"yoji","blocks":[]}"#, "auc_json_blocks"),
            (
                r#"{"type":"yoji","blocks":[{"table":{"header":["가"],"rows":[[]]}}]}"#,
                "auc_json_table",
            ),
            (
                r#"{"document":{"type":"yoji","blocks":["010-1234-5678"]}}"#,
                PRIVATE,
            ),
        ] {
            assert_eq!(parse(reply), Err(code));
        }
    }

    #[test]
    fn ignores_old_questions() {
        let v = parse(r#"{"blocks":["요약"],"questions":["010-1234-5678"]}"#).unwrap();
        assert!(v.get("questions").is_none() && v["document"].get("questions").is_none());
    }
}
