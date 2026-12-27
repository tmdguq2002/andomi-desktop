use super::V;

fn is_name(s: &str) -> bool {
    !matches!(
        s,
        "미확인"
            | "생략"
            | "개인정보"
            | "표시하지않음"
            | "미정"
            | "없음"
            | "참조"
            | "별도"
            | "추후"
            | "전원"
            | "각자"
            | "해당"
            | "공란"
    ) && !rx!(r"(팀|부|장|과|실|단|처|국|소|센터|본부)$|^[○\s]*$").is_match(s)
}
fn personal(s: &str) -> bool {
    if rx!(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").is_match(s) {
        return true;
    }
    // Check boundaries separately so a failed lookbehind cannot hide a later match.
    let digit = rx!(r"^\d");
    for (i, ch) in s.match_indices(['+', '(', '0']) {
        let before = s[..i].chars().next_back();
        if before.is_some_and(|c| digit.is_match(c.encode_utf8(&mut [0; 4]))) {
            continue;
        }
        let tail = &s[i..];
        let ends = |m: regex::Match| !digit.is_match(&tail[m.end()..]);
        if before != Some('+')
            && rx!(r"^(?:\+82[-. ]?0?\d{1,2}|\(?0\d{1,2}\)?)[-. )]?\d{3,4}[-. ]\d{4}")
                .find(tail)
                .is_some_and(ends)
            || ch == "0" && rx!(r"^01[016789]\d{7,8}").find(tail).is_some_and(ends)
        {
            return true;
        }
    }
    let labels = rx!(r"성\s*명|이\s*름|담당자|작성자|기안자|참석자|연락처");
    let names = rx!(r"^(?:\s*[:：]\s*([가-힣]{2,4})(?:[^가-힣]|$)|\s+([가-힣]{2,4})\s*[(（☎,/])");
    labels.find_iter(s).any(|label| {
        names.captures(&s[label.end()..]).is_some_and(|m| {
            m.get(1).or_else(|| m.get(2)).is_some_and(|name| {
                let value = &s[label.end() + name.start()..];
                !value.starts_with("표시하지 않음") && is_name(name.as_str())
            })
        })
    })
}
fn compact(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}
fn table(mut rows: impl Iterator<Item = Vec<String>>) -> bool {
    let Some(header) = rows.next() else {
        return false;
    };
    let cols: Vec<_> = header
        .iter()
        .enumerate()
        .filter(|(_, s)| rx!("성명|이름|참석자|담당자|작성자").is_match(&compact(s)))
        .map(|(i, _)| i)
        .collect();
    rows.any(|r| {
        cols.iter()
            .any(|&i| r.get(i).is_some_and(|s| is_name(&compact(s))))
    })
}
pub(super) fn json(v: &V) -> bool {
    match v {
        V::String(s) => personal(s),
        V::Array(a) => {
            if let Ok(parts) = super::parts(v) {
                personal(&parts.iter().map(|p| p.0).collect::<String>())
            } else {
                a.iter().any(json)
            }
        }
        V::Object(o) => {
            if let (Some(V::Array(h)), Some(V::Array(r))) = (o.get("header"), o.get("rows")) {
                if table(
                    std::iter::once(h)
                        .chain(r.iter().filter_map(V::as_array))
                        .map(|row| {
                            row.iter()
                                .map(|v| {
                                    v.as_str()
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| v.to_string())
                                })
                                .collect()
                        }),
                ) {
                    return true;
                }
            }
            o.values().any(json)
        }
        _ => false,
    }
}
pub(super) fn decode(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
fn lines(xml: &str) -> Vec<String> {
    let mut lines = vec![];
    let mut line = String::new();
    for m in rx!(r"(?s)<hp:t>(.*?)</hp:t>|<hp:p\b[^>]*>|</hp:p>").captures_iter(xml) {
        if let Some(t) = m.get(1) {
            line.push_str(&decode(&rx!(r"<[^>]+>").replace_all(t.as_str(), " ")))
        } else if !line.is_empty() {
            lines.push(std::mem::take(&mut line))
        }
    }
    if !line.is_empty() {
        lines.push(line)
    }
    lines
}
pub(super) fn xml(xml: &str) -> bool {
    lines(xml).iter().any(|s| personal(s))
        || rx!(r"(?s)<hp:tbl\b.*?</hp:tbl>").find_iter(xml).any(|tbl| {
            table(
                rx!(r"(?s)<hp:tr>.*?</hp:tr>")
                    .find_iter(tbl.as_str())
                    .map(|r| {
                        super::cells(r.as_str())
                            .map(|tc| lines(tc).join(" "))
                            .collect()
                    }),
            )
        })
}
