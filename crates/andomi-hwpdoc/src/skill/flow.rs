//! Stateless IPC transitions. Only successful results replace the client's state.
use super::{chat, parts, prompts, render_with_start, Result, V};
use serde_json::json;
const INVALID: &str = "invalid_input";
const KINDS: [&str; 3] = ["yoji", "gongmun", "report"];
fn text(v: &V) -> &str {
    v.as_str().unwrap_or_default().trim()
}
fn kind_of(s: &str) -> &str {
    let mut found = [
        rx!("요지|한 장"),
        rx!("공문|시행문|기안문|협조 요청"),
        rx!("보고"),
    ]
    .into_iter()
    .zip(KINDS)
    .filter(|(r, k)| r.is_match(s) || s == *k)
    .map(|(_, k)| k);
    let first = found.next().unwrap_or("");
    if found.next().is_some() {
        ""
    } else {
        first
    }
}
fn limit(n: usize) -> Result<()> {
    if n > 16000 {
        Err("chat_limit")
    } else {
        Ok(())
    }
}
fn validate(s: &V) -> Result<()> {
    let kind = text(&s["type"]);
    let phase = text(&s["phase"]);
    let fast = s["fast"].as_bool().ok_or(INVALID)?;
    let qa = s["qa"].as_array().ok_or(INVALID)?;
    let attached = s["attach_asked"].as_bool().ok_or(INVALID)?;
    if s["v"] != 1
        || text(&s["source"]).is_empty()
        || qa.len() > 24
        || !qa
            .iter()
            .all(|q| q["answer"].is_string() && q["question"].is_string() && q["topic"].is_string())
        || !s["asked"].as_u64().is_some_and(|n| n <= 10)
        || s["phase"] != phase
        || !matches!(phase, "type" | "ask" | "confirm" | "draft" | "done")
        || (if phase == "type" {
            s["type"] != ""
        } else {
            !KINDS.contains(&kind) || s["type"] != kind
        })
        || attached != qa.iter().any(|q| q["topic"] == "attachments")
        || (phase != "ask" && !s["pending"].is_null())
        || (phase == "type" && (!qa.is_empty() || s["asked"] != 0))
        || (phase == "ask"
            && (prompts::label(kind, text(&s["pending"]["topic"])).is_none()
                || text(&s["pending"]["question"]).is_empty()))
        || (matches!(phase, "confirm" | "draft" | "done")
            && !fast
            && (s["summary"]["type"] != kind
                || (kind == "gongmun" && !attached)
                || (kind == "report" && !matches!(text(&s["summary"]["style"]), "a" | "b"))))
        || (fast && matches!(phase, "ask" | "confirm"))
    {
        return Err(INVALID);
    }
    if s.to_string().chars().count() > 16000 {
        return Err(INVALID);
    }
    chat::check(s)
}
pub struct Prompt {
    pub instructions: String,
    pub data: V,
}
impl Prompt {
    pub fn input(&self, today: &str, code: Option<&str>) -> Result<String> {
        let mut data = self.data.clone();
        data["today"] = json!(today);
        if let Some(code) = code {
            data["format_error"] = json!(code)
        }
        let input = data.to_string();
        limit(self.instructions.chars().count() + input.chars().count())?;
        Ok(input)
    }
}
pub enum Plan {
    Local(V),
    Ask(Ask),
}
pub struct Ask {
    state: V,
    pub prompt: Prompt,
}
fn result(s: V, turn: V) -> Result<V> {
    validate(&s)?;
    Ok(json!({"state":s,"turn":turn}))
}
fn ready(mut s: V) -> Result<Plan> {
    s["phase"] = json!("draft");
    s["pending"] = V::Null;
    Ok(Plan::Local(result(s, json!({"kind":"ready"}))?))
}
fn choose(mut s: V) -> Result<Plan> {
    let rec = kind_of(text(&s["source"]));
    if s["fast"] == true && !rec.is_empty() {
        s["type"] = json!(rec);
        return ready(s);
    }
    let options: Vec<_> = KINDS
        .into_iter()
        .zip([
            "① 요지 (한 장 요약)",
            "② 공문서 (시행문)",
            "③ 보고서 (표지+본문)",
        ])
        .map(|(v, l)| json!({"value":v,"label":l,"recommended":rec==v}))
        .collect();
    Ok(Plan::Local(result(
        s,
        json!({"kind":"question","topic":"type","question":"어떤 문서로 만들까요?","why":"종류에 따라 서식과 물어볼 내용이 달라져요.","draft":"","options":options}),
    )?))
}
pub fn plan(mut s: V, a: V) -> Result<Plan> {
    chat::check(&a)?;
    let input = text(&a["text"]);
    let action = text(&a["kind"]);
    limit(input.chars().count())?;
    if matches!(action, "start" | "answer" | "change") && input.is_empty() {
        return Err(INVALID);
    }
    if action == "start" && s.is_null() {
        let fast = rx!(r"(질문|묻|물어보)[^.\n]{0,8}(말고|않고|없이)").is_match(input);
        return choose(
            json!({"v":1,"phase":"type","type":"","source":input,"fast":fast,"qa":[],"pending":null,"attach_asked":false,"asked":0,"summary":null}),
        );
    }
    validate(&s)?;
    let mut change = "";
    match (text(&s["phase"]), action) {
        ("type", "fast") => {
            s["fast"] = json!(true);
            return choose(s);
        }
        ("type", "answer") => {
            let k = kind_of(input);
            if k.is_empty() {
                return choose(s);
            }
            s["type"] = json!(k);
            if s["fast"] == true {
                return ready(s);
            }
        }
        ("ask", "fast") => {
            s["fast"] = json!(true);
            return ready(s);
        }
        ("ask", "answer" | "skip") => {
            let mut q = s["pending"].take();
            q["answer"] = json!(if action == "skip" { "모름" } else { input });
            if q["topic"] == "attachments" {
                s["attach_asked"] = json!(true)
            }
            q.as_object_mut().ok_or(INVALID)?.remove("draft");
            s["qa"].as_array_mut().unwrap().push(q);
        }
        ("confirm", "confirm") => return ready(s),
        ("confirm", "answer" | "change") => {
            let compact = rx!(r"[\s\p{P}]").replace_all(input, "");
            if rx!(r"(?i)^(네|예|좋아요|좋습니다|그대로|이대로|확인|ㅇㅇ|ok)$").is_match(&compact)
            {
                return ready(s);
            }
            change = input;
            s["qa"]
                .as_array_mut()
                .unwrap()
                .push(json!({"topic":"change","question":"요약 수정","answer":input}));
        }
        _ => return Err(INVALID),
    }
    if s["qa"].as_array().unwrap().len() > 24 {
        return Err(INVALID);
    }
    let data = json!({"type":s["type"],"source":s["source"],"qa":s["qa"],"attach_asked":s["attach_asked"],"summary":s["summary"],"change":change,"must_summarize":s["asked"]==10||!change.is_empty()});
    let instructions = prompts::ask(text(&s["type"]));
    Ok(Plan::Ask(Ask {
        state: s,
        prompt: Prompt { instructions, data },
    }))
}
fn clean(q: &V, k: &str, n: usize) -> String {
    let t = text(&q[k]);
    if t.chars().count() <= n {
        t.into()
    } else {
        String::new()
    }
}
fn question(mut s: V, q: &V, forced: bool) -> Result<V> {
    let kind = text(&s["type"]);
    let key = text(&q["topic"])
        .to_ascii_lowercase()
        .replace([' ', '-'], "_");
    let topic = match key.as_str() {
        "department" => "dept",
        "date" if kind == "yoji" => "date",
        "date" | "time" | "datetime" | "schedule" | "location" | "일시" | "일정" | "장소"
        | "날짜" => "facts",
        t if t.ends_with("_date") || t.starts_with("facts_") => "facts",
        t => t,
    };
    let question = text(&q["question"]);
    if prompts::label(kind, topic).is_none() {
        return Err("auc_json_question_topic");
    }
    if question.is_empty() || question.chars().count() > 320 {
        return Err("auc_json_question_length");
    }
    if s["qa"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["topic"] == topic && (r["answer"] == "모름" || r["question"] == question))
    {
        return Err("auc_json_question_repeat");
    }
    let raw = q.to_string().split_whitespace().collect::<String>();
    if rx!("성명|연락처|전화|휴대폰|메일|전자우편|담당자명|(?:사람|담당자|작성자|참석자)의?이름|@")
        .is_match(&raw)
        || (!matches!(topic, "title" | "attachments") && raw.contains("이름"))
    {
        return Err("auc_json_private_question");
    }
    let draft = clean(q, "draft", 300);
    let options: Vec<_> = q["options"]
        .as_array()
        .filter(|a| {
            a.len() <= 4
                && a.iter()
                    .all(|o| o.is_string() && text(o).chars().count() <= 40)
        })
        .into_iter()
        .flatten()
        .map(|o| json!({"value":o,"label":o,"recommended":false}))
        .collect();
    s["phase"] = json!("ask");
    s["pending"] = json!({"topic":topic,"question":question,"draft":draft});
    if !forced {
        s["asked"] = json!(s["asked"].as_u64().unwrap() + 1)
    }
    result(
        s,
        json!({"kind":"question","topic":topic,"question":question,"why":clean(q,"why",80),"draft":draft,"options":options}),
    )
}
fn attachments(s: &V, doc: &mut V) -> Vec<V> {
    let compact = |v: &V| text(v).split_whitespace().collect::<String>();
    let mut sources = vec![compact(&s["source"])];
    sources.extend(
        s["qa"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| compact(&q["answer"])),
    );
    let mut dropped = vec![];
    if let Some(a) = doc["attachments"].as_array_mut() {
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
impl Ask {
    pub fn accept(&self, reply: &str) -> Result<V> {
        let mut s = self.state.clone();
        let mut r: V = chat::extract(reply)?;
        chat::check(&r)?;
        if r.as_object().is_none_or(|o| o.len() != 1) {
            return Err("auc_json_turn_shape");
        }
        if let Some(q) = r.get("ask") {
            if self.prompt.data["must_summarize"] == true {
                return Err("auc_json_summary_required");
            }
            return question(s, q, false);
        }
        let mut sum = r.get_mut("summary").ok_or("auc_json_turn_shape")?.take();
        if !sum.is_object()
            || sum["type"] != s["type"]
            || (s["type"] == "report" && !matches!(text(&sum["style"]), "a" | "b"))
        {
            return Err("auc_json_summary_type_style");
        }
        if s["type"] == "gongmun" && s["attach_asked"] == false {
            return question(
                s,
                &json!({"topic":"attachments","question":"첨부할 문서가 있나요? 있으면 문서 이름을 알려 주세요."}),
                true,
            );
        }
        for k in [
            "title",
            "dept",
            "style",
            "shape",
            "shape_reason",
            "sender",
            "receiver",
        ] {
            if sum[k].is_null() {
                sum[k] = json!("")
            } else if !sum[k].is_string() {
                return Err("auc_json_summary_string");
            }
        }
        for k in [
            "receivers",
            "items",
            "attachments",
            "approvers",
            "cooperators",
            "unknown",
            "assumed",
        ] {
            if sum[k].is_null() {
                sum[k] = json!([])
            }
            let values = sum[k].as_array().ok_or("auc_json_summary_array")?;
            if !values.iter().all(|v| {
                if k == "items" {
                    v["heading"].is_string() && v["gist"].is_string()
                } else {
                    v.is_string()
                }
            }) {
                return Err("auc_json_summary_item");
            }
        }
        if s["type"] == "report" && text(&sum["dept"]).is_empty() {
            sum["dept"] = json!("○○")
        }
        if s["type"] == "gongmun" {
            for k in ["receiver", "sender"] {
                if text(&sum[k]).is_empty() {
                    sum[k] = json!("○○")
                }
            }
        }
        if text(&sum["title"]).is_empty()
            || sum["approvers"].as_array().unwrap().len() > 4
            || sum["cooperators"].as_array().unwrap().len()
                > if s["type"] == "report" { 6 } else { 3 }
        {
            return Err("auc_json_summary_title_limits");
        }
        sum["dropped"] = json!(attachments(&s, &mut sum));
        for q in s["qa"].as_array().unwrap() {
            if q["answer"] == "모름" {
                if let Some(label) = prompts::label(text(&s["type"]), text(&q["topic"])) {
                    add(&mut sum["unknown"], &json!(label));
                }
            }
        }
        s["phase"] = json!("confirm");
        s["summary"] = sum.clone();
        result(s, json!({"kind":"summary","summary":sum}))
    }
    pub fn retry(&mut self, code: &str, attempt: usize) -> bool {
        if attempt == 0 && code.starts_with("auc_json") {
            true
        } else if attempt == 1 && code == "auc_json_private_question" {
            self.prompt.data["must_summarize"] = json!(true);
            true
        } else {
            false
        }
    }
}
pub fn draft(s: &V, revise: &V) -> Result<Prompt> {
    validate(s)?;
    chat::check(revise)?;
    let (data, style) = if revise.is_null() && s["phase"] == "draft" {
        (
            json!({"type":s["type"],"source":s["source"],"qa":s["qa"],"summary":s["summary"]}),
            text(&s["summary"]["style"]),
        )
    } else if s["phase"] == "done"
        && revise["previous"]["type"] == s["type"]
        && !text(&revise["input"]).is_empty()
    {
        (
            json!({"previous":revise["previous"],"input":revise["input"]}),
            text(&revise["previous"]["style"]),
        )
    } else {
        return Err(INVALID);
    };
    Ok(Prompt {
        instructions: prompts::write(text(&s["type"]), style),
        data,
    })
}
fn pin(s: &V, d: &mut V) -> Vec<V> {
    if s["phase"] == "done" {
        return vec![];
    }
    if s["fast"] == true {
        return attachments(s, d);
    }
    let sum = &s["summary"];
    for k in [
        "type",
        "style",
        "title",
        "dept",
        "sender",
        "receiver",
        "receivers",
        "attachments",
        "approvers",
        "cooperators",
    ] {
        if k == "title"
            && sum["style"] == "b"
            && parts(&d[k]).is_ok_and(|p| p.iter().map(|x| x.0).collect::<String>() == sum[k])
        {
            continue;
        }
        d[k] = sum[k].clone();
    }
    vec![]
}
fn add(a: &mut V, v: &V) {
    let list = a.as_array_mut().unwrap();
    if !text(v).is_empty() && !list.contains(v) {
        list.push(v.clone())
    }
}
fn blanks(v: &V, label: &str, fill: &mut V) {
    match v {
        V::String(t) if rx!("○○|\\[확인\\]|미정").is_match(t) => add(
            fill,
            &json!(t.split_once([':', '：']).map_or(label, |x| x.0.trim())),
        ),
        V::Array(_) if parts(v).is_ok() => {
            let joined = parts(v).unwrap().iter().map(|r| r.0).collect::<String>();
            blanks(&json!(joined), label, fill)
        }
        V::Object(o) if o.contains_key("header") && o.contains_key("rows") => {
            for row in v["rows"].as_array().into_iter().flatten() {
                for (i, cell) in row.as_array().into_iter().flatten().enumerate() {
                    blanks(cell, v["header"][i].as_str().unwrap_or(label), fill)
                }
            }
        }
        V::Array(a) => {
            for item in a {
                blanks(item, label, fill)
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
                )
            }
        }
        _ => (),
    }
}
fn notes(s: &V, d: &V, dropped: &[V]) -> V {
    let sum = &s["summary"];
    let mut decided = json!([]);
    let mut fill = json!([]);
    add(&mut decided, &sum["shape_reason"]);
    for v in sum["assumed"].as_array().into_iter().flatten() {
        add(&mut decided, v)
    }
    for name in dropped.iter().filter_map(V::as_str) {
        add(
            &mut decided,
            &json!(format!("붙임에서 ‘{name}’ 제외 (요청과 답변에 없음)")),
        );
    }
    for v in sum["unknown"].as_array().into_iter().flatten() {
        add(&mut fill, v)
    }
    blanks(d, "본문", &mut fill);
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
pub fn finish(mut s: V, reply: &str, encode: impl FnOnce(Vec<u8>) -> String) -> Result<V> {
    validate(&s)?;
    if !matches!(text(&s["phase"]), "draft" | "done") {
        return Err(INVALID);
    }
    let mut d = chat::parse(reply)?["document"].take();
    let dropped = pin(&s, &mut d);
    if d["type"] != s["type"] {
        return Err("auc_json_type");
    }
    let (bytes, start) = render_with_start(d.to_string().as_bytes())?;
    s["phase"] = json!("done");
    Ok(
        json!({"state":s,"document":d,"start":start,"data":encode(bytes),"notes":notes(&s,&d,&dropped)}),
    )
}
