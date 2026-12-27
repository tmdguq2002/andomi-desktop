use super::*;
use serde_json::json;

#[test]
fn privacy_rules() {
    for s in [
        "(031)389-5354",
        "01012345678",
        "+82-10-1234-5678",
        "031.389.5354",
        "a+b@auc.or.kr",
        "담당자 홍길동(☎ 내선)",
        "참석자: 홍길동, 김철수",
        "성 명：김철수",
    ] {
        assert!(privacy::json(&json!(s)), "{s}")
    }
    for s in [
        "031-389-○○○○",
        "○○○@auc.or.kr",
        "2026-10-22",
        "담당자: 안전감사팀장",
        "이름: 미정",
        "작성자: 전략기획부",
        "연락처: 안전감사팀",
        "1010123456789",
    ] {
        assert!(!privacy::json(&json!(s)), "{s}")
    }
    for v in [
        json!([["담당자: ", false], ["홍길동", true]]),
        json!({"header":["성 명(서명)"],"rows":[["홍길동"]]}),
    ] {
        assert!(privacy::json(&v))
    }
    assert!(privacy::xml(
        "<hp:p><hp:t>이름:</hp:t><hp:t>홍길동</hp:t></hp:p>"
    ));
    assert!(privacy::xml("<hp:tbl><hp:tr><hp:tc><hp:t>참석자</hp:t></hp:tc></hp:tr><hp:tr><hp:tc><hp:t>김철수</hp:t></hp:tc></hp:tr></hp:tbl>"));
}
#[test]
fn import_limits() {
    assert_eq!(render(&vec![0; 256 * 1024 + 1]), Err(LARGE));
    for v in [
        json!({"type":"yoji","title":"x","blocks":[{"table":{"header":["x"],"rows":[[]]}}]}),
        json!({"type":"gongmun","title":"x","body":[{"box":{}}]}),
        json!({"type":"report","style":"b"}),
    ] {
        assert_eq!(render(v.to_string().as_bytes()), Err(BAD))
    }
    let v = json!({"type":"gongmun","title":"x","body":[{"text":"010-1234-5678"}]});
    assert_eq!(render(v.to_string().as_bytes()), Err(PRIVATE));
}
#[test]
#[ignore = "requires local ~/auc-ref and python3"]
fn compare_original() {
    use std::{
        fs,
        process::{Command, Stdio},
    };
    let root = std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join("auc-ref");
    let mut compared = 0;
    for f in fs::read_dir(root.join("tests/fixtures")).unwrap() {
        let path = f.unwrap().path();
        if path.extension().is_none_or(|s| s != "json") {
            continue;
        }
        eprintln!("{}", path.display());
        let data = fs::read(&path).unwrap();
        let spec = serde_json::from_slice(&data).unwrap();
        let blocked = privacy::json(&spec);
        if blocked {
            assert_eq!(render(&data), Err(PRIVATE));
        }
        let bytes = build(&spec, false).unwrap().0;
        let mut child = Command::new("python3")
            .current_dir(&root)
            .args([
                "-I",
                "-B",
                "-c",
                r#"
import io, json, pathlib, sys, tempfile, zipfile
sys.path.insert(0,'skill/auc-docs/scripts')
import build_hwpx, check_privacy
src = pathlib.Path(sys.argv[1])
actual = zipfile.ZipFile(io.BytesIO(sys.stdin.buffer.read()))
with tempfile.TemporaryDirectory() as d:
    out = str(pathlib.Path(d)/'result.hwpx')
    build_hwpx.build(json.loads(src.read_text(encoding='utf8')),out)
    assert bool(check_privacy.check(str(src))) == (sys.argv[2]=="true")
    assert not check_privacy.check(out)
    for target in [out, pathlib.Path('samples')/(src.stem+'.hwpx')]:
        with zipfile.ZipFile(target) as expected:
            assert actual.namelist() == expected.namelist()
            for name in actual.namelist():
                a,b=actual.read(name),expected.read(name)
                if a!=b:
                    i=next((i for i,(x,y) in enumerate(zip(a,b)) if x!=y),min(len(a),len(b)))
                    raise AssertionError((target,name,i,a[i:i+100],b[i:i+100]))
"#,
            ])
            .arg(path)
            .arg(blocked.to_string())
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&bytes).unwrap();
        assert!(child.wait().unwrap().success());
        compared += 1;
    }
    assert!(compared >= 7);
}

#[test]
fn embedded_templates_render_without_python() {
    for s in [
        json!({"type":"gongmun","title":"A & B","body":[{"text":[["<강조>",true]]}],"attachments":["명단 2부"]}),
        json!({"type":"yoji","title":"A & B","blocks":[{"table":{"header":["수량"],"rows":[[3],[null]]}},{"photo":"현장"}]}),
        json!({"type":"report","title":"A & B","dept":"기획팀","purpose":"개요","sections":[{"title":"일정","blocks":[{"circle":"점검","when":"10월"}]}]}),
        json!({"type":"report","style":"b","title":"A & B","dept":"기획팀","summary":"개요","sections":[{"title":"회의","blocks":[{"num":"의견"},{"photo":true},{"photo":true}]}]}),
    ] {
        let bytes = render(s.to_string().as_bytes()).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        archive
            .by_name(if s["style"] == "b" { BODY } else { SEC })
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert!(xml.contains("A &amp; B"));
        assert_eq!(unique(&xml), xml);
        if s["type"] == "gongmun" {
            assert!(xml.contains("&lt;강조&gt;"));
            assert!(xml.contains("붙임  명단 2부.  끝."));
        }
    }
}

#[test]
fn generated_text_is_checked_again() {
    let v = json!({"type":"yoji","title":"제목","blocks":[{"circle":"담당자: 홍\u{1}길동"}]});
    assert!(!privacy::json(&v));
    assert_eq!(render(v.to_string().as_bytes()), Err(PRIVATE));
}

fn entry(bytes: &[u8], name: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut s)
        .unwrap();
    s
}
#[test]
fn red_blanks() {
    assert!(prompts::write("yoji", "").contains("○○"));
    let plain = json!({"type":"yoji","title":"제목","blocks":[{"circle":"완료"}]});
    assert_eq!(build(&plain, false), build(&plain, true));
    for spec in [
        json!({"type":"gongmun","title":"제목○○","receiver":"○○부","body":[{"text":[["강조○○",true]]}],"approvers":["○○장"]}),
        json!({"type":"yoji","title":"○○","blocks":[{"table":{"header":["항목"],"rows":[["○○명"]]}}]}),
        json!({"type":"report","title":"제목○○","dept":"기획팀","purpose":"개요","sections":[{"title":"일정","blocks":[{"circle":"점검○○일","when":"○○월 ○○일"}]}]}),
        json!({"type":"report","style":"b","title":"제목○○","dept":"기획팀","summary":"개요","sections":[{"title":"회의","blocks":[{"num":"의견○○"}]}]}),
    ] {
        let original = build(&spec, false).unwrap().0;
        let bytes = render(spec.to_string().as_bytes()).unwrap();
        let header = entry(&bytes, HEADER);
        let doc = roxmltree::Document::parse(&header).unwrap();
        let properties = doc
            .descendants()
            .find(|n| n.has_tag_name("charProperties"))
            .unwrap();
        let props: Vec<_> = properties
            .children()
            .filter(|n| n.has_tag_name("charPr"))
            .collect();
        assert_eq!(
            properties
                .attribute("itemCnt")
                .unwrap()
                .parse::<usize>()
                .unwrap(),
            props.len()
        );
        let mut found = 0;
        for name in if spec["style"] == "b" {
            vec![SEC, BODY]
        } else {
            vec![SEC]
        } {
            let old = entry(&original, name);
            let new = entry(&bytes, name);
            assert_eq!(privacy::xml(&old), privacy::xml(&new));
            assert_eq!(
                old.matches("<hp:tab ").count(),
                new.matches("<hp:tab ").count()
            );
            let runs = |s: &str| {
                let doc = roxmltree::Document::parse(s).unwrap();
                doc.descendants()
                    .filter(|n| n.is_text() && n.parent().unwrap().has_tag_name("t"))
                    .flat_map(|n| {
                        let id = n
                            .parent()
                            .unwrap()
                            .parent()
                            .unwrap()
                            .attribute("charPrIDRef")
                            .unwrap();
                        let pr = props
                            .iter()
                            .find(|p| p.attribute("id") == Some(id))
                            .unwrap();
                        let style = rx!(r#"(id|textColor)="[^"]*""#)
                            .replace_all(&header[pr.range()], "")
                            .into_owned();
                        let red = pr.attribute("textColor") == Some("#FF0000");
                        n.text()
                            .unwrap()
                            .chars()
                            .map(move |ch| (ch, style.clone(), red))
                    })
                    .collect::<Vec<_>>()
            };
            let a = runs(&old);
            let b = runs(&new);
            assert_eq!(a.len(), b.len());
            for (i, ((ch, style, red), (actual, pr, colored))) in a.iter().zip(b).enumerate() {
                assert_eq!(*ch, actual);
                assert_eq!(style, &pr);
                let blank = *ch == '○'
                    && (i > 0 && a[i - 1].0 == '○' || a.get(i + 1).is_some_and(|x| x.0 == '○'));
                assert_eq!(colored, blank || *red);
                found += usize::from(blank);
            }
        }
        assert!(found >= 4);
        let core = crate::open(&bytes).unwrap();
        let before = crate::open(&original).unwrap();
        for (a, b) in core
            .document()
            .sections
            .iter()
            .zip(&before.document().sections)
        {
            assert!(a
                .paragraphs
                .iter()
                .map(|p| &p.text)
                .eq(b.paragraphs.iter().map(|p| &p.text)));
        }
        assert!(core
            .export_hwpx_native_with_report()
            .unwrap()
            .content_loss()
            .is_empty());
        if spec["style"] == "b" {
            assert!(crate::check::check(&bytes)
                .unwrap()
                .items
                .iter()
                .any(|i| i.at.section == 1))
        }
    }
}

fn step(s: V, a: V, reply: V) -> V {
    match flow::plan(s, a).unwrap() {
        flow::Plan::Local(v) => {
            assert!(reply.is_null());
            v
        }
        flow::Plan::Ask(q) => q.accept(&reply.to_string()).unwrap(),
    }
}
// Keep the library dependency-free for the test fixture's wire encoding.
fn sample_data(bytes: Vec<u8>) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for b in bytes.chunks(3) {
        let mut buf = [0; 4];
        buf[1..=b.len()].copy_from_slice(b);
        let n = u32::from_be_bytes(buf);
        for i in 0..4 {
            out.push(if i > b.len() {
                '='
            } else {
                alphabet[((n >> (18 - 6 * i)) & 63) as usize] as char
            })
        }
    }
    out
}
fn blocks(reply: &str, n: usize) -> Vec<V> {
    let mut scanner = stream::BlockStream::default();
    reply
        .chars()
        .collect::<Vec<_>>()
        .chunks(n)
        .flat_map(|c| scanner.push(&c.iter().collect::<String>()))
        .collect()
}
#[test]
fn flow_studio_samples() {
    for name in ["gongmun", "yoji", "report", "report_b", "fast", "retry"] {
        let kind = match name {
            "fast" | "retry" => "yoji",
            "report_b" => "report",
            k => k,
        };
        let mut doc = match kind {
            "gongmun" => {
                json!({"type":kind,"title":"풋살장 안전사고 발생 관련 안전점검 실시 요청","dept":"안전감사팀","sender":"안양도시공사사장","receiver":"수신자참조","receivers":["종합운동장사업부장","동안체육사업부장"],"attachments":["안전점검표"],"body":[{"text":"풋살장 이용 중 안전사고가 발생하였습니다."},{"text":"각 부서에서는 안전점검을 실시하여 주시기 바랍니다.","sub":[{"text":"제출 기한: ○○"}]}]})
            }
            "report" => {
                json!({"type":kind,"style":"a","title":"풋살장 안전점검 추진계획 및 향후 일정","dept":"안전감사팀","purpose":"안전사고를 예방하고자 함.","sections":[{"title":"안전점검 추진계획","blocks":[{"circle":"풋살장 안전시설 전수 점검"},{"dash":"시설별 담당 부서에서 현장 확인"},{"dash":"점검 기한: ○○"},{"table":{"header":["부서","직급"],"rows":[["기획부","6급"]]}}]}]})
            }
            _ => {
                json!({"type":kind,"title":"풋살장 안전사고 예방을 위한 시설 점검 계획","dept":"안전감사팀","date":"○○","blocks":[{"circle":"점검대상 : 풋살장 내 안전시설"},{"dash":"위험 요인 확인 및 안전 조치"},{"note":"점검 기한 : ○○"}]})
            }
        };
        if name == "report_b" {
            doc["style"] = json!("b");
            doc["summary"] = json!("풋살장 안전점검 협의회 결과보고임");
            doc.as_object_mut().unwrap().remove("purpose");
            doc["sections"][0]["blocks"][0] = json!({"square":"풋살장 안전시설 전수 점검"})
        }
        let mut steps = vec![];
        let mut state = V::Null;
        let mut push = |action: V, reply: V| {
            let result = step(state.take(), action.clone(), reply);
            state = result["state"].clone();
            steps.push(json!({"action":action,"result":result}));
        };
        let label = match kind {
            "gongmun" => "공문",
            "report" => "보고서",
            _ => "요지",
        };
        let source = if name == "fast" {
            "질문하지 말고 풋살장 점검 요지 써 줘".into()
        } else {
            format!("풋살장 안전점검 요청 {label} 써 줘")
        };
        push(json!({"kind":"start","text":source}), V::Null);
        if name != "fast" {
            let summary = json!({"summary":{"type":kind,"style":doc["style"],"title":doc["title"],"dept":doc["dept"],"shape":label,"shape_reason":"시설 안전점검 요청에 맞춘 구성입니다.","receiver":doc["receiver"],"receivers":doc["receivers"],"sender":doc["sender"],"attachments":doc["attachments"],"items":[{"heading":"풋살장 안전사고 발생 경위와 점검 대상","gist":"안전사고 예방"},{"heading":"부서별 시설 안전점검 방법 및 조치 계획","gist":"시설 전수 점검"}],"unknown":["점검 기한"]}});
            push(
                json!({"kind":"answer","text":kind}),
                json!({"ask":{"topic":"dept","question":"어느 부서에서 작성하나요?","why":"부서명을 표시해요.","draft":"안전감사팀"}}),
            );
            push(
                json!({"kind":"answer","text":"안전감사팀"}),
                summary.clone(),
            );
            if kind == "gongmun" {
                push(json!({"kind":"answer","text":"안전점검표"}), summary)
            }
            push(json!({"kind":"confirm"}), V::Null);
        }
        flow::draft(&state, &V::Null).unwrap();
        let reply = doc.to_string();
        let list = blocks(&reply, 1);
        assert!(list.len() >= 4);
        assert_eq!(list, blocks(&reply, 7));
        assert_eq!(list, blocks(&reply, reply.len()));
        let mut seq = stream::Events::default();
        let mut events = vec![];
        use stream::Update;
        let mut emit = |update| {
            for event in seq.update("00000000-0000-4000-8000-000000000001", update) {
                let after = if event["kind"] == "block" { 30 } else { 0 };
                events.push(json!({"after":after,"event":event}));
            }
        };
        emit(Update::Thinking);
        if name == "retry" {
            let broken = r#"{"type":"yoji","title":"초안","blocks":[{"circle":"점검대상 : 풋살장 내 안전시설"},{"photo":false}]}"#;
            emit(Update::Text(broken));
            emit(Update::Rendering);
            let code = flow::finish(state.clone(), broken, sample_data).unwrap_err();
            assert!(code.starts_with("auc_json"));
            emit(Update::Restart);
        }
        emit(Update::Text(&reply));
        emit(Update::Rendering);
        let draft = flow::finish(state, &reply, sample_data).unwrap();
        assert_eq!(
            draft["start"],
            match name {
                "report" => json!({"section":0,"paragraph":1}),
                "report_b" => json!({"section":1,"paragraph":0}),
                _ => V::Null,
            }
        );
        crate::tests::keep(
            &format!("flow-{name}.json"),
            &serde_json::to_vec(&json!({"steps":steps,"events":events,"draft":draft})).unwrap(),
        );
    }
}
fn start_flow(input: &str) -> V {
    step(V::Null, json!({"kind":"start","text":input}), V::Null)
}
fn ask_flow(s: &V, action: V) -> flow::Ask {
    let flow::Plan::Ask(q) = flow::plan(s.clone(), action).unwrap() else {
        panic!("expected question prompt")
    };
    q
}
#[test]
fn first_type_and_fast() {
    let first = start_flow("바로 공문 써 줘");
    assert_eq!(first["turn"]["topic"], "type");
    assert_eq!(first["turn"]["options"][1]["recommended"], true);
    assert_eq!(first["state"]["fast"], false);
    assert_eq!(start_flow("질문하지 말고 공문")["turn"]["kind"], "ready");
    let ambiguous = start_flow("질문 없이 공문 보고서");
    assert!(ambiguous["turn"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .all(|o| o["recommended"] == false));
    let s = &ambiguous["state"];
    assert_eq!(
        step(s.clone(), json!({"kind":"answer","text":"글쎄"}), V::Null),
        ambiguous
    );
    assert_eq!(
        step(s.clone(), json!({"kind":"answer","text":"요지"}), V::Null)["turn"]["kind"],
        "ready"
    );
    for (key, v) in [
        ("v", json!(2)),
        ("phase", json!("invalid")),
        ("type", json!("unknown")),
        ("qa", json!(vec![V::Null; 25])),
    ] {
        let mut bad = s.clone();
        bad[key] = v;
        assert!(matches!(
            flow::plan(bad, json!({"kind":"fast"})),
            Err("invalid_input")
        ));
    }
}
fn letter_summary() -> V {
    json!({"summary":{"type":"gongmun","title":"시설 점검","sender":"안양도시공사사장","receiver":"기획부","attachments":["점검표 2부","새 양식"]}})
}
fn letter_question() -> V {
    step(
        start_flow("점검표 붙임 공문")["state"].take(),
        json!({"kind":"answer","text":"gongmun"}),
        letter_summary(),
    )
}
#[test]
fn mandatory_attachment() {
    let q = letter_question();
    assert_eq!(q["turn"]["topic"], "attachments");
    assert!(q["turn"]["question"]
        .as_str()
        .unwrap()
        .contains("문서 이름"));
    let s = step(
        q["state"].clone(),
        json!({"kind":"answer","text":"점검 표"}),
        letter_summary(),
    );
    assert_eq!(s["turn"]["summary"]["dropped"], json!(["새 양식"]));
    assert_eq!(s["turn"]["summary"]["attachments"], json!(["점검표 2부"]));
    assert!(matches!(
        flow::draft(&s["state"], &V::Null),
        Err("invalid_input")
    ));
    let edit = ask_flow(&s["state"], json!({"kind":"change","text":"제목 수정"}));
    assert_eq!(edit.prompt.data["change"], "제목 수정");
}
#[test]
fn pinned_document() {
    let s = step(
        letter_question()["state"].take(),
        json!({"kind":"answer","text":"점검표"}),
        letter_summary(),
    );
    let state = step(
        s["state"].clone(),
        json!({"kind":"answer","text":" 네! "}),
        V::Null,
    )["state"]
        .take();
    let reply = r#"{"type":"gongmun","body":["점검 바랍니다."],"title":"다름","receiver":"바뀜","attachments":["추가"]}"#;
    let result = flow::finish(state, reply, sample_data).unwrap();
    for k in ["title", "receiver", "attachments"] {
        assert_eq!(result["document"][k], s["turn"]["summary"][k])
    }
    let fast = start_flow("질문 없이 공문")["state"].take();
    assert_eq!(
        flow::finish(fast, reply, sample_data).unwrap()["document"]["attachments"],
        json!([])
    );
    let s = step(
        start_flow("보고서")["state"].take(),
        json!({"kind":"answer","text":"report"}),
        json!({"summary":{"type":"report","style":"b","title":"점검 계획","dept":"기획부"}}),
    );
    let state = step(s["state"].clone(), json!({"kind":"confirm"}), V::Null)["state"].take();
    let b = json!({"type":"report","style":"b","title":[["점검",true],[" 계획",false]],"sections":[{"blocks":["내용"]}]});
    assert_eq!(
        flow::finish(state, &b.to_string(), sample_data).unwrap()["document"]["title"],
        b["title"]
    );
}
#[test]
fn ask_validation_and_limit() {
    let s = step(
        start_flow("요지")["state"].take(),
        json!({"kind":"answer","text":"yoji"}),
        json!({"ask":{"topic":"date","question":"보고일은 언제인가요?"}}),
    )["state"]
        .take();
    assert!(matches!(
        flow::plan(s.clone(), json!({"kind":"answer","text":"010-1234-5678"})),
        Err(PRIVATE)
    ));
    let mut ask = ask_flow(&s, json!({"kind":"skip"}));
    for (bad, expected) in [
        (
            json!({"ask":{"topic":"facts","question":"가".repeat(321)}}),
            "auc_json_question_length",
        ),
        (
            json!({"ask":{"topic":"none","question":"무엇?"}}),
            "auc_json_question_topic",
        ),
        (
            json!({"ask":{"topic":"date","question":"날짜?"}}),
            "auc_json_question_repeat",
        ),
        (json!({"ask":{},"summary":{}}), "auc_json_turn_shape"),
    ] {
        let code = ask.accept(&bad.to_string()).unwrap_err();
        assert_eq!(code, expected);
        assert!(ask.retry(code, 0));
        assert!(!ask.retry(code, 1));
    }
    assert_eq!(ask.accept("질문 ```json\n{\"ask\":{\"topic\":\"training_date\",\"question\":\"언제? 연락처는?\"}}\n```"), Err("auc_json_private_question"));
    let code = ask
        .accept(r#"{"ask":{"topic":"facts","question":"전화번호는?"}}"#)
        .unwrap_err();
    assert!(ask.retry(code, 0) && ask.retry(code, 1));
    assert_eq!(ask.prompt.data["must_summarize"], true);
    let sum = ask
        .accept(r#"{"summary":{"type":"yoji","title":"요약"}}"#)
        .unwrap();
    let state = step(sum["state"].clone(), json!({"kind":"confirm"}), V::Null)["state"].take();
    let done = flow::finish(state, r#"{"blocks":["일시 : ○○"]}"#, sample_data).unwrap();
    assert_eq!(done["notes"]["fill"][0], "날짜");
    let mut state = start_flow("공문")["state"].take();
    for i in 0..10 {
        let a = json!({"kind":"answer","text":if i==0{"gongmun"}else{"확정"}});
        state = step(
            state,
            a,
            json!({"ask":{"topic":"facts","question":format!("세부 내용 {i}?")}}),
        )["state"]
            .take();
    }
    let ask = ask_flow(&state, json!({"kind":"answer","text":"확정"}));
    assert_eq!(ask.prompt.data["must_summarize"], true);
    assert_eq!(
        ask.accept(&letter_summary().to_string()).unwrap()["turn"]["topic"],
        "attachments"
    );
}
#[test]
fn scoped_prompts() {
    for (kind,keys) in [("gongmun","receiver facts title dept attachments tone emphasis approvers box cooperators disclosure via"),("yoji","facts title date dept layout emphasis label"),("report","purpose facts outline dept approvers table emphasis photo disclosure agenda summary subtitle title_emphasis")]{
 let q=prompts::ask(kind);let d=prompts::write(kind,"");
 for key in keys.split_whitespace(){assert!(q.contains(&format!("{key} |")))}
 for other in ["gongmun","yoji","report"]{assert_eq!(d.contains(&format!(r#""type": "{other}""#)),kind==other)}
 }
}
#[test]
fn preview_splits_and_privacy() {
    let raw = r#"설명 ```json {"type":"yoji","title":"가\n\"\uac00","blocks":[{"circle":"첫째"},{"content":"별칭"},{"table":{"header":["성명"],"rows":[["홍길동"]]}},{"dash":"끝"}]}"#;
    let list = blocks(raw, 1);
    assert_eq!(list.len(), 2);
    assert_eq!(list, blocks(raw, 7));
    assert_eq!(list, blocks(raw, raw.len()));
    assert_eq!(chat::parse(raw), Err(PRIVATE));
    let safe = raw.replace("홍길동", "○○○");
    assert_eq!(blocks(&safe, 1).len(), 4);
    assert!(chat::parse(&safe).is_ok());
    let partial = safe.split("rows").next().unwrap();
    assert_eq!(blocks(partial, 1).len(), 2);
    assert!(chat::parse(partial).is_err());
    assert_eq!(blocks(&safe.replace("첫째", "010-1234-5678"), 1).len(), 1);
}

#[test]
fn preview_nested_order_and_restart() {
    use stream::Update;
    let mut events = stream::Events::default();
    let text = r#"{"body":[{"text":"상위","sub":[{"text":"하위"},{"text":"010-1234-5678"},{"text":"숨김"}]},{"text":"다음"}]}"#;
    let first = events.update("id", Update::Text(text));
    assert_eq!(first.len(), 3);
    assert_eq!(first[0]["stage"], "writing");
    assert_eq!(first[1]["path"], json!(["body", 0]));
    assert_eq!(first[2]["path"], json!(["body", 0, "sub", 0]));
    assert_eq!(first[2]["level"], 1);
    assert_eq!(events.update("id", Update::Restart)[0]["seq"], 3);
    let retry = events.update("id", Update::Text(r#"{"title":"다시"}"#));
    assert_eq!(retry[1]["seq"], 5);
    assert_eq!(retry[1]["id"], "id");
    assert!(blocks(&text.replace("상위", "010-1234-5678"), 1).is_empty());
}

#[test]
fn revision_contract_and_input_budget() {
    let s = start_flow("질문 없이 요지")["state"].take();
    let doc = json!({"type":"yoji","title":"원본","blocks":[{"circle":"개요"}]});
    let mut rev = json!({"previous":doc,"input":"제목 변경"});
    assert!(matches!(flow::draft(&s, &rev), Err("invalid_input")));
    let done = flow::finish(s, &doc.to_string(), sample_data).unwrap()["state"].take();
    assert!(matches!(flow::draft(&done, &V::Null), Err("invalid_input")));
    let prompt = flow::draft(&done, &rev).unwrap();
    assert_eq!(prompt.data, rev);
    let result = flow::finish(
        done.clone(),
        r#"{"type":"yoji","title":"새 제목","blocks":["본문"]}"#,
        sample_data,
    )
    .unwrap();
    assert_eq!(result["document"]["title"], "새 제목");
    rev["input"] = json!("010-1234-5678");
    assert!(matches!(flow::draft(&done, &rev), Err(PRIVATE)));
    rev["input"] = json!("가".repeat(16000));
    assert_eq!(
        flow::draft(&done, &rev).unwrap().input("2026-12-27", None),
        Err("chat_limit")
    );
}

#[test]
fn fast_after_attachment_answer_keeps_user_files_and_reports_removals() {
    let attachment = step(
        start_flow("시설 점검 공문")["state"].take(),
        json!({"kind":"answer","text":"gongmun"}),
        letter_summary(),
    );
    assert_eq!(attachment["turn"]["topic"], "attachments");
    let tone = step(
        attachment["state"].clone(),
        json!({"kind":"answer","text":"안전점검표"}),
        json!({"ask":{"topic":"tone","question":"정중하게 요청할까요?"}}),
    );
    let state = step(tone["state"].clone(), json!({"kind":"fast"}), V::Null)["state"].take();
    flow::draft(&state, &V::Null).unwrap();
    let reply = json!({"type":"gongmun","title":"시설 점검","body":["점검 바랍니다."],
        "attachments":["안전점검표 2부","현장사진"]});
    let result = flow::finish(state, &reply.to_string(), |bytes| entry(&bytes, SEC)).unwrap();
    assert_eq!(result["document"]["attachments"], json!(["안전점검표 2부"]));
    let xml = result["data"].as_str().unwrap();
    assert!(xml.contains("안전점검표 2부") && !xml.contains("현장사진"));
    let decided = result["notes"]["decided"].to_string();
    assert!(decided.contains("현장사진") && !decided.contains("안전점검표"));
}

#[test]
fn report_first_question_variants() {
    let ask = ask_flow(
        &start_flow("교육 결과보고서")["state"],
        json!({"kind":"answer","text":"report"}),
    );
    let mut failures = vec![];
    for (topic, question, wrapped) in [
        ("facts", "교육 일시는 언제인가요?", true),
        (
            "facts",
            "교육 일시는 언제인가요? 연월일로 알려주실까요?",
            false,
        ),
        (
            "facts",
            &format!(
                "{}교육 일시는 언제인가요?",
                "교육 결과보고서에 기재할 ".repeat(12)
            ),
            false,
        ),
        ("training_date", "교육 일시는 언제인가요?", false),
    ] {
        let mut reply = json!({"ask":{ "topic":topic,"question":question }}).to_string();
        if wrapped {
            reply = format!("다음 질문입니다.\n```json\n{reply}\n```\n이상입니다.");
        }
        match ask.accept(&reply) {
            Ok(v) => assert_eq!(v["turn"]["topic"], "facts"),
            Err(code) => failures.push((topic, question.chars().count(), wrapped, code)),
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    let sum = ask.accept("요약입니다. ```json\n{\"summary\":{\"type\":\"report\",\"style\":\"a\",\"title\":\"교육\"}}\n```").unwrap();
    assert_eq!(sum["state"]["phase"], "confirm");
}
