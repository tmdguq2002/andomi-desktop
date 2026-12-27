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
    assert!(chat::RULES.contains("자료에 없는 숫자·이름·날짜") && chat::RULES.contains("○○"));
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

#[test]
fn chat_studio_samples() {
    let mut b = json!({"type":"report","style":"b","title":"시설 점검 회의 결과보고","dept":"기획팀","summary":"시설 점검 추진 방안을 논의함","sections":[{"title":"회의 결과","blocks":[{"square":"결정 사항 ○○"},{"dash":"장소 [확인]"},{"table":{"header":["구분","성명","인원"],"rows":[["기획부","○○○","○○명"]]}}]}],
        "questions":[{"path":["sections",0,"blocks",0,"square"],"question":"결정 사항 ○○에 무엇을 넣을까요?"}]});
    let first = b.to_string();
    b.as_object_mut().unwrap().remove("questions");
    b["sections"][0]["blocks"][0]["square"] = json!("결정 사항 시범 운영 결정");
    let answered = b.to_string();
    b["title"] = json!("제목 변경");
    let second = json!({"section":1,"paragraph":0});
    let a = r#"설명
```json
{"type":"report","title":"1차 시설 점검 계획","dept":"기획팀","purpose":"점검하고자 함.","date":"","subtitle":"",
 "sections":[{"title":"담당자 회의","blocks":[{"circle":"참석 17명"},
 {"dash":"14:00 예산 10,000천원"},{"dash":"시설 8개소"},
 {"dash":"장소: ○○○"},{"dash":"○까지 메일로 제출"},{"dash":"추후 확정"}]}]}
```"#;
    let yoji = r#"{"type":"yoji","title":"계획","dept":"","date":"2026. 12. 28.","blocks":["장소 [미정]"]}"#;
    let gongmun = r#"{"type":"gongmun","title":"안내","receiver":"기획팀","sender":"공사","date":"","body":["안내합니다."]}"#;
    for (name, reply, start) in [
        ("b", first, second.clone()),
        ("answered", answered, second.clone()),
        ("updated", b.to_string(), second),
        ("a", a.into(), json!({"section":0,"paragraph":1})),
        ("yoji", yoji.into(), V::Null),
        ("gongmun", gongmun.into(), V::Null),
    ] {
        let mut bundle = if name == "b" {
            use std::{
                future::{ready, Future},
                pin::pin,
                task::{Context, Poll, Waker},
            };
            let retry = chat::parse_or_retry(r#"{"question":"목적은?"}"#, |code| {
                assert_eq!(code, "auc_json_type");
                ready(Ok(reply))
            });
            let Poll::Ready(result) = pin!(retry).poll(&mut Context::from_waker(Waker::noop()))
            else {
                panic!("fixture must complete immediately");
            };
            result.unwrap()
        } else {
            chat::parse(&reply).unwrap()
        };
        let (bytes, actual) = render_with_start(bundle["document"].to_string().as_bytes()).unwrap();
        assert_eq!(actual, start);
        bundle["start"] = actual;
        bundle["data"] = json!(bytes);
        crate::tests::keep(
            &format!("chat-{name}.json"),
            &serde_json::to_vec(&bundle).unwrap(),
        );
    }
}
