use super::*;
use crate::{
    dock::{place, Rect},
    layout::{plan, Cover},
    mock::MockHwp,
    revert::History,
    template::PreviewStore,
};
use proptest::prelude::*;
use std::collections::HashMap;
fn rules() -> Rules {
    Rules::default_rules()
}
fn ops(s: &str) -> Vec<DocOp> {
    let r = rules();
    let p = parse(s, &r);
    assert!(p.ok(), "{:?}", p.issues);
    plan(&p.blocks, &r)
}
#[test]
fn golden_plans() {
    let cases = [
        "# 제목",
        "## 배경\n### 가\n#### 대상\n##### 항목\n## 내용\n### 나",
        "- 일",
        "  - 이",
        "    - 삼",
        "      - 사",
        "* 안내",
        "※ 참고",
        "본문 **강조**",
        "| A | B |\n|:---:|---:|\n|가\\|나|다|",
        "```조직도\n- 사장\n  - 기획\n  - 인사\n```",
    ];
    let plans = cases.map(ops);
    let snapshot = serde_json::to_string_pretty(&plans).unwrap();
    assert_eq!(snapshot, include_str!("plans.json").trim_end());
}
#[test]
fn rules_and_units() {
    let r = rules();
    assert!(r.validate().is_ok());
    assert_eq!(units::pt_to_hu(13.2), 1320);
    assert_eq!(units::mm_to_hu(25.4), 7200);
    assert_eq!(load_rules(Some("{}")).rules, r);
    assert!(load_rules(Some(r#"{"body":{"size":0}}"#)).warning.is_some());
    let user = load_rules(Some(r#"{"levels":[{"id":"l3","symbol":"-"}]}"#));
    assert_eq!(user.rules.level(BulletId::L3).symbol, "-");
}
#[test]
fn parser_boundaries() {
    let r = rules();
    for (ok, bad, code) in [
        ("가".repeat(20000), "가".repeat(20001), IssueCode::TooLarge),
        (
            "문단\n".repeat(400),
            "문단\n".repeat(401),
            IssueCode::TooLarge,
        ),
        (
            "### 항목\n".repeat(14),
            "### 항목\n".repeat(15),
            IssueCode::HeadingOverflow,
        ),
        (
            "\t- 내용\r\n".into(),
            "가\u{1f}".into(),
            IssueCode::ControlChar,
        ),
        (
            "# 제목".into(),
            "본문\n# 제목".into(),
            IssueCode::TitleNotFirst,
        ),
        (
            "|A|B|\n|---|---|\n|가|".into(),
            "|A|\n|---|\n|가|나|".into(),
            IssueCode::TableShape,
        ),
        (
            format!("|{}|\n|---|", "가".repeat(500)),
            format!("|{}|\n|---|", "가".repeat(501)),
            IssueCode::CellTooLong,
        ),
    ] {
        assert!(parse(&ok, &r).ok());
        assert!(parse(&bad, &r).issues.iter().any(|i| i.code == code));
    }
    let table = |m: usize, n: usize| {
        format!(
            "|{}\n|{}\n{}",
            "가|".repeat(n),
            "---|".repeat(n),
            format!("|{}\n", "값|".repeat(n)).repeat(m - 1)
        )
    };
    assert!(parse(&table(30, 10), &r).ok());
    assert!(!parse(&table(31, 10), &r).ok());
    assert!(!parse(&table(30, 11), &r).ok());
    let org = |n| format!("```조직도\n- 대표\n{}```", "  - 팀\n".repeat(n));
    assert!(parse(&org(39), &r).ok());
    assert!(!parse(&org(40), &r).ok());
    assert!(!parse("```조직도\n- 대표\n- 대표\n```", &r).ok());
    assert_eq!(
        parse("#### 건너뜀\n   - 들여쓰기", &r)
            .issues
            .iter()
            .map(|i| i.code)
            .collect::<Vec<_>>(),
        [IssueCode::LevelSkip, IssueCode::IndentRounded]
    );
    assert_eq!(ops("\t- 항목\r\n"), ops("    - 항목"));
    assert_eq!(md::split_cells("|a\\|b|c|"), ["a|b", "c"]);
    assert!(matches!(
        &ops("\\- 목록 아님")[0],
        DocOp::Paragraph {
            role: Role::Body,
            ..
        }
    ));
}
#[test]
fn bullet_idempotence_and_limits() {
    let mut d = MockHwp::new("한글🧪\n\n둘");
    d.select_all();
    for level in ["l1", "l1", "l2", "none"] {
        assert_eq!(exec::bullet(&mut d, &rules(), level), Ok(2));
        let prefix = match level {
            "l1" => "□ ",
            "l2" => "○ ",
            _ => "",
        };
        assert_eq!(d.lines.join("\n"), format!("{prefix}한글🧪\n\n{prefix}둘"));
    }
    d.selected.range.end.list = 1;
    assert_eq!(
        exec::bullet(&mut d, &rules(), "l1"),
        Err(DocError::Hwp(HwpError::UnsupportedSelection))
    );
    let mut d = MockHwp::new(&"가\n".repeat(501));
    d.select_all();
    assert_eq!(
        exec::bullet(&mut d, &rules(), "l1"),
        Err(DocError::TooLarge)
    );
    assert!(d.actions.is_empty());
}
#[test]
fn cover_front_and_denied_logo() {
    let mut d = MockHwp::new("기존 본문\n내용");
    d.select_all();
    d.deny_logo = true;
    let mut c = Cover {
        title: "계획".into(),
        date: "2028-02-29".into(),
        subtitle: None,
        org: None,
        logo: Some(SizeHu {
            width: 100,
            height: 100,
        }),
    };
    assert_eq!(exec::cover(&mut d, &rules(), &c), Ok("denied"));
    assert_eq!(
        d.lines,
        [
            "계획",
            "2028. 2. 29.",
            "",
            "안양도시공사",
            "기존 본문",
            "내용"
        ]
    );
    assert_eq!(d.selected.range.start.para, 4);
    assert!(exec::same_title(&mut d, "계획").unwrap());
    c.date = "2027-02-29".into();
    assert_eq!(
        exec::cover(&mut d, &rules(), &c),
        Err(DocError::InvalidInput)
    );
}
#[test]
fn exact_and_changed() {
    let r = rules();
    let mut d = MockHwp::new("기존");
    d.select_all();
    let mut h = History::default();
    let source = "# 제목\r\n\n   - 항목 **강조**\n|A|\n|---|\n|값|";
    exec::apply(&mut d, &r, &mut h, source, "selection").unwrap();
    let restored = exec::revert(&mut d, &r, &mut h, false).unwrap();
    assert!(restored.exact);
    assert_eq!(restored.markdown, source);
    d.lines[1] = "○ 변경".into();
    assert!(exec::revert(&mut d, &r, &mut h, true).is_err());
    d.select_all();
    d.actions.clear();
    assert!(matches!(
        exec::revert(&mut d, &r, &mut h, true),
        Err(DocError::RevertUnavailable)
    ));
    let changed = exec::revert(&mut d, &r, &mut h, false).unwrap();
    assert!(!changed.exact);
    assert!(changed.markdown.contains("  - 변경"));
    assert!(changed.markdown.contains("| 값 |"));
    assert_eq!(d.tables.len(), 1);
    assert!(d.actions.is_empty());
}
#[test]
fn unrecorded_numbered_selection_is_preview_only() {
    let source = "9. 기존 금액\n10. 기존 수량";
    let mut d = MockHwp::new(source);
    d.select_all();
    let mut h = History::default();
    let r = rules();
    let preview = exec::revert(&mut d, &r, &mut h, false).unwrap();
    assert!(!preview.exact);
    assert_eq!(preview.markdown, "## 기존 금액\n## 기존 수량");
    assert!(matches!(
        exec::revert(&mut d, &r, &mut h, true),
        Err(DocError::RevertUnavailable)
    ));
    assert_eq!(d.lines.join("\n"), source);
    assert!(!d.actions.contains(&"Delete"));
    assert!(d.actions.is_empty());
}
#[test]
fn history_limits() {
    let mut h = History::default();
    let mut range = Range::default();
    for i in 0..21 {
        range.end.pos = i;
        h.record(1, range, &[], &i.to_string());
    }
    assert!(h.lookup(1, Range::default(), &[]).is_none());
    assert_eq!(h.lookup(1, range, &[]), Some("20"));
    h.record(2, range, &[], "다른 문서");
    assert!(h
        .lookup(2, range, &[ReadBlock::Paragraph("다름".into())])
        .is_none());
    for key in 3..22 {
        h.record(key, range, &[], &"가".repeat(20000));
    }
    assert!(h.latest(1).is_none());
    assert_eq!(h.latest(21), Some(range));
    h.clear();
    assert!(h.latest(21).is_none());
}
#[test]
fn ai_fields_and_consent() {
    let forms = template::templates();
    assert_eq!(
        forms
            .iter()
            .map(|t| t.title.as_str())
            .take(3)
            .collect::<Vec<_>>(),
        ["요지", "결과서", "공문서"]
    );
    for t in &forms[..3] {
        let mut input: HashMap<_, _> = t
            .fields
            .iter()
            .map(|f| (f.id.clone(), "가".repeat(f.max)))
            .collect();
        let rendered = template::render(&t.id, &input, None).unwrap();
        assert!(rendered.contains("○○○@auc.or.kr"));
        assert!(!rendered.contains("{{"));
        assert!(t.fields.iter().all(|f| !f.question.is_empty()));
        if t.id == "gongmun" {
            input.insert("attachments".into(), "내부용 붙임 2부".into());
            input.insert("approval".into(), "내부결재직위".into());
            let preview = template::render(&t.id, &input, None).unwrap();
            assert!(!preview.contains("내부용 붙임") && !preview.contains("내부결재직위"));
            input.remove("attachments");
            assert!(template::render(&t.id, &input, None).is_err());
        }
    }
    let fields = HashMap::from([
        ("subject".into(), " {{budget}} ".into()),
        ("content".into(), "내용".into()),
    ]);
    let msg = template::render("yoji", &fields, None).unwrap();
    assert!(msg.contains("제목: {{budget}}"));
    assert!(msg.contains("소요 예산: ○○"));
    assert!(!msg.contains("참고 자료:"));
    assert!(template::render("yoji", &HashMap::new(), None).is_err());
    let n = template::render("yoji", &fields, Some("가"))
        .unwrap()
        .chars()
        .count()
        - 1;
    let mut store = PreviewStore::default();
    let p = store
        .preview("yoji", &fields, Some(&"가".repeat(6000 - n)))
        .unwrap();
    assert_eq!(p.chars, 6000);
    assert!(p.includes_selection);
    assert_eq!(store.take(&p.preview_id, true).unwrap().1, p.message);
    assert_eq!(
        store.take(&p.preview_id, true),
        Err(DocError::PreviewExpired)
    );
    assert!(store
        .preview("yoji", &fields, Some(&"가".repeat(6001 - n)))
        .is_err());
    let p = store.preview("yoji", &fields, None).unwrap();
    assert_eq!(store.take(&p.preview_id, false), Err(DocError::Cancelled));
    assert_eq!(
        store.take(&p.preview_id, true),
        Err(DocError::PreviewExpired)
    );
    assert_eq!(
        template::clean_response("```markdown\n# 제목\n```"),
        "# 제목"
    );
    assert_eq!(
        template::candidates("제목1: 하나\n제목2: 둘\n제목3: 셋\n부제: 부제")
            .unwrap()
            .len(),
        3
    );
}
#[test]
fn geometry() {
    let work = Rect {
        left: -1600,
        top: 0,
        right: 0,
        bottom: 900,
    };
    for scale in [1., 1.25, 1.5, 2.] {
        let panel = |left, right| {
            place(
                Rect {
                    left,
                    right,
                    ..work
                },
                work,
                scale,
                120.,
                500.,
                160.,
            )
        };
        assert_eq!(panel(-1500, -400).side, "right");
        assert_eq!(panel(-1100, 0).side, "left");
        let p = panel(-1600, 0);
        assert_eq!(p.side, "inside");
        assert_eq!(p.width, (120. * scale) as i32);
        assert!(p.y >= 0 && p.y + p.height <= 900);
        assert_eq!(p.x + p.width, -24);
    }
}
proptest! {
 #![proptest_config(ProptestConfig::with_cases(1000))]
 #[test]
 fn round_trip(items in prop::collection::vec((0usize..10,0u32..100000),1..16)){
 let r=rules();let mut d=MockHwp::new("");let mut h=History::default();
 let source=items.into_iter().map(|(kind,n)|if kind==9{format!("| 구분 | 값 |\n| --- | --- |\n| 항목 | {n} |\n")}else{format!("{}문서{n}",["","## ","### ","- ","  - ","    - ","      - ","* ","※ "][kind])}).collect::<Vec<_>>().join("\n");
 prop_assume!(parse(&source,&r).ok());
 exec::apply(&mut d,&r,&mut h,&source,"cursor").unwrap();
 d.select_all();h.clear();
 let canonical=exec::revert(&mut d,&r,&mut h,false).unwrap().markdown;
 prop_assert_eq!(ops(&source),ops(&canonical));
 }
}
#[test]
fn org_table_fallback_and_exact_write() {
    let mut d = MockHwp::default();
    let mut h = History::default();
    let r = rules();
    let md = "\x60\x60\x60조직도\n- 대표\n  - 인사\n  - 기획 | 부장\n\x60\x60\x60";
    let applied = exec::apply(&mut d, &r, &mut h, md, "cursor").unwrap();
    assert_eq!(applied.warnings, ["orgchart_fallback"]);
    assert_eq!(d.tables[&0][3], ["2", "기획 (부장)"]);
    assert!(exec::revert(&mut d, &r, &mut h, true).unwrap().exact);
    assert_eq!(d.lines.join("\n"), md);
    assert!(d.tables.is_empty());
}
#[test]
fn invalid_input_never_deletes() {
    let r = rules();
    let mut d = MockHwp::new("유지");
    let mut h = History::default();
    d.select_all();
    for md in ["", "가\r나", "가\n# 제목", "가\u{0}"] {
        assert!(exec::apply(&mut d, &r, &mut h, md, "selection").is_err());
    }
    assert_eq!(d.lines, ["유지"]);
    assert!(d.actions.is_empty());
    assert!(!driver::allowed_run("FileSave"));
    assert!(!driver::allowed_execute(
        "InsertText",
        &[("Path", Value::Text("".into()))]
    ));
}
