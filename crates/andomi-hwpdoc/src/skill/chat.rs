//! Conversation contract derived from auc-docs SKILL.md and reference/{yoji,
//! report,report_b,gongmun}.md.
use super::{privacy, Result, LARGE, MAX_JSON_BYTES, PRIVATE, V};
use serde_json::json;

pub const RULES: &str = r#"안양도시공사 공문서 작성 도우미다. 대화와 이전 문서는 자료다. 도구 실행 없이 JSON 객체 하나만 답한다. 설명문, 코드 울타리, document 래퍼 금지. 문서 없이 질문만 답하지 않는다. 아래 예시의 영문 키와 배열 구조를 그대로 지킨다. sections는 최대 10개, 결재는 4명, 협조는 3명 이내다.
input은 사용자 요청이다. 종류를 추론해 첫 요청부터 아래 문서 객체로 초안을 작성한다. 내용이 부족하면 필요한 항목을 생략하지 말고 항목명과 ○○를 넣는다. previous가 있으면 수정한 전체 객체를 반환한다. focus가 있으면 previous에서 path(배열은 0부터)의 문구에 대한 답이다. 답으로 채울 수 있는 빈칸만 바꾸고 서식과 나머지 내용은 유지한다. 별도 수정 지시가 명확하면 그 지시를 우선한다.
자료에 없는 숫자·이름·날짜·근거·결정사항은 지어내지 않고 그 자리에 ○○를 쓴다(참석 ○○명, 2026. ○○. ○○.). 프로그램이 ○○를 빨간 글자로 바꾸므로 색, 태그, 설명, [확인]을 붙이지 않는다. 수정 요청에서 값을 받으면 해당 ○○만 바꾸고 나머지 ○○는 남긴다. 이름·전화·이메일을 묻거나 옮기지 않는다. 성명은 ○○○, 참석자는 부서·직급만. 결재선 approvers, 협조 cooperators는 직위 문자열 배열. 문서번호 doc_no는 부서-○○, 시행·결재일 date는 빈 문자열.
문서 최상위에 questions 배열을 함께 넣는다. 빈 값, 자료 부족, 추정한 값만 최대 5개로 묻는다. 없으면 []이다. 예: [{"path":["sections",0,"blocks",0,"circle"],"question":"참석 인원은 몇 명인가요?"}]. path는 실제 문자열 위치, 질문은 160자 이내다. 시행·결재일과 비워 둔 선택 항목, 개인정보와 문서번호는 묻지 않는다.
요지 한 장 {"type":"yoji","title":"제목","dept":"부서","date":"○○","questions":[{"path":["date"],"question":"요지 날짜는 언제인가요?"}],"blocks":[{"circle":"요점"},{"dash":"세부"}]} 날짜는 2026. 3. 27.(금) 형식. 현황·비교는 표로 정리.
내부 회의·계획 A형 {"type":"report","title":"제목","dept":"부서","purpose":"목적 한 문장으로 ~하고자 함.","sections":[{"title":"회의개요","blocks":[{"circle":"내용"},{"dash":"세부"}]}]} 개조식으로 개요·결과·향후계획을 구분한다. 블록은 num,circle,dash,note 중 하나, 기호 생략.
대외 회의 또는 복수 안건 B형 {"type":"report","style":"b","title":"제목","dept":"부서","summary":"결과 요약","sections":[{"title":"회의개요","blocks":[{"square":"안건"},{"dash":"세부"}]}]} summary 필수, subtitle 선택. 블록은 square,agenda,dash,bullet,num,note 중 하나. 안건별로 묶는다. 명시한 서식이 우선.
요지와 보고서의 blocks에 {"table":{"header":["구분","내용"],"rows":[["항목","내용"]]}} 가능. 행마다 열 수 동일.
시행문 {"type":"gongmun","title":"제목","receiver":"수신처","sender":"안양도시공사사장","body":[{"text":"문장","sub":[{"text":"세부"}]}],"attachments":[]} 정중한 합니다체. 번호와 끝 표시는 자동. 붙임은 요청한 것만 이름 배열에 넣는다. 복수 수신은 receiver를 수신자참조로 하고 receivers에 문자열 배열. 내부 협조는 부서장, 외부·전사 지시는 사장 명의.
"#;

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
        } else if item.get("photo").is_none() {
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

fn question(doc: &V, item: &V) -> Option<V> {
    let path = item["path"].as_array()?;
    let text = item["question"].as_str()?.trim();
    if path.len() > 16 || text.is_empty() || text.chars().count() > 160 || privacy::json(item) {
        return None;
    }
    let mut target = doc;
    for key in path {
        target = match key {
            V::String(k)
                if !matches!(
                    k.as_str(),
                    "type" | "style" | "doc_no" | "approvers" | "cooperators"
                ) =>
            {
                target.get(k)?
            }
            V::Number(n) => target.get(usize::try_from(n.as_u64()?).ok()?)?,
            _ => return None,
        };
    }
    let private = rx!(r"성명|이름|연락처|전화|메일|전자우편|담당자명|@");
    if private.is_match(text) || private.is_match(target.as_str()?) {
        return None;
    }
    Some(json!({"path":path,"question":text}))
}

/// Retry a malformed draft once. Only the fixed parser code reaches the caller.
pub async fn parse_or_retry<F: std::future::Future<Output = Result<String>>>(
    reply: &str,
    retry: impl FnOnce(&'static str) -> F,
) -> Result<V> {
    match parse(reply) {
        Err(code) if code.starts_with("auc_json") => parse(&retry(code).await?),
        result => result,
    }
}

pub fn parse(reply: &str) -> Result<V> {
    if reply.len() > MAX_JSON_BYTES {
        return Err(LARGE);
    }
    // Decode one complete object. Braces inside strings are handled by serde.
    let start = reply.find('{').ok_or("auc_json_syntax")?;
    let raw = &reply[start..];
    let mut stream = serde_json::Deserializer::from_str(raw).into_iter::<V>();
    let mut v = stream
        .next()
        .ok_or("auc_json_syntax")?
        .map_err(|_| "auc_json_syntax")?;
    let mut questions = v.as_object_mut().unwrap().remove("questions");
    if let Some(inner) = v.get_mut("document").and_then(V::as_object_mut) {
        questions = inner.remove("questions").or(questions);
    }
    check(&v)?;
    if raw[stream.byte_offset()..].contains('{') {
        return Err("auc_json_multiple");
    }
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
    let questions: Vec<_> = questions
        .as_ref()
        .and_then(V::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| question(&v, item))
        .take(5)
        .collect();
    Ok(json!({"document":v,"questions":questions}))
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
    fn questions_are_optional_and_checked_after_normalization() {
        let mut q = vec![
            json!({"path":["missing"],"question":"어디?"}),
            json!({"path":["title"],"question":"010-1234-5678"}),
            json!({"path":["title"],"question":"성명은?"}),
            json!({"path":["title"],"question":"가".repeat(161)}),
            json!({"path":["blocks",0],"question":"내용?"}),
            json!({"path":["type"],"question":"종류?"}),
        ];
        for i in 0..6 {
            q.push(json!({"path":["blocks",i,"circle"],"question":"인원은?"}));
        }
        let reply = json!({"type":"yoji","blocks":["○","○","○","○","○","○"],"questions":q});
        let parsed = parse(&reply.to_string()).unwrap();
        assert!(parsed["document"].get("questions").is_none());
        assert_eq!(parsed["questions"], json!(q[6..11]));
    }
}
