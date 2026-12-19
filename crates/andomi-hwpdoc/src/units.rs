//! `DocOp` formats → rhwp JSON. rhwp keeps paragraph margins, indents and
//! spacing in HWPUNIT×2 (even = HWPUNIT), so those values are doubled.
//! Font size stays in HWPUNIT (1/100 pt).
use andomi_docfmt::{Align, CharFmt, ColAlign, ParaFmt};
use serde_json::json;

pub(crate) fn align(a: Align) -> &'static str {
    match a {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
        Align::Justify => "justify",
    }
}

pub(crate) fn col_align(a: ColAlign) -> Align {
    match a {
        ColAlign::Default | ColAlign::Left => Align::Left,
        ColAlign::Center => Align::Center,
        ColAlign::Right => Align::Right,
    }
}

pub(crate) fn para_json(p: &ParaFmt) -> String {
    json!({
        "alignment": align(p.align),
        "marginLeft": p.left * 2,
        "indent": p.indent * 2,
        "spacingBefore": p.before * 2,
        "spacingAfter": p.after * 2,
        "lineSpacing": p.spacing,
        "lineSpacingType": "Percent",
    })
    .to_string()
}

/// Existing documents: margins, indent, space before, alignment and line
/// spacing only. Space after stays as the author set it.
pub(crate) fn restyle_para_json(p: &ParaFmt) -> String {
    json!({
        "alignment": align(p.align),
        "marginLeft": p.left * 2,
        "indent": p.indent * 2,
        "spacingBefore": p.before * 2,
        "lineSpacing": p.spacing,
        "lineSpacingType": "Percent",
    })
    .to_string()
}

pub(crate) fn char_json(c: &CharFmt, bold: bool) -> String {
    json!({"fontName": c.font, "fontSize": c.height, "bold": bold}).to_string()
}

/// Existing documents keep their bold runs.
pub(crate) fn font_json(c: &CharFmt) -> String {
    json!({"fontName": c.font, "fontSize": c.height}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn margins_are_doubled_and_font_size_is_not() {
        // ○ level 2: left 10 pt + hanging 15 pt.
        let p = ParaFmt {
            align: Align::Justify,
            left: 2500,
            indent: -1500,
            before: 300,
            after: 0,
            spacing: 160,
        };
        let v: Value = serde_json::from_str(&para_json(&p)).unwrap();
        assert_eq!(v["marginLeft"], 5000);
        assert_eq!(v["indent"], -3000);
        assert_eq!(v["spacingBefore"], 600);
        assert_eq!(v["lineSpacing"], 160);
        assert_eq!(v["alignment"], "justify");
        let r: Value = serde_json::from_str(&restyle_para_json(&p)).unwrap();
        assert!(r.get("spacingAfter").is_none());
        let c = CharFmt {
            font: "휴먼명조".into(),
            height: 1500,
            bold: true,
        };
        let v: Value = serde_json::from_str(&char_json(&c, false)).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"fontName":"휴먼명조","fontSize":1500,"bold":false})
        );
        let v: Value = serde_json::from_str(&font_json(&c)).unwrap();
        assert!(v.get("bold").is_none());
    }
}
