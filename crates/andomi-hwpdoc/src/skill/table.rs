use super::*;

pub(super) enum Layout {
    Yoji,
    Report,
    ReportB,
}
fn value(v: &V) -> Result<String> {
    Ok(match v {
        V::Null => String::new(),
        V::Bool(true) => "True".into(),
        V::Bool(false) => "False".into(),
        V::Number(n) => n.to_string(),
        V::String(s) => s.clone(),
        _ => return Err(BAD),
    })
}
pub(super) fn build(proto: &str, t: &V, layout: Layout) -> Result<String> {
    let head = list(&t["header"])?;
    let rows = list(&t["rows"])?;
    let n = head.len();
    if n == 0 {
        return Err(BAD);
    }
    let mut weights = vec![3; n];
    for row in std::iter::once(head).chain(
        rows.iter()
            .map(|r| r.as_array().map_or(&[][..], Vec::as_slice)),
    ) {
        if row.len() != n {
            return Err(BAD);
        }
        for (w, v) in weights.iter_mut().zip(row) {
            *w = (*w).max(if v.is_null() {
                4
            } else {
                value(v)?.chars().count()
            })
        }
    }
    let p = strip(proto);
    let tcs: Vec<_> = cells(&p).collect();
    let at = |c, r| {
        tcs.iter()
            .find(|tc| tc.contains(&format!(r#"colAddr="{c}" rowAddr="{r}""#)))
            .unwrap()
            .to_string()
    };
    let centered = |r| at(0, r).replace("paraPrIDRef=\"10\"", "paraPrIDRef=\"9\"");
    let row = |r| {
        tcs.iter()
            .filter(|tc| tc.contains(&format!(r#"rowAddr="{r}""#)))
            .map(|tc| tc.to_string())
            .collect::<Vec<_>>()
    };
    let (total, h, b, templates) = match layout {
        Layout::Yoji => (47612usize, "37", "38", [row(0), row(1), row(1)]),
        Layout::Report => (
            46216,
            "14",
            "15",
            [vec![at(0, 0)], vec![centered(1)], vec![centered(2)]],
        ),
        Layout::ReportB => (
            45982,
            "58",
            "53",
            [
                vec![at(0, 0)],
                vec![at(1, 1), at(2, 1)],
                vec![at(1, 2), at(2, 3)],
            ],
        ),
    };
    let sum: usize = weights.iter().sum();
    for w in &mut weights {
        *w = *w * total / sum
    }
    weights[n - 1] += total - weights.iter().sum::<usize>();
    let height = |r: usize| {
        rx!(r#"<hp:cellSz width="\d+" height="(\d+)""#)
            .captures(&templates[r][0])
            .unwrap()[1]
            .parse::<usize>()
            .unwrap()
    };
    let (hh, bh) = (height(0), height(1));
    let (pre, rest) = p.split_once("<hp:tr>").unwrap();
    let tail = rest.split_once("</hp:tbl>").unwrap().1;
    let pre = rx!(r#"rowCnt="\d+" colCnt="\d+""#)
        .replace(pre, format!(r#"rowCnt="{}" colCnt="{n}""#, rows.len() + 1));
    let mut out = rx!(r#"<hp:sz width="\d+" widthRelTo="ABSOLUTE" height="\d+""#)
        .replace(
            &pre,
            format!(
                r#"<hp:sz width="{total}" widthRelTo="ABSOLUTE" height="{}""#,
                hh + bh * rows.len()
            ),
        )
        .into_owned();
    for (r, row) in std::iter::once(&t["header"]).chain(rows).enumerate() {
        let choices = &templates[r.min(2)];
        let (id, height) = if r == 0 { (h, hh) } else { (b, bh) };
        out.push_str("<hp:tr>");
        for (c, v) in list(row)?.iter().enumerate() {
            let tc = fill(&choices[c.min(choices.len() - 1)], &run(id, &value(v)?));
            let tc = rx!(r"<hp:cellAddr [^>]*/>").replace(
                &tc,
                format!(r#"<hp:cellAddr colAddr="{c}" rowAddr="{r}"/>"#),
            );
            let tc = rx!(r"<hp:cellSpan [^>]*/>")
                .replace(&tc, r#"<hp:cellSpan colSpan="1" rowSpan="1"/>"#);
            let tc = rx!(r"<hp:cellSz [^>]*/>").replace(
                &tc,
                format!(r#"<hp:cellSz width="{}" height="{height}"/>"#, weights[c]),
            );
            push(&mut out, &tc)?
        }
        out.push_str("</hp:tr>")
    }
    Ok(out + "</hp:tbl>" + tail)
}
