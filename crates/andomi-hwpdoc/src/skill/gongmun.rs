use super::*;

enum Line {
    Text(Vec<(bool, String)>),
    Box(String),
}
fn line(prefix: String, v: &V) -> Result<Line> {
    let mut out = Vec::new();
    if !prefix.is_empty() {
        out.push((false, prefix))
    }
    for (text, bold) in parts(v)? {
        if let Some((prev, s)) = out.last_mut() {
            if *prev == bold {
                s.push_str(text);
                continue;
            }
        }
        out.push((bold, text.into()))
    }
    Ok(Line::Text(out))
}
fn subs(items: &[V], level: usize, out: &mut Vec<Line>) -> Result<()> {
    if items.len() > 14 || level >= 5 && !items.is_empty() {
        return Err(BAD);
    }
    for (i, (item, c)) in items
        .iter()
        .zip("가나다라마바사아자차카타파하".chars())
        .enumerate()
    {
        let n = i + 1;
        let label = match level {
            0 => format!("{c}."),
            1 => format!("{n})"),
            2 => format!("{c})"),
            3 => format!("({n})"),
            _ => format!("({c})"),
        };
        out.push(line(
            format!("{}{label} ", "  ".repeat(level + 1)),
            &item["text"],
        )?);
        subs(optional(item, "sub")?, level + 1, out)?
    }
    Ok(())
}
fn boxed(p: &str, v: &V) -> Result<String> {
    let items = list(&v["items"])?;
    if items.is_empty() {
        return Err(BAD);
    }
    let title = escape(&format!("<{}>", string(&v["title"])?));
    let p = p.replace("&lt;주요 점검 사항&gt;", &title);
    let tc = cells(&p).find(|tc| tc.contains("colSpan=\"3\"")).unwrap();
    let (a, body, z) = sublist(tc);
    let first = paras(body)[0];
    let mut content = a.to_owned();
    for item in items {
        content.push_str(&para(first, &runs(item, "7", "22")?))
    }
    let h = items.len() * 2057;
    Ok(strip(&p.replacen(tc, &(content + z), 1))
        .replace(
            r#"<hp:cellSz width="47342" height="6171"/>"#,
            &format!(r#"<hp:cellSz width="47342" height="{h}"/>"#),
        )
        .replace(
            "height=\"9135\" heightRelTo",
            &format!("height=\"{}\" heightRelTo", 2964 + h),
        ))
}
fn flat(header: &mut String) -> String {
    let ids: Vec<usize> = rx!(r#"<hh:paraPr id="(\d+)""#)
        .captures_iter(header)
        .map(|c| c[1].parse().unwrap())
        .collect();
    let id = ids.iter().max().unwrap() + 1;
    let pr = rx!(r#"(?s)<hh:paraPr id="28" .*?</hh:paraPr>"#)
        .find(header)
        .unwrap()
        .as_str()
        .replacen("id=\"28\"", &format!("id=\"{id}\""), 1);
    let pr = rx!(r#"<hc:intent value="-?\d+""#).replace_all(&pr, r#"<hc:intent value="0""#);
    header.insert_str(header.find("</hh:paraProperties>").unwrap(), &pr);
    *header = rx!(r#"<hh:paraProperties itemCnt="\d+""#)
        .replace(
            header,
            format!(r#"<hh:paraProperties itemCnt="{}""#, ids.len() + 1),
        )
        .into_owned();
    format!(r#"paraPrIDRef="{id}""#)
}
pub(super) fn build(
    s: &V,
    p: &[&str],
    header: &mut String,
    out: &mut String,
    mode: Render,
) -> Result<()> {
    let partial = matches!(mode, Render::Preview { .. });
    let pending = mode == Render::Preview { body_closed: false };
    if !partial {
        required(s, &["title", "body"])?;
    }
    let body = list(&s["body"])?;
    if !body.is_empty() && body[0].get("box").is_some() {
        return Err(BAD);
    }
    let numbered = partial
        || body.iter().filter(|v| v.get("box").is_none()).count() != 1
        || !optional(&body[0], "sub")?.is_empty();
    let mut lines = Vec::new();
    let mut n = 0;
    let mut size = 0;
    for block in body {
        if let Some(v) = block.get("box") {
            let x = boxed(p[2], v)?;
            size += x.len();
            if size > crate::MAX_BYTES {
                return Err(LARGE);
            }
            lines.push(Line::Box(x))
        } else {
            n += 1;
            lines.push(line(
                if numbered {
                    format!("{n}. ")
                } else {
                    String::new()
                },
                &block["text"],
            )?);
            subs(optional(block, "sub")?, 0, &mut lines)?
        }
    }
    if lines.is_empty() {
        lines.push(Line::Text(vec![]))
    }
    if !pending {
        let att = optional(s, "attachments")?;
        for (i, v) in att.iter().enumerate() {
            let mut label = if i == 0 { "붙임  " } else { "      " }.to_owned();
            if att.len() > 1 {
                label.push_str(&format!("{}. ", i + 1))
            }
            let name = string(v)?.trim().trim_end_matches('.');
            let count = if rx!(r"\d+\s*부$").is_match(name) {
                ""
            } else {
                " 1부"
            };
            lines.push(Line::Text(vec![(false, format!("{label}{name}{count}."))]))
        }
        if let Some(Line::Text(r)) = lines.last_mut() {
            if let Some((false, last)) = r.last_mut() {
                last.push_str("  끝.")
            } else {
                r.push((false, "  끝.".into()))
            }
        } else {
            lines.push(Line::Text(vec![(false, "끝.".into())]))
        }
    }
    let style = (!numbered).then(|| flat(header));
    for (i, l) in lines.into_iter().enumerate() {
        let mut x = match l {
            Line::Box(x) => x,
            Line::Text(r) => {
                let mut content = String::new();
                let mut iter = r.iter().peekable();
                let proto = if i == 0 {
                    let first = if matches!(iter.peek(), Some((false, _))) {
                        &iter.next().unwrap().1
                    } else {
                        ""
                    };
                    let marker = "</hp:fieldBegin></hp:ctrl>";
                    let end = p[0].find(marker).unwrap() + marker.len();
                    content.push_str(&p[0][opening(p[0]).len()..end]);
                    content.push_str(&format!("<hp:t>{}</hp:t></hp:run>", escape(first)));
                    p[0]
                } else {
                    p[1]
                };
                for (b, t) in iter {
                    content.push_str(&run(if *b { "22" } else { "7" }, t))
                }
                para(proto, &content)
            }
        };
        if let Some(id) = &style {
            if opening(&x).contains("paraPrIDRef=\"28\"") {
                x = x.replacen("paraPrIDRef=\"28\"", id, 1)
            }
        }
        if i == 0 {
            set(&mut x, "수신", field(s, "receiver", "수신자참조")?);
            set(&mut x, "경유", field(s, "via", "")?);
            set(&mut x, "결재제목", string(&s["title"])?)
        }
        push(out, &x)?
    }
    let ctrl = rx!(r"<hp:ctrl><hp:fieldEnd[^>]*/></hp:ctrl>")
        .find(p[3])
        .unwrap()
        .as_str();
    append(out, &format!(r#"<hp:run charPrIDRef="7">{ctrl}</hp:run>"#));
    if pending {
        return Ok(());
    }
    let mut foot = p[4].to_owned();
    approvals(&mut foot, s, true)?;
    let sender = field(s, "sender", "")?;
    set(
        &mut foot,
        "발신명의",
        if !partial && sender.is_empty() {
            "안양도시공사사장"
        } else {
            sender
        },
    );
    set(
        &mut foot,
        "각안수신처",
        &optional(s, "receivers")?
            .iter()
            .map(string)
            .collect::<Result<Vec<_>>>()?
            .join(", "),
    );
    push(out, &foot)
}
