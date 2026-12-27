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
    assert!(prompts::instructions("").contains("○○"));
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
    for name in [
        "gongmun", "yoji", "report", "report_b", "fast", "retry", "revise",
    ] {
        let kind = match name {
            "fast" | "retry" => "yoji",
            "report_b" => "report",
            "revise" => "gongmun",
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
        let mut turns = vec![];
        let mut state = V::Null;
        let mut push = |text: &str, reply: &str| {
            let result = flow::accept(&state, &json!(text), reply).unwrap();
            let mut stream = stream::ChatEvents::default();
            let events: Vec<_> = reply
                .chars()
                .collect::<Vec<_>>()
                .chunks(5)
                .filter_map(|c| {
                    stream.push(
                        "00000000-0000-4000-8000-000000000001",
                        &c.iter().collect::<String>(),
                    )
                })
                .map(|event| json!({"after":30,"event":event}))
                .collect();
            state = result["state"].clone();
            turns.push(json!({"text":text,"events":events,"result":result}));
        };
        if name == "fast" {
            push("질문하지 말고 풋살장 점검 요지 써 줘", "[[작성]]")
        } else {
            push(
                "풋살장 안전점검 요청",
                "어떤 문서로 만들까요? ① 요지 ② 공문서 ③ 보고서",
            );
            push(
                match kind {
                    "gongmun" => "② 공문서로 해 줘",
                    "report" => "③ 보고서로 해 줘",
                    _ => "① 요지로 해 줘",
                },
                "**작성 부서**는 어디인가요? <b>예시</b>",
            );
            push("안전감사팀", "점검 기한은 언제인가요?");
            if name == "retry" {
                push("더 묻지 말고 지금까지 내용으로 바로 만들어 줘", "[[작성]]")
            } else {
                push("모름", "붙임이 있나요?");
                push(
                    if kind == "gongmun" {
                        "안전점검표"
                    } else {
                        "없어"
                    },
                    &format!(
                        "이렇게 쓰겠습니다.\n제목 {}\n부서 안전감사팀",
                        doc["title"].as_str().unwrap()
                    ),
                );
            }
        }
        let mut text = V::Null;
        if name == "revise" {
            state = flow::finish(&state, &text, &doc.to_string(), false, sample_data).unwrap()
                ["state"]
                .take();
            doc["title"] = json!("풋살장 시설 점검 요청");
            text = json!("제목 변경");
        }
        flow::draft(&state, &text, None).unwrap();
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
            let code = flow::finish(&state, &text, broken, false, sample_data).unwrap_err();
            assert!(code.starts_with("auc_json"));
            emit(Update::Restart);
        }
        emit(Update::Text(&reply));
        emit(Update::Rendering);
        let draft = flow::finish(&state, &text, &reply, name == "retry", sample_data).unwrap();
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
            &serde_json::to_vec(
                &json!({"turns":turns,"draft":{"text":text,"events":events,"result":draft}}),
            )
            .unwrap(),
        );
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
fn free_chat_and_markers() {
    let accept = |s: &str| flow::accept(&V::Null, &json!("자료"), s).unwrap();
    for reply in ["질문? 두 개?", "\n\n", "English", "[[작성]] 할까요?"] {
        let a = accept(reply);
        assert_eq!(a["next"], "ask");
        assert!(!a["reply"].as_str().unwrap().contains("[["));
    }
    for reply in [
        "[[작성]]",
        " \n[[작성]]  ",
        "네. [[작성]]",
        r#"{"body":["내용"]}"#,
    ] {
        let a = accept(reply);
        assert_eq!(a["next"], "write");
        assert_eq!(a["reply"], "");
        assert_eq!(a["state"]["messages"][1]["text"], "[[작성]]");
    }
    assert_eq!(accept("이렇게 쓰겠습니다.\n제목\n내용")["next"], "confirm");
    assert_eq!(accept("① 요지")["kinds"], true);
    assert_eq!(accept("문서 이름을 알려 주세요")["notice"], "");
    assert_eq!(accept("성함이 어떻게 되나요?")["notice"], "privacy");
    assert_eq!(flow::chat(&V::Null, &json!("010-1234-5678")), Err(PRIVATE));
}
#[test]
fn chat_stream_boundaries() {
    for (raw, want) in [
        ("[참고] 내용[[작성]]", "[참고] 내용"),
        ("[[작성]]", ""),
        ("  {\"body\":[]}", ""),
        ("\n```json\n{}", ""),
        ("네[[JSON]]", "네"),
    ] {
        let mut events = stream::ChatEvents::default();
        let got: String = raw
            .chars()
            .filter_map(|c| events.push("id", &c.to_string()))
            .map(|v| v["text"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(got, want);
    }
    assert!(blocks(r#"{"decided":["숨김"]}"#, 1).is_empty());
}
#[test]
fn state_limits() {
    let mut state = flow::accept(&V::Null, &json!("첫"), "답").unwrap()["state"].take();
    let send = |s: &V| flow::chat(s, &json!("다음"));
    for (k, v) in [
        ("v", json!(1)),
        (
            "messages",
            json!([{"role":"assistant","text":"a"},{"role":"user","text":"b"}]),
        ),
        ("document", json!({})),
    ] {
        let mut bad = state.clone();
        bad[k] = v;
        assert_eq!(send(&bad), Err("invalid_input"));
    }
    assert_eq!(
        flow::chat(&V::Null, &json!("a".repeat(6001))),
        Err("chat_limit")
    );
    state["messages"][1]["text"] = json!("가".repeat(39997));
    assert!(send(&state).is_ok());
    state["messages"][1]["text"] = json!("가".repeat(39998));
    assert_eq!(send(&state), Err("chat_limit"));
    state["messages"][1]["text"] = json!("답");
    let pair = state["messages"].as_array().unwrap().clone();
    state["messages"] = V::Array(pair.into_iter().cycle().take(80).collect());
    assert_eq!(send(&state), Err("chat_limit"));
}
#[test]
fn approval_files_and_revisions() {
    let s = flow::accept(
        &V::Null,
        &json!("공문"),
        "이렇게 쓰겠습니다\n붙임 안전점검표",
    )
    .unwrap()["state"]
        .take();
    let input = flow::draft(&s, &V::Null, None).unwrap();
    assert_eq!(input[2]["content"], "네, 이대로 만들어 줘.");
    assert_eq!(input[3]["content"], "[[작성]]");
    assert_eq!(input[4]["content"], "[[JSON]]");
    let first = r#"{"title":"요청","body":["내용"],"attachments":["안전점검표 2부","없는 것"]}"#;
    let result = flow::finish(&s, &V::Null, first, false, sample_data).unwrap();
    assert_eq!(result["document"]["attachments"], json!(["안전점검표 2부"]));
    assert!(result["notes"]["decided"][0]
        .as_str()
        .unwrap()
        .contains("없는 것"));
    let mut state = result["state"].clone();
    for (idx, title) in ["변경", "다시"].iter().enumerate() {
        let user = json!(title);
        let input = flow::draft(&state, &user, None).unwrap();
        assert_eq!(input.len(), 7 + idx * 2);
        assert_eq!(
            input[input.len() - 2]["content"],
            state["document"].to_string()
        );
        for (i, m) in input.iter().enumerate() {
            assert_eq!(m["role"], if i % 2 == 0 { "user" } else { "assistant" })
        }
        let reply = json!({"title":title,"blocks":["개요"]}).to_string();
        state = flow::finish(&state, &user, &reply, false, sample_data).unwrap()["state"].take();
        assert_eq!(state["document"]["type"], "yoji");
        assert_eq!(state["document"]["title"], *title);
    }
}
#[test]
fn mixed_emphasis_and_decisions() {
    let raw = json!({"type":"report","style":"b","title":[["ESG ",false],["협의회",true]," 결과보고"],"summary":["결과",true],"sections":[{"title":"회의","blocks":[{"square":"안건"}]}],"items":["가","나"],"receivers":["가","나"],"table":{"rows":[["가",true]]}});
    for decided in [
        V::Null,
        json!("문자"),
        json!([1, 2]),
        json!(["010-1234-5678", "판단"]),
    ] {
        let mut reply = raw.clone();
        reply["decided"] = decided;
        let parsed = chat::parse(&reply.to_string()).unwrap();
        let doc = &parsed["document"];
        assert_eq!(doc["title"][2], json!([" 결과보고", false]));
        assert_eq!(doc["summary"], json!([["결과", true]]));
        for key in ["items", "receivers", "table"] {
            assert_eq!(doc[key], raw[key])
        }
        assert!(!parsed.to_string().contains("010"));
        render_with_start(doc.to_string().as_bytes()).unwrap();
    }
}
#[test]
fn one_retry_and_yoji_overflow() {
    let s = flow::accept(&V::Null, &json!("바로 요지"), "[[작성]]").unwrap()["state"].take();
    for (code, needle) in [
        ("auc_privacy", "개인정보"),
        ("auc_json_type", "auc_json_type"),
        ("auc_pages", "한 장"),
    ] {
        assert!(flow::retryable(code));
        let input = flow::draft(&s, &V::Null, Some(code)).unwrap();
        assert_eq!(input.len(), 3);
        assert!(input[2]["content"].as_str().unwrap().contains(needle));
    }
    let long = json!({"title":"요지","blocks":vec!["점검";65]}).to_string();
    assert_eq!(
        flow::finish(&s, &V::Null, &long, false, sample_data),
        Err("auc_pages")
    );
    let result = flow::finish(&s, &V::Null, &long, true, sample_data).unwrap();
    assert!(result["notes"]["decided"][0]
        .as_str()
        .unwrap()
        .contains("한 장"));
}

#[test]
fn report_and_yoji_photo_captions() {
    for (photo, expected) in [
        (json!(["교체 전 조명", "", " ", null]), "교체 전 조명"),
        (json!(["전", "중", "후", "완료"]), "전, 중, 후, 완료"),
        (json!(true), ""),
        (V::Null, ""),
        (json!("현장 사진"), "현장 사진"),
    ] {
        let raw = json!({"type":"report","style":"a","sections":[{"blocks":[{"photo":photo}]}]});
        let doc = chat::parse(&raw.to_string()).unwrap()["document"].take();
        assert_eq!(doc["sections"][0]["blocks"][0]["photo"], expected);
        render_with_start(doc.to_string().as_bytes()).unwrap();
    }
    let doc = chat::parse(r#"{"blocks":[{"photo":true}]}"#).unwrap()["document"].take();
    assert_eq!(doc["blocks"][0]["photo"], json!([]));
    render_with_start(doc.to_string().as_bytes()).unwrap();
    let b = chat::parse(r#"{"type":"report_b","sections":[{"blocks":[{"photo":true}]}]}"#).unwrap();
    assert_eq!(b["document"]["sections"][0]["blocks"][0]["photo"], true);
}

#[test]
fn assistant_privacy_scope() {
    let user = json!("회의 결과 보고서");
    for line in [
        "참석자 성명: 개인정보 보호를 위해 ○○○로 표기",
        "담당자: 미확인",
        "성명: 표시하지 않음",
        "성명: 생략",
    ] {
        let summary = format!("이렇게 쓰겠습니다.\n{line}");
        let result = flow::accept(&V::Null, &user, &summary).unwrap();
        assert_eq!(result["next"], "confirm");
        flow::chat(&result["state"], &json!("수정해 줘")).unwrap();
        let raw = json!({"blocks":[line]}).to_string();
        flow::finish(&result["state"], &V::Null, &raw, false, sample_data).unwrap();
    }
    // A reply that still matches the name detector must not poison subsequent turns.
    let state = flow::accept(&V::Null, &user, "담당자: 확인중").unwrap()["state"].take();
    assert!(privacy::json(&state["messages"][1]["text"]));
    flow::chat(&state, &user).unwrap();
    flow::draft(&state, &V::Null, None).unwrap();
    for line in ["성명: 홍길동", "010-1234-5678", "test@example.org"] {
        assert_eq!(flow::chat(&state, &json!(line)), Err(PRIVATE));
        let raw = json!({"blocks":[line]}).to_string();
        assert_eq!(
            flow::finish(&state, &V::Null, &raw, false, sample_data),
            Err(PRIVATE)
        );
        let mut forged = state.clone();
        forged["messages"][0]["text"] = json!(line);
        assert_eq!(flow::chat(&forged, &user), Err(PRIVATE));
        forged = state.clone();
        forged["document"] = json!({"blocks":[line]});
        assert_eq!(flow::draft(&forged, &user, None), Err(PRIVATE));
    }
}

#[test]
fn summary_priority() {
    assert!(flow::instructions("").contains("묻지 말라고 했더라도"));
}
#[test]
fn fullwidth_question() {
    let result = flow::accept(&V::Null, &json!("자료"), "맞나요？ [[작성]]").unwrap();
    assert_eq!(result["next"], "ask");
    assert_eq!(result["reply"], "맞나요？");
}
#[test]
fn privacy_notice_context() {
    for reply in [
        "작성 부서 이름을 알려 주세요",
        "팀 이름을 알려 주세요",
        "기관 이름을 알려 주세요",
        "시설 이름을 알려 주세요",
        "담당자 이름은 알려 주지 않으셔도 됩니다",
        "이름을 적어 넣지 마세요",
    ] {
        assert_eq!(
            flow::accept(&V::Null, &json!("자료"), reply).unwrap()["notice"],
            ""
        );
    }
}
#[test]
fn missing_attachments() {
    let state = flow::accept(&V::Null, &json!("공문"), "[[작성]]").unwrap();
    let finish = |reply| flow::finish(&state["state"], &V::Null, reply, false, sample_data);
    assert_eq!(
        finish(r#"{"title":"요청","body":["내용"]}"#).unwrap()["document"]["attachments"],
        json!([])
    );
    assert_eq!(
        finish(r#"{"title":"요청","body":["내용"],"attachments":"잘못된 목록"}"#),
        Err("auc_json_list")
    );
}
