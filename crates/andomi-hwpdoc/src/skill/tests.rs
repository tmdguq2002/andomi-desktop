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
        let bytes = if blocked {
            assert_eq!(render(&data), Err(PRIVATE));
            build(&spec).unwrap()
        } else {
            render(&data).unwrap()
        };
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
