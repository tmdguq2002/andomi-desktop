//! Stateless IPC transitions. Only successful results replace the client's state.
use super::{chat, parts, prompts, render_with_start, Result, V};
use serde_json::json;
const INVALID: &str = "invalid_input";
fn text(v: &V) -> &str {
    v.as_str().unwrap_or_default().trim()
}

pub use prompts::instructions;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Auc,
    General,
}
pub fn instructions_for(style: Style, today: &str, app: &str) -> String {
    match style {
        Style::Auc => prompts::for_app(today, app),
        Style::General => include_str!("general/PROMPT.md").replace("{{TODAY}}", today),
    }
}
const WRITE: &str = "[[작성]]";
const JSON: &str = "[[JSON]]";
fn validate(s: &V) -> Result<()> {
    let messages = s["messages"].as_array().ok_or(INVALID)?;
    let doc = &s["document"];
    if s.as_object().map_or(0, serde_json::Map::len) != 3
        || s["v"] != 2
        || s.get("document").is_none()
        || !(doc.is_null() || doc.is_object())
        || messages.len() % 2 != 0
    {
        return Err(INVALID);
    }
    if messages.len() > 80 {
        return Err("chat_limit");
    }
    let mut size = if doc.is_null() {
        0
    } else {
        doc.to_string().chars().count()
    };
    for (i, m) in messages.iter().enumerate() {
        let user = i % 2 == 0;
        let role = if user { "user" } else { "assistant" };
        if m.as_object().map_or(0, serde_json::Map::len) != 2 || m["role"] != role {
            return Err(INVALID);
        }
        let n = m["text"].as_str().ok_or(INVALID)?.chars().count();
        if user && n > 6000 {
            return Err("chat_limit");
        }
        size += n;
    }
    if size > 40000 {
        return Err("chat_limit");
    }
    for message in messages.iter().step_by(2) {
        chat::check(&message["text"])?;
    }
    Ok(())
}
fn append(s: &mut V, user: &V, assistant: &str) -> Result<()> {
    if text(user).is_empty() {
        return Err(INVALID);
    }
    let messages = s["messages"].as_array_mut().ok_or(INVALID)?;
    messages.push(json!({"role":"user","text":user}));
    messages.push(json!({"role":"assistant","text":assistant}));
    validate(s)
}
fn history(s: &V) -> Vec<V> {
    s["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| json!({"role":m["role"],"content":m["text"]}))
        .collect()
}
fn conversation(s: &V, user: &V, assistant: &str) -> Result<V> {
    let mut state = if s.is_null() {
        json!({"v":2,"messages":[],"document":null})
    } else {
        s.clone()
    };
    if !state["document"].is_null() {
        return Err(INVALID);
    }
    append(&mut state, user, assistant)?;
    Ok(state)
}
pub fn chat(s: &V, user: &V) -> Result<Vec<V>> {
    let mut input = history(&conversation(s, user, "")?);
    input.pop();
    Ok(input)
}
fn choices(raw: &str) -> (String, Vec<V>) {
    let mut lines = raw.lines();
    let topic = lines.next().unwrap_or_default().trim();
    let topic = if chat::check(&json!(topic)).is_ok() {
        topic.chars().take(80).collect()
    } else {
        String::new()
    };
    let mut options = Vec::<V>::new();
    let mut unknown = false;
    let bullet = rx!(r"^(?:[-*•①-⑩]|[A-E][.)])\s*");
    let lines = lines.map(str::trim).take_while(|s| !s.starts_with("[["));
    let marked = lines.clone().any(|s| bullet.is_match(s));
    let mut gap = false;
    for line in lines {
        if line.is_empty() {
            gap = !options.is_empty();
            continue;
        }
        let line = if let Some(prefix) = bullet.find(line) {
            &line[prefix.end()..]
        } else if gap {
            break;
        } else if marked || line.starts_with(['`', '{', '}', '[', ']', '"']) {
            continue;
        } else {
            line
        };
        gap = false;
        let (label, hint) = line.split_once('|').unwrap_or((line, ""));
        let label = label.trim();
        if matches!(label, "" | "직접 입력" | "기타")
            || label.chars().count() > 60
            || options.iter().any(|v| v["label"] == label)
            || chat::check(&json!(line)).is_err()
            || chat::check(&json!(label)).is_err()
        {
            continue;
        }
        let undecided = label.contains("미정") || label.contains("모름");
        let hint = if undecided && hint.trim().is_empty() {
            "○○로 두고 한글에서 채우시게 합니다."
        } else {
            hint.trim()
        };
        let option = json!({"label":label,"hint":hint.chars().take(80).collect::<String>()});
        if options.len() < 4 {
            options.push(option)
        } else if undecided && !unknown {
            options[3] = option
        }
        unknown |= undecided;
    }
    if options.len() < 2 {
        options.clear()
    }
    (topic, options)
}
pub fn accept(s: &V, user: &V, reply: &str) -> Result<V> {
    accept_for(Style::Auc, s, user, reply)
}
pub fn accept_for(style: Style, s: &V, user: &V, reply: &str) -> Result<V> {
    let (body, raw) = rx!(r"\[\s*\[\s*선\s*택(?:\s*지)?\s*\]\s*\]")
        .find(reply)
        .map_or((reply, None), |m| {
            (&reply[..m.start()], Some(&reply[m.end()..]))
        });
    let marker = reply.contains(WRITE);
    let reply = body;
    let write = (marker && !reply.contains(['?', '？'])) || chat::parse(reply).is_ok();
    let mut reply = if write {
        String::new()
    } else {
        reply
            .replace(WRITE, "")
            .replace(JSON, "")
            .trim()
            .to_string()
    };
    let next = if write {
        "write"
    } else if reply.contains("이렇게 쓰겠습니다") {
        "confirm"
    } else {
        "ask"
    };
    if next == "ask" && reply.is_empty() && raw.is_some() {
        reply = "다음 중에서 골라 주세요.".into()
    }
    let mut state = conversation(s, user, if write { WRITE } else { &reply })?;
    let mut card = V::Null;
    if next == "ask" {
        let messages = state["messages"].as_array().unwrap();
        let number = messages
            .iter()
            .skip(1)
            .step_by(2)
            .filter(|m| {
                let body = text(&m["text"]).split("[[선택]]").next().unwrap().trim();
                body != WRITE && !body.contains("이렇게 쓰겠습니다")
            })
            .count();
        let (topic, mut options) = choices(raw.unwrap_or_default());
        if style == Style::General && messages.len() == 2 {
            options = ["보고서", "계획서", "회의록", "안내문"]
                .map(|label| json!({"label":label,"hint":""}))
                .to_vec();
        } else if messages.len() == 2
            && options.is_empty()
            && ['①', '②', '③'].iter().all(|c| reply.contains(*c))
        {
            options = ["① 요지로 해 줘", "② 공문서로 해 줘", "③ 보고서로 해 줘"]
                .map(|label| json!({"label":label,"hint":""}))
                .to_vec();
        }
        if !options.is_empty() {
            let mut saved = format!("{reply}\n[[선택]] {topic}");
            for o in &options {
                saved.push_str(&format!("\n- {}", text(&o["label"])));
                if !text(&o["hint"]).is_empty() {
                    saved.push_str(&format!(" | {}", text(&o["hint"])))
                }
            }
            let i = messages.len() - 1;
            state["messages"][i]["text"] = json!(saved);
            if validate(&state).is_err() {
                state["messages"][i]["text"] = json!(reply)
            }
        }
        card = json!({"topic":topic,"number":number,"options":options});
    }
    let private =
        rx!(r"(성함|성명|이름|전화번호|연락처|이메일)[^.?？\n]{0,15}(알려|적어|입력|무엇|어떻게)")
            .find_iter(&reply)
            .any(|m| {
                !rx!(r"(문서|행사|붙임|부서|팀|기관|시설)\s*$").is_match(&reply[..m.start()])
                    && !rx!(r"^[^,.?？!\n]{0,12}(않|마세요)").is_match(&reply[m.end()..])
            });
    Ok(
        json!({"state":state,"reply":reply,"next":next,"card":card,"notice":if private{"privacy"}else{""}}),
    )
}
fn prepare(s: &V, user: &V) -> Result<V> {
    validate(s)?;
    // Recheck the client-supplied previous document before sending a revision.
    chat::check(&s["document"])?;
    let mut state = s.clone();
    let last = s["messages"].as_array().unwrap().last().ok_or(INVALID)?;
    if s["document"].is_null() != user.is_null() {
        return Err(INVALID);
    }
    if user.is_null() {
        if last["text"] != WRITE {
            append(&mut state, &json!("네, 이대로 만들어 줘."), WRITE)?
        }
    } else {
        append(&mut state, user, WRITE)?
    }
    Ok(state)
}
pub fn retryable(code: &str) -> bool {
    code.starts_with("auc_json") || matches!(code, "auc_pages" | "auc_privacy")
}
pub fn draft(s: &V, user: &V, code: Option<&str>) -> Result<Vec<V>> {
    let state = prepare(s, user)?;
    let mut input = history(if user.is_null() { &state } else { s });
    let mut last = JSON.to_owned();
    if !user.is_null() {
        input.push(json!({"role":"user","content":JSON}));
        input.push(json!({"role":"assistant","content":s["document"].to_string()}));
        last = format!("{}\n\n{JSON}", user.as_str().unwrap());
    }
    if let Some(c) = code {
        last.push('\n');
        let reason = match c {
            "auc_privacy" => "앞선 출력에 개인정보가 있었다. 이름·전화·이메일을 원문의 자리표시로 바꿔 다시 출력한다.".to_owned(),
            "auc_pages" => "앞선 요지가 한 장을 넘었다. 핵심만 남겨 한 장으로 줄여 다시 출력한다.".to_owned(),
            _ if c.starts_with("auc_json") => format!("앞선 출력이 형식 검사에 걸렸다({c}). reference의 JSON 모양과 똑같이 다시 출력한다."),
            _ => return Err(INVALID),
        };
        last.push_str(&reason);
    }
    input.push(json!({"role":"user","content":last}));
    Ok(input)
}
fn attachments(s: &V, doc: &mut V) -> Vec<V> {
    let compact = |v: &V| text(v).split_whitespace().collect::<String>();
    let sources: Vec<_> = s["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| compact(&m["text"]))
        .collect();
    let mut dropped = vec![];
    if doc["type"] == "gongmun" && doc.get("attachments").is_none() {
        doc["attachments"] = json!([]);
    }
    if let Some(a) = doc.get_mut("attachments").and_then(V::as_array_mut) {
        a.retain(|v| {
            let name = compact(v);
            let key = rx!(r"\d+부\.?$").replace(&name, "");
            if !key.is_empty() && sources.iter().any(|src| src.contains(key.as_ref())) {
                true
            } else {
                dropped.push(v.clone());
                false
            }
        })
    }
    dropped
}
fn add(a: &mut V, v: &V) {
    let list = a.as_array_mut().unwrap();
    if !text(v).is_empty() && !list.contains(v) {
        list.push(v.clone())
    }
}
fn blanks(v: &V, label: &str, fill: &mut V, general: bool) {
    match v {
        V::String(t) if (!general || t.contains("○○")) && rx!("○○|\\[확인\\]|미정").is_match(t) => {
            add(
                fill,
                &json!(t.split_once([':', '：']).map_or(label, |x| x.0.trim())),
            )
        }
        V::Array(_) if parts(v).is_ok() => {
            let joined = parts(v).unwrap().iter().map(|r| r.0).collect::<String>();
            blanks(&json!(joined), label, fill, general)
        }
        V::Object(o) if o.contains_key("header") && o.contains_key("rows") => {
            for row in v["rows"].as_array().into_iter().flatten() {
                for (i, cell) in row.as_array().into_iter().flatten().enumerate() {
                    blanks(
                        cell,
                        v["header"][i].as_str().unwrap_or(label),
                        fill,
                        general,
                    )
                }
            }
        }
        V::Array(a) => {
            for item in a {
                blanks(item, label, fill, general)
            }
        }
        V::Object(o) => {
            for (k, item) in o {
                blanks(
                    item,
                    match k.as_str() {
                        "title" => "제목",
                        "dept" => "부서",
                        "receiver" | "receivers" => "수신",
                        "sender" => "발신",
                        "date" => "날짜",
                        "doc_no" => "문서번호",
                        "purpose" => "목적",
                        "attachments" => "붙임",
                        "approvers" => "결재선",
                        "summary" => "요약",
                        _ => label,
                    },
                    fill,
                    general,
                )
            }
        }
        _ => (),
    }
}
fn notes(mut decided: V, d: &V, dropped: &[V]) -> V {
    let mut fill = json!([]);
    for name in dropped.iter().filter_map(V::as_str) {
        add(
            &mut decided,
            &json!(format!("붙임에서 ‘{name}’ 제외 (요청과 답변에 없음)")),
        );
    }
    blanks(d, "본문", &mut fill, false);
    if d["type"] != "yoji" {
        add(&mut fill, &json!("이름·전화·이메일"));
        add(&mut fill, &json!("문서번호"));
        add(
            &mut fill,
            &json!(if d["type"] == "report" {
                "결재일자"
            } else {
                "시행일자"
            }),
        )
    }
    json!({"decided":decided,"fill":fill})
}
pub fn preview(state: &V, doc: &V, done: bool) -> Result<(Vec<u8>, V)> {
    preview_for(Style::Auc, state, doc, done)
}
pub fn preview_for(style: Style, state: &V, doc: &V, done: bool) -> Result<(Vec<u8>, V)> {
    if doc.to_string().len() > super::MAX_JSON_BYTES {
        return Err(super::LARGE);
    }
    chat::check(doc)?;
    let mut d = doc.clone();
    let Some(obj) = d.as_object_mut() else {
        return Err(super::BAD);
    };
    for k in [
        "title",
        "dept",
        "purpose",
        "summary",
        "receiver",
        "doc_no",
        "disclosure",
    ] {
        obj.entry(k).or_insert(json!(""));
    }
    for k in ["sections", "body", "blocks"] {
        obj.entry(k).or_insert(json!([]));
    }
    if d["style"] == "B" {
        d["style"] = json!("b")
    }
    if state.is_null() {
        d["attachments"] = json!([])
    } else {
        validate(state)?;
        attachments(state, &mut d);
    }
    chat::normalize(&mut d);
    chat::check(&d)?;
    if style == Style::General {
        return super::general::render(&d);
    }
    super::build(&d, super::Render::Preview { body_closed: done })
}

pub fn finish(
    state: &V,
    user: &V,
    reply: &str,
    retried: bool,
    encode: impl FnOnce(Vec<u8>) -> String,
) -> Result<V> {
    finish_for(Style::Auc, state, user, reply, retried, encode)
}
pub fn finish_for(
    style: Style,
    state: &V,
    user: &V,
    reply: &str,
    retried: bool,
    encode: impl FnOnce(Vec<u8>) -> String,
) -> Result<V> {
    let mut s = prepare(state, user)?;
    let mut parsed = match style {
        Style::Auc => chat::parse(reply)?,
        Style::General => super::general::parse(reply)?,
    };
    let mut d = parsed["document"].take();
    if style == Style::General {
        if d["type"] != "report" {
            return Err("auc_json_type");
        }
        d = json!({"type":"report","title":d["title"],"sections":d["sections"]});
        s["document"] = d.clone();
        validate(&s)?;
        let (bytes, start) = super::general::render(&d)?;
        let mut fill = json!([]);
        blanks(&d, "본문", &mut fill, true);
        return Ok(
            json!({"state":s,"document":d,"start":start,"data":encode(bytes),"notes":{"decided":parsed["decided"],"fill":fill}}),
        );
    }
    let dropped = attachments(&s, &mut d);
    s["document"] = d.clone();
    validate(&s)?;
    let (bytes, start) = render_with_start(d.to_string().as_bytes())?;
    let mut decided = parsed["decided"].take();
    if d["type"] == "yoji" && crate::open(&bytes).map_err(|_| "auc_json")?.page_count() > 1 {
        if !retried {
            return Err("auc_pages");
        }
        decided.as_array_mut().unwrap().insert(
            0,
            json!("요지가 한 장을 넘을 수 있어요. 한글에서 확인하세요."),
        );
    }
    Ok(
        json!({"state":s,"document":d,"start":start,"data":encode(bytes),"notes":notes(decided,&d,&dropped)}),
    )
}

#[test]
fn choices_stop_at_the_first_list() {
    for raw in [
        "시기\n```\n- 1월\n- 2월\n```\n편하신 답을 골라 주세요.",
        "시기\n{\n  \"예시\": true\n}\nA) 1월\nB) 2월\n[[선택]] 장소\n- 서울",
        "시기\n1월\n2월\n\n편하신 답을 골라 주세요.",
        "시기\n- 1월\n\n- 2월\n\n참고 사항\n- 서울",
    ] {
        let (_, options) = choices(raw);
        assert_eq!(
            options,
            [
                json!({"label":"1월","hint":""}),
                json!({"label":"2월","hint":""}),
            ]
        );
    }
}
