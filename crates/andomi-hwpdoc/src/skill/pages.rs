use super::{table::Layout, *};

fn photo(proto: &str, v: &V) -> Result<String> {
    let captions = if v.is_string() {
        std::slice::from_ref(v)
    } else {
        list(v)?
    };
    if captions.len() > 2 {
        return Err(BAD);
    }
    let captions = captions.iter().map(string).collect::<Result<Vec<_>>>()?;
    let p = map_cells(&strip(proto), |i, tc| {
        if i < 2 {
            rx!(r#"(<hp:cellSz width="\d+" height=")\d+"#)
                .replace_all(&fill(tc, ""), "${1}17673")
                .into_owned()
        } else {
            fill(tc, &run("36", captions.get(i - 2).unwrap_or(&"")))
        }
    });
    Ok(
        rx!(r#"(<hp:sz width="\d+" widthRelTo="ABSOLUTE" height=")\d+"#)
            .replace(&p, "${1}19521")
            .into_owned(),
    )
}
pub(super) fn yoji(s: &V, p: &[&str], out: &mut String, partial: bool) -> Result<()> {
    if s.get("pages").is_some() {
        return Err(BAD);
    }
    if !partial {
        required(s, &["title", "blocks"])?;
    }
    let blocks = list(&s["blocks"])?;
    let (circle, dash) = if blocks.iter().any(|b| b.get("table").is_some()) {
        (20, 24)
    } else {
        (6, 10)
    };
    let date = field(s, "date", "")?;
    let dept = field(s, "dept", "")?;
    out.push_str(&map_cells(&strip(p[0]), |i, tc| match i {
        1 | 2 => fill(tc, &run(char_id(tc), if i == 1 { date } else { dept })),
        _ => tc.into(),
    }));
    out.push_str(&strip(p[1]));
    out.push_str(p[2]);
    out.push_str(&para(p[3], &run("30", string(&s["title"])?)));
    out.push_str(p[4]);
    let label = field(s, "label", "")?;
    out.push_str(&strip(p[5]).replace(
        "<hp:t>개  요</hp:t>",
        &format!(
            "<hp:t>{}</hp:t>",
            if label.is_empty() {
                "개  요".into()
            } else {
                escape(label)
            }
        ),
    ));
    for b in blocks {
        let line = |i: usize, prefix: &str, key: &str| -> Result<String> {
            Ok(para(
                p[i],
                &(run("33", prefix) + &runs(&b[key], "33", "34")?),
            ))
        };
        let xml = if b.get("circle").is_some() {
            line(circle, " ❍ ", "circle")?
        } else if b.get("dash").is_some() {
            line(dash, "  - ", "dash")?
        } else if b.get("note").is_some() {
            line(circle, " ※ ", "note")?
        } else if let Some(t) = b.get("table") {
            table::build(p[27], t, Layout::Yoji)?
        } else if let Some(v) = b.get("photo") {
            photo(p[13], v)?
        } else {
            return Err(BAD);
        };
        push(out, &xml)?
    }
    Ok(())
}
fn heading(proto: &str, roman: char, title: &str, b: bool) -> String {
    let len = title.chars().count();
    let width = if b {
        (len * 2050 + 600).clamp(14461, 41000)
    } else {
        (len * 1750 + 600).clamp(11827, 43000)
    };
    let mut total = 0usize;
    let p = map_cells(&strip(proto), |i, tc| {
        let mut tc = if i == 0 {
            fill(tc, &run(if b { "32" } else { "10" }, &roman.to_string()))
        } else if i == if b { 2 } else { 1 } {
            fill(tc, &run(if b { "34" } else { "11" }, title))
        } else {
            tc.into()
        };
        if i == 2 || (!b && i == 1) {
            tc = rx!(r#"<hp:cellSz width="\d+"#)
                .replace(&tc, format!(r#"<hp:cellSz width="{width}"#))
                .into_owned()
        }
        if tc.contains("rowAddr=\"0\"") {
            total += rx!(r#"<hp:cellSz width="(\d+)"#).captures(&tc).unwrap()[1]
                .parse::<usize>()
                .unwrap()
        }
        tc
    });
    rx!(r#"<hp:sz width="\d+"#)
        .replace(&p, format!(r#"<hp:sz width="{total}"#))
        .into_owned()
}
fn intro(s: &V, p: &[&str], b: bool, cover: &mut String, out: &mut String) -> Result<V> {
    if !b {
        *cover = p[0].into()
    }
    approvals(cover, s, false)?;
    set(cover, "기안부서", string(&s["dept"])?);
    if b {
        let title = runs(&s["title"], "29", "38")?;
        let subtitle = field(s, "subtitle", "")?;
        let sub = if subtitle.is_empty() {
            String::new()
        } else {
            run("46", subtitle)
        };
        named(cover, "결재제목", |tc| {
            let (a, body, z) = sublist(tc);
            let ps = paras(body);
            format!(
                "{a}{}{}{z}",
                replace_text(ps[0], &sub),
                replace_text(ps[1], &title)
            )
        });
        out.push_str(p[0]);
        if !sub.is_empty() {
            out.push_str(&para(p[1], &sub))
        }
        let x = strip(p[2]);
        let start = x[..x.find("<hp:tbl").unwrap()].rfind("<hp:run").unwrap();
        let summary = run("41", " ") + &runs(&s["summary"], "41", "44")?;
        let x = opening(&x).to_owned() + &title + &run("43", " ") + &x[start..];
        out.push_str(&map_cells(&x, |i, tc| {
            if i == 0 {
                fill(tc, &summary)
            } else {
                tc.into()
            }
        }));
        out.push_str(p[3]);
        Ok(serde_json::json!({"section":1,"paragraph":0}))
    } else {
        let title = string(&s["title"])?;
        set(cover, "결재제목", title);
        out.push_str(cover);
        let purpose = run("7", " ") + &runs(&s["purpose"], "7", "37")?;
        let title = run("1", title);
        out.push_str(&map_cells(&strip(p[1]), |i, tc| {
            if !matches!(i, 3 | 4) {
                return tc.into();
            }
            let first = paras(sublist(tc).1)[0];
            tc.replacen(
                first,
                &replace_text(first, if i == 3 { &title } else { &purpose }),
                1,
            )
        }));
        out.push_str(p[2]);
        Ok(serde_json::json!({"section":0,"paragraph":1}))
    }
}
fn block_a(p: &[&str], v: &V, num: &mut usize) -> Result<String> {
    let line = |i: usize, prefix: &str, key: &str, id: &str, bold: &str| -> Result<String> {
        Ok(para(p[i], &(run(id, prefix) + &runs(&v[key], id, bold)?)))
    };
    if v.get("num").is_some() {
        *num += 1;
        return Ok(if *num > 1 { p[21] } else { "" }.to_owned()
            + &line(16, &format!(" {num}. "), "num", "19", "19")?);
    }
    if v.get("circle").is_some() {
        let when = field(v, "when", "")?;
        let mut x = line(
            if when.is_empty() { 4 } else { 63 },
            "  ",
            "circle",
            "12",
            "16",
        )?;
        if !when.is_empty() {
            let tab = rx!(r"<hp:tab [^>]*/>").find(p[63]).unwrap().as_str();
            append(
                &mut x,
                &format!(
                    r#"<hp:run charPrIDRef="12"><hp:t> {tab} {}</hp:t></hp:run>"#,
                    escape(when)
                ),
            )
        }
        return Ok(x);
    }
    if v.get("dash").is_some() {
        return line(48, "  - ", "dash", "20", "16");
    }
    if v.get("note").is_some() {
        return line(43, "※ ", "note", "31", "31");
    }
    if let Some(t) = v.get("table") {
        return table::build(p[7], t, Layout::Report);
    }
    let caption = string(&v["photo"])?;
    let last = cells(p[61]).count() - 1;
    Ok(map_cells(&strip(p[61]), |i, tc| {
        if i == last {
            fill(tc, &run("33", caption))
        } else {
            tc.into()
        }
    }))
}
fn block_b(p: &[&str], v: &V, num: &mut usize, n: usize, photo: &str) -> Result<String> {
    let line = |i: usize, prefix: &str, key: &str, id: &str, bold: &str| -> Result<String> {
        Ok(para(
            p[i],
            &(run(if id == "64" { "64" } else { "2" }, prefix) + &runs(&v[key], id, bold)?),
        ))
    };
    if v.get("square").is_some() {
        *num = 0;
        return line(8, "  □ ", "square", "2", "28");
    }
    if v.get("agenda").is_some() {
        *num = 0;
        return line(21, "    ", "agenda", "55", "55");
    }
    if v.get("dash").is_some() {
        return line(
            15,
            if n < 2 { "     - " } else { "    - " },
            "dash",
            "2",
            "28",
        );
    }
    if v.get("bullet").is_some() {
        return line(16, "      • ", "bullet", "2", "28");
    }
    if v.get("num").is_some() {
        *num += 1;
        return line(23, &format!("     {num}. "), "num", "2", "28");
    }
    if v.get("note").is_some() {
        return line(33, "     ※ ", "note", "64", "28");
    }
    if let Some(t) = v.get("table") {
        return table::build(p[11], t, Layout::ReportB);
    }
    if v.get("photo").is_some() {
        return Ok(photo.into());
    }
    Err(BAD)
}
pub(super) fn report(
    s: &V,
    p: &[&str],
    b: bool,
    cover: &mut String,
    out: &mut String,
    partial: bool,
) -> Result<V> {
    if !partial {
        required(
            s,
            &[
                "title",
                "dept",
                if b { "summary" } else { "purpose" },
                "sections",
            ],
        )?;
    }
    let sections = list(&s["sections"])?;
    if sections.len() > 10 {
        return Err(BAD);
    }
    let start = intro(s, p, b, cover, out)?;
    let (end, photo) = if b {
        let ctrl = rx!(r"<hp:ctrl><hp:fieldEnd[^>]*/></hp:ctrl>")
            .find(p[40])
            .unwrap()
            .as_str();
        (
            format!(r#"<hp:run charPrIDRef="2">{ctrl}</hp:run>"#),
            strip(p[40]).replace(ctrl, ""),
        )
    } else {
        let field = rx!(
            r#"<hp:run charPrIDRef="\d+"><hp:ctrl><hp:fieldEnd[^>]*/></hp:ctrl><hp:t/></hp:run>"#
        );
        (field.find(p[66]).unwrap().as_str().into(), String::new())
    };
    for (n, (sec, roman)) in sections.iter().zip("ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩ".chars()).enumerate()
    {
        if n > 0 {
            out.push_str(if b { p[6] } else { p[14] })
        }
        let proto = match (b, n) {
            (false, _) => 3,
            (true, 0) => 4,
            _ => 7,
        };
        out.push_str(&heading(p[proto], roman, string(&sec["title"])?, b));
        let mut num = 0;
        for v in list(&sec["blocks"])? {
            let x = if b {
                block_b(p, v, &mut num, n, &photo)?
            } else {
                block_a(p, v, &mut num)?
            };
            push(out, &x)?
        }
    }
    append(out, &end);
    Ok(start)
}
