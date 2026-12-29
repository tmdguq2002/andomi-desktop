//! auc-docs JSON import. Markup and prototype indices come exclusively from
//! the four embedded templates. User strings enter XML only as escaped text.
use serde_json::Value as V;
use std::{
    collections::HashSet,
    io::{Cursor, Read, Write},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

macro_rules! rx {
    ($pattern:literal) => {{
        static RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).unwrap());
        &*RE
    }};
}
mod blank;
pub mod chat;
pub mod flow;
mod general;
mod gongmun;
mod pages;
mod privacy;
mod prompts;
pub mod stream;
mod table;
type Result<T> = std::result::Result<T, &'static str>;
pub const MAX_JSON_BYTES: usize = 256 * 1024;
const BAD: &str = "auc_json";
const PRIVATE: &str = "auc_privacy";
const LARGE: &str = "too_large";
const SEC: &str = "Contents/section0.xml";
const BODY: &str = "Contents/section1.xml";
const HEADER: &str = "Contents/header.xml";

fn list(v: &V) -> Result<&[V]> {
    v.as_array().map(Vec::as_slice).ok_or("auc_json_list")
}
fn optional<'a>(v: &'a V, key: &str) -> Result<&'a [V]> {
    v.get(key).map_or(Ok(&[][..]), list)
}
fn string(v: &V) -> Result<&str> {
    v.as_str().ok_or("auc_json_string")
}
fn field<'a>(v: &'a V, key: &str, default: &'a str) -> Result<&'a str> {
    v.get(key).map_or(Ok(default), string)
}
fn required(v: &V, keys: &[&str]) -> Result<()> {
    for k in keys {
        match &v[*k] {
            V::String(s) if !s.is_empty() => (),
            V::Array(a) if !a.is_empty() => (),
            _ => return Err("auc_json_required"),
        }
    }
    Ok(())
}
fn push(out: &mut String, s: &str) -> Result<()> {
    if out.len() + s.len() > crate::MAX_BYTES {
        return Err(LARGE);
    }
    out.push_str(s);
    Ok(())
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn run(id: &str, s: &str) -> String {
    let t = escape(&rx!(r"[\x00-\x08\x0b\x0c\x0e-\x1f]").replace_all(s, ""));
    if t.is_empty() {
        format!(r#"<hp:run charPrIDRef="{id}"/>"#)
    } else {
        format!(r#"<hp:run charPrIDRef="{id}"><hp:t>{t}</hp:t></hp:run>"#)
    }
}
fn parts(v: &V) -> Result<Vec<(&str, bool)>> {
    if let Some(s) = v.as_str() {
        return Ok(vec![(s, false)]);
    }
    list(v)?
        .iter()
        .map(|pair| match list(pair)? {
            [V::String(s), V::Bool(b)] => Ok((s.as_str(), *b)),
            _ => Err("auc_json_parts"),
        })
        .collect()
}
fn runs(v: &V, normal: &str, bold: &str) -> Result<String> {
    Ok(parts(v)?
        .into_iter()
        .map(|(s, b)| run(if b { bold } else { normal }, s))
        .collect())
}
fn strip(p: &str) -> String {
    rx!(r"<hp:linesegarray>.*?</hp:linesegarray>")
        .replace_all(p, "")
        .into_owned()
}
fn opening(p: &str) -> &str {
    &p[..=p.find('>').unwrap()]
}
fn para(p: &str, content: &str) -> String {
    format!("{}{content}</hp:p>", opening(p))
}
fn append(p: &mut String, extra: &str) {
    p.insert_str(p.len() - "</hp:p>".len(), extra)
}
// Keep nested table paragraphs and header controls inside their parent.
fn top<'a>(xml: &'a str, tags: &regex::Regex) -> Vec<&'a str> {
    let (mut depth, mut start) = (0, 0);
    let mut out = vec![];
    for m in tags.find_iter(xml) {
        if depth == 0 {
            start = m.start()
        }
        if m.as_str().starts_with("</") {
            depth -= 1
        } else if !m.as_str().ends_with("/>") {
            depth += 1
        }
        if depth == 0 {
            out.push(&xml[start..m.end()])
        }
    }
    out
}
fn paras(xml: &str) -> Vec<&str> {
    top(xml, rx!(r"<hp:p\b[^>]*>|</hp:p>"))
}
fn top_runs(xml: &str) -> Vec<&str> {
    top(xml, rx!(r"<hp:run\b[^>]*>|</hp:run>"))
}
fn replace_text(p: &str, content: &str) -> String {
    let mut out = String::new();
    for r in top_runs(&strip(p)) {
        if let Some((prefix, _)) = r.rsplit_once("</hp:ctrl>") {
            out.push_str(prefix);
            out.push_str("</hp:ctrl></hp:run>")
        }
    }
    para(p, &(out + content))
}
fn char_id(tc: &str) -> &str {
    rx!(r#"<hp:run charPrIDRef="(\d+)""#)
        .captures(tc)
        .map_or("0", |m| m.get(1).unwrap().as_str())
}
fn sublist(tc: &str) -> (&str, &str, &str) {
    let start = tc.find("<hp:subList").unwrap();
    let start = start + opening(&tc[start..]).len();
    let end = tc.rfind("</hp:subList>").unwrap();
    (&tc[..start], &tc[start..end], &tc[end..])
}
fn fill(tc: &str, content: &str) -> String {
    let (a, body, z) = sublist(tc);
    let first = paras(body)[0];
    let empty = run(char_id(first), "");
    format!(
        "{a}{}{z}",
        replace_text(first, if content.is_empty() { &empty } else { content })
    )
}
fn cells(xml: &str) -> impl Iterator<Item = &str> {
    rx!(r"(?s)<hp:tc\b.*?</hp:tc>")
        .find_iter(xml)
        .map(|m| m.as_str())
}
fn map_cells(xml: &str, mut f: impl FnMut(usize, &str) -> String) -> String {
    let mut i = 0;
    rx!(r"(?s)<hp:tc\b.*?</hp:tc>")
        .replace_all(xml, |c: &regex::Captures| {
            let s = f(i, &c[0]);
            i += 1;
            s
        })
        .into_owned()
}
fn named(xml: &mut String, name: &str, f: impl FnOnce(&str) -> String) {
    let start = xml.find(&format!(r#"<hp:tc name="{name}""#)).unwrap();
    let end = start + xml[start..].find("</hp:tc>").unwrap();
    xml.replace_range(start..end, &f(&xml[start..end]));
}
fn set(xml: &mut String, name: &str, text: &str) {
    named(xml, name, |tc| {
        let first = paras(sublist(tc).1)[0];
        let r = top_runs(first)
            .into_iter()
            .find(|r| !r.contains("<hp:ctrl>"))
            .unwrap_or(first);
        fill(tc, &run(char_id(r), text))
    })
}
fn approvals(xml: &mut String, s: &V, letter: bool) -> Result<()> {
    set(
        xml,
        "문서번호",
        field(
            s,
            "doc_no",
            if letter {
                "○○팀-○○"
            } else {
                "○○부-○○"
            },
        )?,
    );
    set(
        xml,
        if letter {
            "시행일자"
        } else {
            "결재완료일자"
        },
        field(s, "date", "")?,
    );
    set(xml, "공개여부", field(s, "disclosure", "공개")?);
    for (key, prefix, max) in [
        ("approvers", "직위", 4),
        ("cooperators", "협조직위", if letter { 3 } else { 6 }),
    ] {
        let names = optional(s, key)?;
        if names.len() > max {
            return Err("auc_json_approvals");
        }
        for i in 0..max {
            set(
                xml,
                &format!("{prefix}.{}", i + 1),
                names.get(i).map_or(Ok(""), string)?,
            )
        }
    }
    Ok(())
}
fn unique(xml: &str) -> String {
    let re = rx!(r#"<hp:(tbl|pic|rect) id="(\d+)""#);
    let reserved: HashSet<_> = re.captures_iter(xml).map(|m| m[2].to_owned()).collect();
    let mut used = HashSet::new();
    let mut ids = 1800000000..2100000000;
    re.replace_all(xml, |m: &regex::Captures| {
        if used.insert(m[2].to_owned()) {
            return m[0].to_owned();
        }
        let id = ids.find(|i| !reserved.contains(&i.to_string())).unwrap();
        format!(r#"<hp:{} id="{id}""#, &m[1])
    })
    .into_owned()
}
fn preview(xml: &str) -> String {
    paras(xml)
        .iter()
        .map(|p| {
            rx!(r"<hp:t>([^<]*)</hp:t>")
                .captures_iter(p)
                .map(|m| privacy::decode(&m[1]))
                .collect::<String>()
                .trim()
                .to_owned()
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\r\n")
}
/// Render and check both the JSON and the generated document before release.
pub fn render(data: &[u8]) -> Result<Vec<u8>> {
    render_detailed(data).map_err(|code| {
        if code.starts_with("auc_json_") {
            BAD
        } else {
            code
        }
    })
}

/// Same validation with fixed diagnostic codes for the local AI log.
pub fn render_detailed(data: &[u8]) -> Result<Vec<u8>> {
    render_with_start(data).map(|(bytes, _)| bytes)
}

pub fn render_with_start(data: &[u8]) -> Result<(Vec<u8>, V)> {
    if data.len() > MAX_JSON_BYTES {
        return Err(LARGE);
    }
    let s: V = serde_json::from_slice(data).map_err(|_| "auc_json_decode")?;
    if !matches!(s["type"].as_str(), Some("gongmun" | "report" | "yoji")) {
        return Err("auc_json_type");
    }
    if privacy::json(&s) {
        return Err(PRIVATE);
    }
    build(&s, Render::Final)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Render {
    #[cfg(test)]
    Original,
    Final,
    Preview {
        body_closed: bool,
    },
}

fn build(s: &V, mode: Render) -> Result<(Vec<u8>, V)> {
    let partial = matches!(mode, Render::Preview { .. });
    let kind = string(&s["type"])?;
    let b = kind == "report" && s["style"] == "b";
    let template: &[u8] = match kind {
        "gongmun" => include_bytes!("templates/gongmun.hwpx"),
        "yoji" => include_bytes!("templates/yoji.hwpx"),
        "report" if b => include_bytes!("templates/report_b.hwpx"),
        "report" => include_bytes!("templates/report.hwpx"),
        _ => return Err(BAD),
    };
    let mut zip = ZipArchive::new(Cursor::new(template)).map_err(|_| BAD)?;
    let mut read = |name: &str| -> Result<String> {
        let mut xml = String::new();
        zip.by_name(name)
            .map_err(|_| BAD)?
            .read_to_string(&mut xml)
            .map_err(|_| BAD)?;
        Ok(xml)
    };
    let mut header = read(HEADER)?;
    let mut cover = read(SEC)?;
    let source = if b {
        read(BODY)?
    } else {
        std::mem::take(&mut cover)
    };
    let p = paras(&source);
    let mut xml = source.split_once(p[0]).unwrap().0.to_owned();
    let mut start = V::Null;
    match kind {
        "gongmun" => gongmun::build(s, &p, &mut header, &mut xml, mode)?,
        "yoji" => pages::yoji(s, &p, &mut xml, partial)?,
        _ => start = pages::report(s, &p, b, &mut cover, &mut xml, partial)?,
    }
    xml.push_str(source.rsplit_once(p.last().unwrap()).unwrap().1);
    let mut sections = if b {
        vec![unique(&cover), unique(&xml)]
    } else {
        vec![unique(&xml)]
    };
    for section in &sections {
        roxmltree::Document::parse(section).map_err(|_| BAD)?;
    }
    // check_privacy.py reads section0 only. JSON checking covers both sections.
    if privacy::xml(&sections[0]) {
        return Err(PRIVATE);
    }
    let text: String = sections
        .iter()
        .map(|s| preview(s))
        .collect::<Vec<_>>()
        .join("\r\n")
        .chars()
        .take(1024)
        .collect();
    if mode == Render::Final || partial {
        blank::apply(&mut header, &mut sections)?;
    }
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|_| BAD)?;
        let name = entry.name().map_err(|_| BAD)?;
        let name = name.as_ref();
        let method = if matches!(name, "mimetype" | "version.xml") || name.ends_with(".png") {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        out.start_file(
            name,
            SimpleFileOptions::default().compression_method(method),
        )
        .map_err(|_| BAD)?;
        let replacement = match name {
            SEC => Some(&sections[0]),
            BODY => sections.get(1),
            HEADER => Some(&header),
            "Preview/PrvText.txt" => Some(&text),
            _ => None,
        };
        if let Some(x) = replacement {
            out.write_all(x.as_bytes()).map_err(|_| BAD)?
        } else {
            std::io::copy(&mut entry, &mut out).map_err(|_| BAD)?;
        }
    }
    let bytes = out.finish().map_err(|_| BAD)?.into_inner();
    if bytes.len() > crate::MAX_BYTES {
        return Err(LARGE);
    }
    Ok((bytes, start))
}

#[cfg(test)]
mod tests;
