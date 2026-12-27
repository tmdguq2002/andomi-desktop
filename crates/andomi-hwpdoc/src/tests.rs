//! docs/design/rhwp-migration.md §9.1. Written bytes are reopened with
//! `DocumentCore::from_bytes` and the IR is checked. Set
//! `ANDOMI_HWPDOC_SAMPLES=<dir>` to keep the sample files (CI artifacts).
use super::*;
use andomi_docfmt::layout::{self, Cover};
use andomi_docfmt::{
    driver::SizeHu, load_rules, parse, Align, CharFmt, ColAlign, Merge, ParaFmt, Role, Run,
};
use rhwp::model::paragraph::{ColumnBreakType, Paragraph};
use rhwp::model::style::{Alignment, BorderLineType};

const EXAMPLE: &str = "# 2027년 시설 안전점검 추진계획

## 추진 배경
- 노후 시설 증가에 따른 사전 점검 필요
  - 준공 20년 이상 시설 12개소
* 2026년 말 기준
※ 세부 일정은 붙임 참조

## 추진 내용
### 점검 대상
| 구분 | 시설 수 | 비고 |
|---|---:|---|
| 체육시설 | 7 | |
| 주차시설 | 5 | 지하 포함 |

```조직도
- 사장
  - 경영본부 | 총괄
  - 시설본부
```
점검 결과는 **12월 말까지** 보고한다.
";

/// 40×20 px red PNG.
const PNG: [u8; 92] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 40, 0, 0, 0, 20, 8, 2,
    0, 0, 0, 112, 36, 232, 236, 0, 0, 0, 35, 73, 68, 65, 84, 120, 156, 99, 96, 112, 235, 25, 24,
    52, 106, 241, 168, 197, 163, 22, 143, 90, 60, 106, 241, 168, 197, 163, 22, 143, 90, 60, 114,
    44, 6, 0, 216, 24, 144, 95, 186, 167, 40, 250, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn rules() -> Rules {
    load_rules(None).rules
}

fn logo() -> Logo {
    Logo {
        png: PNG.to_vec(),
        width_hu: 11339,
        height_hu: 5669,
        px_w: 40,
        px_h: 20,
    }
}

fn ops(md: &str, r: &Rules) -> Vec<DocOp> {
    let parsed = parse(md, r);
    assert!(parsed.ok(), "{:?}", parsed.issues);
    layout::plan(&parsed.blocks, r)
}

fn reopen(bytes: &[u8]) -> DocumentCore {
    DocumentCore::from_bytes(bytes).expect("reopen")
}

pub(crate) fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("ANDOMI_HWPDOC_SAMPLES") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

fn paras(core: &DocumentCore) -> &[Paragraph] {
    &core.document().sections[0].paragraphs
}

fn find<'a>(core: &'a DocumentCore, text: &str) -> &'a Paragraph {
    paras(core)
        .iter()
        .find(|p| p.text == text)
        .unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

fn shape<'a>(core: &'a DocumentCore, p: &Paragraph) -> &'a rhwp::model::style::ParaShape {
    &core.document().doc_info.para_shapes[usize::from(p.para_shape_id)]
}

/// Character shape in effect at the `index`-th character (the first
/// paragraph also holds section controls before its text).
fn char_at<'a>(
    core: &'a DocumentCore,
    p: &Paragraph,
    index: u32,
) -> &'a rhwp::model::style::CharShape {
    let pos = p.char_offsets[index as usize];
    let r = p
        .char_shapes
        .iter()
        .rfind(|r| r.start_pos <= pos)
        .expect("char shape");
    &core.document().doc_info.char_shapes[r.char_shape_id as usize]
}

fn font_name(core: &DocumentCore, c: &rhwp::model::style::CharShape) -> String {
    core.document().doc_info.font_faces[0][usize::from(c.font_ids[0])]
        .name
        .clone()
}

fn text_of(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

fn alignment(a: Align) -> Alignment {
    match a {
        Align::Left => Alignment::Left,
        Align::Center => Alignment::Center,
        Align::Right => Alignment::Right,
        Align::Justify => Alignment::Justify,
    }
}

/// The paragraph has exactly the op's format.
fn assert_format(core: &DocumentCore, p: &Paragraph, para: &ParaFmt, char: &CharFmt) {
    let s = shape(core, p);
    assert_eq!(
        (s.margin_left, s.indent, s.alignment),
        (para.left * 2, para.indent * 2, alignment(para.align)),
        "{:?}",
        p.text
    );
    let c = char_at(core, p, 0);
    assert_eq!(c.base_size, char.height, "{:?}", p.text);
    assert_eq!(c.bold, char.bold, "{:?}", p.text);
    assert_eq!(font_name(core, c), char.font, "{:?}", p.text);
}

fn tables(core: &DocumentCore) -> Vec<&rhwp::model::table::Table> {
    paras(core)
        .iter()
        .flat_map(|p| &p.controls)
        .filter_map(|c| match c {
            Control::Table(t) => Some(&**t),
            _ => None,
        })
        .collect()
}

fn pictures(core: &DocumentCore) -> usize {
    paras(core)
        .iter()
        .flat_map(|p| &p.controls)
        .filter(|c| matches!(c, Control::Picture(_)))
        .count()
}

#[test]
fn markdown_example_round_trips() {
    let r = rules();
    let planned = ops(EXAMPLE, &r);
    let built = create(&planned, &r, None).unwrap();
    keep("example.hwpx", &built.bytes);
    assert!(built.bytes.starts_with(b"PK"));
    assert_eq!(built.tables, 2);
    let core = reopen(&built.bytes);

    // Paragraph text in order.
    let want: Vec<String> = planned
        .iter()
        .filter_map(|op| match op {
            DocOp::Paragraph { runs, .. } => Some(text_of(runs)),
            _ => None,
        })
        .collect();
    let got: Vec<&str> = paras(&core)
        .iter()
        .map(|p| p.text.as_str())
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(got, want);

    // Every paragraph has its own level format, font and size.
    let mut seen = std::collections::HashSet::new();
    for op in &planned {
        if let DocOp::Paragraph {
            runs,
            para,
            char,
            role,
        } = op
        {
            let p = find(&core, &text_of(runs));
            assert_format(&core, p, para, char);
            if let Role::Bullet(id) = role {
                seen.insert(*id);
            }
        }
    }
    assert!(seen.len() >= 4, "bullet levels: {seen:?}");
    let level2 = find(&core, "○ 준공 20년 이상 시설 12개소");
    assert!(shape(&core, level2).margin_left > 0);

    // Bold run in a body paragraph.
    let p = find(&core, "점검 결과는 12월 말까지 보고한다.");
    let start = "점검 결과는 ".chars().count() as u32;
    let end = start + "12월 말까지".chars().count() as u32;
    assert!(!char_at(&core, p, 0).bold);
    assert!(char_at(&core, p, start).bold);
    assert!(!char_at(&core, p, end).bold);
}

#[test]
fn table_header_alignment_merges_and_border() {
    let r = rules();
    let planned = vec![
        DocOp::Table {
            align: vec![ColAlign::Center, ColAlign::Right],
            rows: vec![
                vec!["머리".into(), String::new()],
                vec!["가".into(), "7".into()],
            ],
            header: true,
            role: Role::OrgChart,
            merges: vec![Merge {
                row: 0,
                col: 0,
                span: 2,
            }],
            fallback: vec![],
        },
        DocOp::Paragraph {
            runs: vec![Run {
                text: "표 다음 문단".into(),
                bold: false,
            }],
            para: ParaFmt {
                align: Align::Justify,
                left: 0,
                indent: 0,
                before: 0,
                after: 0,
                spacing: r.body.line_spacing,
            },
            char: CharFmt {
                font: r.body.font.clone(),
                height: andomi_docfmt::units::pt_to_hu(r.body.size),
                bold: false,
            },
            role: Role::Body,
        },
    ];
    let built = create(&planned, &r, None).unwrap();
    keep("table.hwpx", &built.bytes);
    let core = reopen(&built.bytes);
    let t = tables(&core);
    assert_eq!(t.len(), 1);
    let t = t[0];
    assert_eq!((t.row_count, t.col_count), (2, 2));
    assert_eq!(t.cells.len(), 3, "header row merged");
    let head = t.cells.iter().find(|c| c.row == 0).unwrap();
    assert_eq!(head.col_span, 2);
    let info = &core.document().doc_info;
    let cell_char = |c: &rhwp::model::table::Cell| {
        let p = &c.paragraphs[0];
        (
            p.text.clone(),
            info.char_shapes[p.char_shapes[0].char_shape_id as usize].bold,
            info.para_shapes[usize::from(p.para_shape_id)].alignment,
        )
    };
    assert_eq!(cell_char(head), ("머리".into(), true, Alignment::Center));
    let right = t.cells.iter().find(|c| c.row == 1 && c.col == 1).unwrap();
    assert_eq!(cell_char(right), ("7".into(), false, Alignment::Right));
    let bf = usize::from(t.cells[0].border_fill_id.max(1)) - 1;
    assert!(info.border_fills[bf]
        .borders
        .iter()
        .all(|b| b.line_type == BorderLineType::Solid));

    // No format carried over from the table.
    if let DocOp::Paragraph { para, char, .. } = &planned[1] {
        assert_format(&core, find(&core, "표 다음 문단"), para, char);
    }
}

#[test]
fn page_break_and_no_inheritance() {
    let r = rules();
    let mut planned = ops("# 제목\n\n## 항목\n", &r);
    planned.push(DocOp::PageBreak);
    planned.extend(ops("본문 문단\n- 기호 문단\n", &r));
    let core = reopen(&create(&planned, &r, None).unwrap().bytes);
    let body = find(&core, "본문 문단");
    assert_eq!(body.column_type, ColumnBreakType::Page);
    for op in &planned {
        if let DocOp::Paragraph {
            runs, para, char, ..
        } = op
        {
            assert_format(&core, find(&core, &text_of(runs)), para, char);
        }
    }
}

fn cover_ops(r: &Rules, with_logo: bool) -> Vec<DocOp> {
    layout::cover(
        &Cover {
            title: "표지 제목".into(),
            subtitle: None,
            date: "2027-01-05".into(),
            org: None,
            logo: with_logo.then_some(SizeHu {
                width: 11339,
                height: 5669,
            }),
        },
        r,
    )
    .unwrap()
}

#[test]
fn cover_with_and_without_logo() {
    let r = rules();
    let mut planned = cover_ops(&r, true);
    planned.extend(ops("## 본문 시작\n", &r));
    let built = create(&planned, &r, Some(&logo())).unwrap();
    keep("cover.hwpx", &built.bytes);
    assert_eq!(built.logo, "inserted");
    let core = reopen(&built.bytes);
    assert_eq!(pictures(&core), 1);
    assert_eq!(paras(&core)[0].text, "표지 제목");
    assert_eq!(
        find(&core, "1. 본문 시작").column_type,
        ColumnBreakType::Page
    );

    let mut planned = cover_ops(&r, false);
    planned.extend(ops("## 본문 시작\n", &r));
    let built = create(&planned, &r, None).unwrap();
    assert_eq!(built.logo, "skipped");
    assert_eq!(pictures(&reopen(&built.bytes)), 0);
}

/// An unformatted document: two bullet lines, a plain line, a table cell
/// starting with a bullet symbol.
fn plain_doc(r: &Rules) -> Vec<u8> {
    let mut planned = layout::plain("□ 가\n○ 나\n일반 문단", r);
    planned.push(DocOp::Table {
        align: vec![ColAlign::Default],
        rows: vec![vec!["□ 셀".into()]],
        header: false,
        role: Role::Table,
        merges: vec![],
        fallback: vec![],
    });
    create(&planned, r, None).unwrap().bytes
}

#[test]
fn restyle_changes_bullet_paragraphs_only() {
    let r = rules();
    let input = plain_doc(&r);
    let summary = inspect(&input, &r).unwrap();
    assert_eq!(summary.format, Format::Hwpx);
    assert_eq!((summary.targets, summary.tables), (2, 1));

    let built = restyle(&input, &r, None, None, Format::Hwpx).unwrap();
    keep("restyle.hwpx", &built.bytes);
    assert_eq!(built.formatted, 2);
    let core = reopen(&built.bytes);
    for text in ["□ 가", "○ 나"] {
        let (para, _) = classify(text, &r).unwrap();
        let s = shape(&core, find(&core, text));
        assert_eq!((s.margin_left, s.indent), (para.left * 2, para.indent * 2));
        assert_ne!(s.margin_left, 0);
    }
    assert_eq!(shape(&core, find(&core, "일반 문단")).margin_left, 0);
    let cell = &tables(&core)[0].cells[0].paragraphs[0];
    assert_eq!(cell.text, "□ 셀");
    assert_eq!(
        core.document().doc_info.para_shapes[usize::from(cell.para_shape_id)].margin_left,
        0
    );
}

#[test]
fn restyle_with_cover_as_hwp() {
    let r = rules();
    let input = plain_doc(&r);
    let cover = cover_ops(&r, true);
    let built = restyle(&input, &r, Some(&cover), Some(&logo()), Format::Hwp).unwrap();
    keep("restyle-cover.hwp", &built.bytes);
    assert!(!built.bytes.starts_with(b"PK"));
    assert_eq!((built.formatted, built.logo), (2, "inserted"));
    let core = reopen(&built.bytes);
    assert_eq!(paras(&core)[0].text, "표지 제목");
    assert_eq!(pictures(&core), 1);
    let page2 = paras(&core)
        .iter()
        .position(|p| p.column_type == ColumnBreakType::Page)
        .expect("page break");
    let first = paras(&core).iter().position(|p| p.text == "□ 가").unwrap();
    assert!(page2 <= first);
    let summary = inspect(&built.bytes, &r).unwrap();
    assert_eq!((summary.format, summary.targets), (Format::Hwp, 2));
}

#[test]
fn example_saves_as_hwp_too() {
    let r = rules();
    let hwpx = create(&ops(EXAMPLE, &r), &r, None).unwrap().bytes;
    let hwp = restyle(&hwpx, &r, None, None, Format::Hwp).unwrap();
    keep("example.hwp", &hwp.bytes);
    let core = reopen(&hwp.bytes);
    find(&core, "2027년 시설 안전점검 추진계획");
    assert_eq!(tables(&core).len(), 2);
}

#[test]
fn inspect_rejects_bad_input() {
    let r = rules();
    assert_eq!(
        inspect(b"not a document", &r).unwrap_err().code(),
        "invalid_file"
    );
    assert_eq!(
        inspect(&vec![0; MAX_BYTES + 1], &r).unwrap_err(),
        Error::TooLarge
    );
}

#[test]
fn four_hundred_blocks() {
    let r = rules();
    let md: String = (0..400).map(|i| format!("- 항목 {i}\n")).collect();
    let built = create(&ops(&md, &r), &r, None).unwrap();
    assert!(built.paragraphs >= 400);
}

#[test]
fn paragraph_evidence_for_plain_and_table_paragraphs() {
    let r = rules();
    let built = create(&ops(EXAMPLE, &r), &r, None).unwrap();
    let core = reopen(&built.bytes);
    let (s, p) = core.document().sections[0]
        .paragraphs
        .iter()
        .position(|p| p.text.contains("점검 결과는"))
        .map(|p| (0, p))
        .unwrap();
    let mixed = paragraph(&built.bytes, s, p);
    // "**12월 말까지**" is bold: mixed character shapes are not a target.
    assert_eq!(mixed, Err(Error::Unsupported));
    let plain = (0..paras(&core).len())
        .find(|&i| paras(&core)[i].text.contains("노후 시설"))
        .unwrap();
    let e = paragraph(&built.bytes, 0, plain).unwrap();
    assert!(e.text.contains("노후 시설 증가"));
    assert_eq!(e.length, e.text.chars().count());
    assert_eq!(e.before_sha256, digest(e.text.as_bytes()));
    assert_eq!(e.format_sha256.len(), 64);
    let table = (0..paras(&core).len())
        .find(|&i| !paras(&core)[i].controls.is_empty())
        .unwrap();
    assert_eq!(paragraph(&built.bytes, 0, table), Err(Error::Unsupported));
    let targets = polish_targets(&built.bytes).unwrap();
    assert!(targets.contains(&(0, plain, e.text)));
    assert!(!targets.iter().any(|&(_, i, _)| i == table || i == p));
    assert_eq!(paragraph(&built.bytes, 9, 0), Err(Error::InvalidFile));
}

#[test]
fn studio_round_trip_fixtures() {
    let r = rules();
    let blank = create(&[], &r, None).unwrap();
    assert_eq!(inspect(&blank.bytes, &r).unwrap().format, Format::Hwpx);
    keep("blank.hwpx", &blank.bytes);
    let budget = "소요예산 : 500,000원";
    let mixed = create(
        &ops(
            &format!("# 예산\n- {budget} (일반)\n- **{budget}** (강조)"),
            &r,
        ),
        &r,
        None,
    )
    .unwrap();
    let core = reopen(&mixed.bytes);
    let line = paras(&core)
        .iter()
        .find(|p| p.text.ends_with("(강조)"))
        .unwrap();
    let start = line.text.split_once(budget).unwrap().0.chars().count();
    assert!(char_at(&core, line, start as u32).bold);
    assert!(!char_at(&core, line, (start + budget.chars().count()) as u32).bold);
    keep("bold.hwpx", &mixed.bytes);
    let sample = create(
        &layout::plain("보고서\n시설 점검을 실시합니다.", &r),
        &r,
        None,
    )
    .unwrap();
    let batch = create(
        &layout::plain("보고서\n첫 문장입니다.\n둘째 문장입니다.\n○○입니다.", &r),
        &r,
        None,
    )
    .unwrap();
    let targets = polish_targets(&batch.bytes).unwrap();
    assert_eq!(
        targets,
        [
            (0, 1, "첫 문장입니다.".into()),
            (0, 2, "둘째 문장입니다.".into())
        ]
    );
    keep("editor.hwpx", &sample.bytes);
    let facts = paragraph(&sample.bytes, 0, 1).unwrap();
    assert_eq!(facts.text, "시설 점검을 실시합니다.");
    let evidence = |facts: crate::Paragraph| {
        serde_json::json!({"text":facts.text,"length":facts.length,"expectedBeforeSha256":facts.before_sha256,
    "expectedFormatSha256":facts.format_sha256,"expectedAdjacentContextSha256":facts.adjacent_sha256})
    };
    keep("editor.json", evidence(facts).to_string().as_bytes());
    keep("batch.hwpx", &batch.bytes);
    let updated = create(
        &layout::plain(
            "보고서\n시설을 점검합니다.\n둘째 문장입니다.\n○○입니다.",
            &r,
        ),
        &r,
        None,
    )
    .unwrap();
    let batch_info = serde_json::json!({
        "targets": targets,
        "facts": [evidence(paragraph(&batch.bytes,0,1).unwrap()), evidence(paragraph(&updated.bytes,0,2).unwrap())]
    });
    keep("batch.json", batch_info.to_string().as_bytes());
    let covered = insert_cover(&plain_doc(&r), &r, &cover_ops(&r, false), None).unwrap();
    assert_eq!(covered.formatted, 0);
    assert_eq!(inspect(&covered.bytes, &r).unwrap().targets, 2);
}

#[test]
fn auc_original_layouts_reopen_and_export() {
    let fields = std::collections::HashMap::from([
        ("dept".into(), "운영부".into()),
        ("approval".into(), "담당자/부장".into()),
        ("intro".into(), "결과 요약".into()),
        ("to".into(), "총무팀, 시설팀".into()),
        ("attachments".into(), "점검표 2부".into()),
        ("sender".into(), "운영부장".into()),
    ]);
    for kind in ["yoji", "report", "report_b", "gongmun"] {
        let md = if kind == "gongmun" {
            "# 점검 요청\n- 점검을 **요청**합니다.\n- 회신 바랍니다."
        } else {
            "# 시설 & 안전 <점검> {{title}}\n## 점검 개요\n- **점검** 결과\n\n| 구분 | 결과 |\n|---|---|\n| 시설 | 정상 |\n| 차량 | 정상 |\n\n## 후속 조치\n- 확인 예정"
        };
        let parsed = parse(md, &rules());
        assert!(parsed.ok());
        let bytes = auc::create(kind, &fields, &parsed.blocks).unwrap();
        keep(&format!("auc-{kind}.hwpx"), &bytes);
        let core = reopen(&bytes);
        assert_eq!(
            core.page_count(),
            if kind.starts_with("report") { 2 } else { 1 }
        );
        assert_eq!(
            core.document().sections.len(),
            if kind == "report_b" { 2 } else { 1 }
        );
        assert_eq!(
            counts(&core).1,
            match kind {
                "yoji" => 3,
                "gongmun" => 2,
                _ => 6,
            }
        );
        let saved = core.export_hwpx_native_with_report().unwrap();
        assert!(
            saved.content_loss().is_empty(),
            "{kind}: {:?}",
            saved.content_loss()
        );
        let exported = saved.into_bytes();
        keep(&format!("saved-{kind}.hwpx"), &exported);
        let reloaded = reopen(&exported);
        assert_eq!(counts(&core).1, counts(&reloaded).1);
        assert_eq!(core.page_count(), reloaded.page_count());
        let xml = section_xml(&exported, 0);
        assert!(xml.contains("운영부"));
        if kind == "gongmun" {
            assert!(xml.contains("총무팀, 시설팀") && xml.contains("운영부장"));
            assert!(xml.contains("붙임  점검표 2부.") && xml.contains("  끝."));
        } else {
            assert!(xml.contains("시설 &amp; 안전 &lt;점검&gt; {{title}}"));
            let body = section_xml(&exported, usize::from(kind == "report_b"));
            assert!(body.contains("차량") && body.contains("확인 예정"));
            if kind.starts_with("report") {
                assert!(body.contains("결과 요약") && body.contains("Ⅱ"));
                assert!(xml.contains("담당자"));
            }
        }
    }
}

fn section_xml(bytes: &[u8], section: usize) -> String {
    use std::io::{Cursor, Read};
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name(&format!("Contents/section{section}.xml"))
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

#[test]
fn auc_options_and_limits() {
    let mut fields = std::collections::HashMap::from([("photo".into(), "현장 / 회의".into())]);
    let parsed = parse("# 제목\n- 회의 개최", &rules());
    for kind in ["yoji", "report", "report_b"] {
        let data = auc::create(kind, &fields, &parsed.blocks).unwrap();
        let core = reopen(&data);
        let xml = section_xml(&data, usize::from(kind == "report_b"));
        assert!(!xml.contains("{{"));
        if kind == "yoji" {
            assert!(xml.contains("현장") && xml.contains("회의"));
        }
        assert!(core
            .export_hwpx_native_with_report()
            .unwrap()
            .content_loss()
            .is_empty());
    }
    fields.clear();
    let parsed=parse("# 협조\n- 회신 바랍니다.\n\n| 대상 | 기한 |\n|---|---|\n| 각 부서 | 내일 |\n| 본부 | 오늘 |",&rules());
    let bytes = auc::create("gongmun", &fields, &parsed.blocks).unwrap();
    let xml = section_xml(&bytes, 0);
    assert!(!xml.contains("붙임") && !xml.contains("{{") && !xml.contains(">1. <"));
    assert!(xml.contains("본부") && xml.contains("각 부서") && xml.contains("끝."));
    assert_eq!(counts(&reopen(&bytes)).1, 3);
    let long = parse(&format!("# 긴 요지\n{}", "- 내용\n".repeat(60)), &rules());
    assert_eq!(
        auc::create("yoji", &fields, &long.blocks),
        Err(Error::YojiOverflow)
    );
}

#[test]
fn check_sample() {
    let r = rules();
    let md = "# 제출 전 점검

<b> 신청인 900101-1234567 확인

참석 ○○명 [확인] ○○ 기대된다 🎉

| 구분 | 인원 |
|---|---:|
| 010-1234-5678 | 51명 |
| a+b@auc.or.kr | 67명 |
| 합계 | 120명 |
";
    let bytes = create(&ops(md, &r), &r, None).unwrap().bytes;
    let report = check::check(&bytes).unwrap();
    let json = report.to_json();
    for k in [
        "rrn", "mobile", "email", "ending", "emoji", "sum", "unfilled",
    ] {
        assert!(
            json["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| i["kind"] == k),
            "{json}"
        );
    }
    assert!(!json.to_string().contains("234567"));
    keep("check.json", &serde_json::to_vec_pretty(&json).unwrap());
    keep("check.hwpx", &bytes);
    let hwp = restyle(&bytes, &r, None, None, Format::Hwp).unwrap();
    assert_eq!(check::check(&hwp.bytes).unwrap().unfilled, 3);
}
