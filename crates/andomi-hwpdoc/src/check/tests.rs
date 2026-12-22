use super::*;
use rhwp::model::{
    footnote::Footnote,
    header_footer::Header,
    shape::{RectangleShape, TextBox},
    table::{Cell, Table},
};

const BODY: At = At {
    section: 1,
    paragraph: 2,
    length: 0,
    part: Part::Body,
    cell: None,
    movable: true,
};
fn inspect(s: &str) -> Report {
    let mut r = Report::default();
    text::inspect(s, BODY, false, &mut r);
    r
}
#[test]
fn private() {
    let overlap = inspect("900101-8001011234567 ○○");
    assert_eq!(overlap.review, 2);
    assert!(!overlap.to_json().to_string().contains("234567"));
    let r = inspect("900101-1234567 001231 – 8765432 ○○ 9001011234567");
    assert_eq!((r.fix, r.review), (2, 2));
    assert_eq!(r.items[0].text, "900101-1******");
    for tail in ["234567", "765432"] {
        assert!(!r.to_json().to_string().contains(tail))
    }
    assert!(inspect(
        "901301-1234567 900132-1234567 1900101-1234567 900101-12345678 900101-9234567"
    )
    .items
    .is_empty());
    let r=inspect("010-1234-5678 01012345678 +82-10-1234-5678 011.123.4567 031-389-5354 ○○○@auc.or.kr a+b@auc.or.kr");
    assert_eq!(r.items.iter().filter(|i| i.kind == Kind::Mobile).count(), 4);
    assert_eq!(r.items.iter().filter(|i| i.kind == Kind::Email).count(), 1);
}
fn para(text: &str) -> Paragraph {
    Paragraph {
        text: text.into(),
        ..Default::default()
    }
}
#[test]
fn style() {
    let s="기대된다 기대됩니다 기대됨 전망된다 전망됩니다 시사하는 바가 크 주목할 만하 라고 할 수 있다 라고 볼 수 있음 라고 볼 수 있습니다";
    let r = inspect(s);
    assert_eq!(r.fix, 10);
    assert!(r.items.iter().all(|i| i.suggestion.is_some()));
    let p = [para(s), para("수 신  처"), para("끝 .")];
    let mut scan = Scan::default();
    scan.visit(&p, BODY, 0);
    scan.report = Some(Report::default());
    scan.visit(&p, BODY, 0);
    assert_eq!(scan.report.unwrap().fix, 0);
    let r = inspect("🎉 ✅ ☎️ ★ ☆ ❍ ※ □ ○ ☎ ☞ ✓ ✔");
    assert_eq!((r.fix, r.items[0].count), (1, 3));
}
#[test]
fn blanks_and_cap() {
    for (s, count) in [
        ("2026. ○○. ○○.", 2),
        ("○ 추진 배경", 0),
        ("  ○월 ○일", 1),
        ("예정 ○월 ○일", 2),
        ("[담당자 확인]", 1),
        ("031-389-○○○○ ○○부-○○", 3),
    ] {
        assert_eq!(inspect(s).unfilled, count)
    }
    let mut r = Report::default();
    for _ in 0..200 {
        text::inspect("○○ ○○", BODY, false, &mut r)
    }
    text::inspect("기대됨", BODY, false, &mut r);
    assert_eq!(
        (r.fix, r.review, r.unfilled, r.items.len()),
        (1, 200, 400, 200)
    );
    assert!(r.truncated);
    assert_eq!(r.items[0].kind, Kind::Ending);
    assert_eq!(check(b"broken").unwrap_err().code(), "invalid_file")
}
fn table(rows: &str) -> Table {
    let mut t = Table::default();
    for (row, line) in rows.split(';').enumerate() {
        for (col, s) in line.split('|').enumerate() {
            t.cells.push(Cell {
                row: row as u16,
                col: col as u16,
                row_span: 1,
                col_span: 1,
                paragraphs: vec![para(s)],
                ..Default::default()
            })
        }
    }
    t
}
fn sums(s: &str) -> sums::Issues {
    sums::inspect(&table(s), BODY.nested(Part::Table))
}
#[test]
fn totals() {
    let r = sums("구분|2026;가|2,000명;나|△100명;다|;라|-;합 계(명)|1800명");
    let i = &r[&(5, 1)][0];
    assert_eq!(i.sum.as_ref().unwrap().added, "1,900");
    assert_eq!(i.at.cell, Some((5, 1)));
    for s in [
        "구분|2025;가|2;나|3;계|5",
        "구분|값;가|2;나|3;소계|5;다|4;라|6;소계|10;총계|15",
        "구분|값;가|2.1;나|3.2;계|5.4",
        "구분|값;가|2;나|3;다|미정;계|9",
        "구분|값;가|2명;나|3건;계|9명",
        "구분|비율;가|2%;나|3%;계|9%",
        "구분|값;가|2;나|-;계|9",
        "구분|수량|단가|합계;가|2|2|4;나|3|3|9",
        "구분|A|B|C|계;가|1|2|3|6;나|미정|3|4|8",
        "구분|A|B|계;가|1|2|4;나|3|4|8",
    ] {
        assert!(sums(s).is_empty(), "{s}")
    }
    for s in [
        "구분|구성비율;가|10%;나|20%;계|100%",
        "구분|A|B|계;가|1|2|3;나|3|4|8",
        "구분|값;가|2.1;나|3.2;계|5.5",
        "구분|값;가|2;나|3;소계|5;다|4;라|6;소계|11;총계|15",
    ] {
        assert_eq!(sums(s).len(), 1, "{s}")
    }
    let mut t = table("구분|값;가|2;나|3;다|4;계|0");
    t.cells[3].col_span = 2;
    assert!(sums::inspect(&t, BODY).is_empty())
}
#[test]
fn nested_locations() {
    let mut shape = RectangleShape::default();
    shape.drawing.text_box = Some(TextBox {
        paragraphs: vec![para("○○")],
        ..Default::default()
    });
    let mut p = para("○○");
    p.controls = vec![
        Control::Shape(Box::new(ShapeObject::Rectangle(shape))),
        Control::Footnote(Box::new(Footnote {
            paragraphs: vec![para("○○")],
            ..Default::default()
        })),
        Control::Header(Box::new(Header {
            paragraphs: vec![para("○○")],
            ..Default::default()
        })),
        Control::Table(Box::new(table("제목|값;가|○○"))),
    ];
    let mut scan = Scan {
        report: Some(Report::default()),
        ..Default::default()
    };
    scan.visit(&[p], BODY, 0);
    let items = scan.report.unwrap().items;
    assert_eq!(
        items.iter().map(|i| i.at.part).collect::<Vec<_>>(),
        [
            Part::Body,
            Part::Textbox,
            Part::Note,
            Part::Header,
            Part::Table
        ]
    );
    assert!(!items[3].at.movable);
    assert_eq!(items[4].at.cell, Some((1, 1)));
    assert!(items
        .iter()
        .all(|i| i.at.section == 1 && i.at.paragraph == 2));
    let r = andomi_docfmt::load_rules(None).rules;
    let ops = andomi_docfmt::layout::plan(
        &andomi_docfmt::parse(&("가".repeat(3999) + "○○"), &r).blocks,
        &r,
    );
    let b = crate::create(&ops, &r, None).unwrap();
    let a = check(&b.bytes).unwrap().items[0].at;
    assert_eq!(a.length, 4001);
    assert!(!a.movable)
}
