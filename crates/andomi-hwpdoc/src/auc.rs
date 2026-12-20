//! Offline AUC templates. Only embedded, precompiled layouts contain markup.
//! Keep the original XML controls intact for Studio's first import.
use crate::{open, Error};
use andomi_docfmt::{Block, BulletId, Run};
use std::{
    collections::HashMap,
    io::{Cursor, Read, Write},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

type Fields = HashMap<String, String>;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// Substitute once: user text (including literal {{...}}) never becomes a template.
fn fill(mut xml: &str, values: &Fields) -> String {
    let mut out = String::new();
    while let Some((prefix, rest)) = xml.split_once("{{") {
        let (key, tail) = rest.split_once("}}").expect("embedded slot");
        out.push_str(prefix);
        out.push_str(&values[key]);
        xml = tail;
    }
    out.push_str(xml);
    out
}

fn plain(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

fn line(proto: &str, prefix: &str, runs: &[Run], normal: u8, bold: u8) -> String {
    let run = |id, s: &str| {
        format!(
            r#"<hp:run charPrIDRef="{id}"><hp:t>{}</hp:t></hp:run>"#,
            escape(s)
        )
    };
    let mut xml = if prefix.is_empty() {
        String::new()
    } else {
        run(normal, prefix)
    };
    for r in runs {
        xml.push_str(&run(if r.bold { bold } else { normal }, &r.text));
    }
    proto.replace("{{runs}}", &xml)
}

fn table(p: &Fields, header: &[String], rows: &[Vec<String>], id: usize) -> Result<String, Error> {
    let n = header.len();
    if n == 0 || rows.iter().any(|r| r.len() != n) {
        return Err(Error::InvalidFile);
    }
    let num = |key: &str| p[key].parse::<usize>().expect("embedded dimension");
    let mut widths: Vec<_> = header.iter().map(|v| v.chars().count().max(3)).collect();
    for row in rows {
        for (w, v) in widths.iter_mut().zip(row) {
            *w = (*w).max(v.chars().count());
        }
    }
    let sum: usize = widths.iter().sum();
    let total = num("width");
    for w in &mut widths {
        *w = *w * total / sum;
    }
    widths[n - 1] += total - widths.iter().sum::<usize>();
    let mut cells = String::new();
    for (r, row) in std::iter::once(header)
        .chain(rows.iter().map(Vec::as_slice))
        .enumerate()
    {
        cells.push_str("<hp:tr>");
        for (c, value) in row.iter().enumerate() {
            let proto = &p[&format!("cell{}{}", r.min(2), c.min(2))];
            let value = if r > 0 && matches!(header[c].trim(), "성명" | "이름") {
                "○○○"
            } else {
                value
            };
            cells.push_str(&fill(
                proto,
                &Fields::from([
                    ("width".into(), widths[c].to_string()),
                    ("row".into(), r.to_string()),
                    ("col".into(), c.to_string()),
                    ("value".into(), escape(value)),
                ]),
            ));
        }
        cells.push_str("</hp:tr>");
    }
    Ok(fill(
        &p["table"],
        &Fields::from([
            ("id".into(), id.to_string()),
            ("rows".into(), (rows.len() + 1).to_string()),
            ("cols".into(), n.to_string()),
            (
                "height".into(),
                (num("head_height") + num("row_height") * rows.len()).to_string(),
            ),
            ("cells".into(), cells),
        ]),
    ))
}

fn letter(
    p: &Fields,
    values: &mut Fields,
    blocks: &[Block],
    attachments: &str,
) -> Result<String, Error> {
    let mut body = String::new();
    let mut count = 0;
    let mut sub = 0;
    let numbered = blocks
        .iter()
        .filter(|b| !matches!(b, Block::Table { .. }))
        .count()
        > 1;
    for (i, block) in blocks.iter().enumerate() {
        let runs = match block {
            Block::Body { runs } | Block::Heading { runs, .. } | Block::Bullet { runs, .. } => runs,
            Block::Table { header, rows, .. } if i > 0 => {
                let items: String = rows
                    .iter()
                    .map(|row| p["item"].replace("{{value}}", &escape(&row.join("  |  "))))
                    .collect();
                let height = rows.len().max(1) * 2057;
                let box_values = Fields::from([
                    ("heading".into(), escape(&header.join("  |  "))),
                    ("items".into(), items),
                    ("height".into(), (2964 + height).to_string()),
                    ("itemHeight".into(), height.to_string()),
                    ("id".into(), (1800000000 + i).to_string()),
                ]);
                body.push_str(&fill(&p["box"], &box_values));
                continue;
            }
            _ => return Err(Error::Unsupported),
        };
        let prefix = if i > 0
            && matches!(
                block,
                Block::Bullet {
                    id: BulletId::L2 | BulletId::L3 | BulletId::L4,
                    ..
                }
            ) {
            let label = "가나다라마바사아자차카타파하"
                .chars()
                .nth(sub)
                .ok_or(Error::TooLarge)?;
            sub += 1;
            format!("  {label}. ")
        } else if numbered {
            count += 1;
            sub = 0;
            format!("{count}. ")
        } else {
            String::new()
        };
        let proto = if i == 0 {
            if numbered {
                "first"
            } else {
                "flat"
            }
        } else {
            "main"
        };
        values.insert("runs".into(), line("{{runs}}", &prefix, runs, 7, 22));
        body.push_str(&fill(&p[proto], values));
    }
    let items: Vec<_> = attachments
        .split(['\n', ';'])
        .map(str::trim)
        .filter(|a| !matches!(*a, "" | "없음" | "미정" | "○○"))
        .collect();
    for (i, item) in items.iter().enumerate() {
        let mut label = if i == 0 {
            "붙임  ".to_string()
        } else {
            "      ".to_string()
        };
        if items.len() > 1 {
            label.push_str(&format!("{}. ", i + 1));
        }
        let name = item.trim_end_matches('.');
        let units = if name.ends_with('부') { "" } else { " 1부" };
        body.push_str(&line(
            &p["main"],
            &format!("{label}{name}{units}."),
            &[],
            7,
            22,
        ));
    }
    if body.ends_with("</hp:p>") {
        body.truncate(body.len() - 7);
        body.push_str(&line("{{runs}}", "  끝.", &[], 7, 22));
        body.push_str("</hp:p>");
    }
    Ok(body)
}

fn report_body(kind: &str, p: &Fields, blocks: &[Block]) -> Result<String, Error> {
    let yoji = kind == "yoji";
    let b = kind == "report_b";
    let dense = yoji && blocks.iter().any(|x| matches!(x, Block::Table { .. }));
    let mut body = String::new();
    let (mut section, mut number) = (0, 0);
    for (i, block) in blocks.iter().enumerate() {
        let id = 1800000000 + i;
        let (runs, bullet) = match block {
            Block::Table { header, rows, .. } => {
                body.push_str(&table(p, header, rows, id)?);
                continue;
            }
            Block::Heading { level: 1, runs, .. } if !yoji => {
                if section > 0 {
                    body.push_str(&p["gap"]);
                }
                let roman = "ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩ".chars().nth(section).ok_or(Error::TooLarge)?;
                let heading = plain(runs);
                let len = heading.chars().count();
                let width = if b {
                    (len * 2050 + 600).clamp(14461, 41000)
                } else {
                    // A's paragraph style 6 reserves 4,500 units inside the
                    // cell, in addition to the cell margins. Leave room for both.
                    (len * 1750 + 5200).clamp(11827, 43000)
                };
                let fixed = p["fixed"].parse::<usize>().expect("heading margin");
                body.push_str(&fill(
                    &p[if section == 0 { "initial" } else { "heading" }],
                    &Fields::from([
                        ("roman".into(), roman.to_string()),
                        ("heading".into(), escape(&heading)),
                        ("width".into(), width.to_string()),
                        ("total".into(), (fixed + width).to_string()),
                        ("id".into(), id.to_string()),
                    ]),
                ));
                section += 1;
                number = 0;
                continue;
            }
            Block::Heading { runs, .. } if !yoji => {
                number += 1;
                if b {
                    body.push_str(&line(&p["agenda"], "    ", runs, 55, 55));
                } else {
                    body.push_str(&line(&p["num"], &format!(" {number}. "), runs, 19, 19));
                }
                continue;
            }
            Block::Heading { runs, .. } => {
                body.push_str(&line(&p["main"], "", runs, 34, 34));
                continue;
            }
            Block::Bullet { id, runs } => (runs, *id),
            Block::Body { runs } => (runs, BulletId::L1),
            _ => return Err(Error::Unsupported),
        };
        let note = matches!(bullet, BulletId::Note | BulletId::Ref);
        let dash = bullet != BulletId::L1 && !note;
        let (style, mark, normal, bold) = if yoji {
            let style = match (dense, dash) {
                (true, true) => "dense_dash",
                (true, false) => "dense",
                (false, true) => "dash",
                _ => "main",
            };
            (
                style,
                if note {
                    " ※ "
                } else if dash {
                    "  - "
                } else {
                    " ❍ "
                },
                33,
                34,
            )
        } else if note {
            (
                "note",
                " ※ ",
                if b { 64 } else { 31 },
                if b { 28 } else { 31 },
            )
        } else if b && matches!(bullet, BulletId::L3 | BulletId::L4) {
            ("bullet", "      • ", 2, 28)
        } else if dash {
            (
                "dash",
                "  - ",
                if b { 2 } else { 20 },
                if b { 28 } else { 16 },
            )
        } else if b {
            ("main", "  □ ", 2, 28)
        } else {
            ("main", " ○ ", 12, 16)
        };
        body.push_str(&line(&p[style], mark, runs, normal, bold));
        if body.len() > crate::MAX_BYTES / 2 {
            return Err(Error::TooLarge);
        }
    }
    Ok(body)
}

/// Render the reviewed draft. The first heading supplies both cover and body titles.
pub fn create(kind: &str, fields: &Fields, blocks: &[Block]) -> Result<Vec<u8>, Error> {
    let bytes: &[u8] = match kind {
        "yoji" => include_bytes!("../auc/yoji.zip"),
        "report" => include_bytes!("../auc/report.zip"),
        "report_b" => include_bytes!("../auc/report_b.zip"),
        "gongmun" => include_bytes!("../auc/gongmun.zip"),
        _ => return Err(Error::Unsupported),
    };
    let [Block::Title { runs }, body @ ..] = blocks else {
        return Err(Error::InvalidFile);
    };
    if body.is_empty()
        || fields
            .values()
            .any(|s| s.len() > 12000 || s.chars().any(|c| c.is_control() && c != '\n' && c != '\t'))
    {
        return Err(Error::InvalidFile);
    }
    let get = |key: &str| fields.get(key).map_or("", |s| s.trim());
    let mut values = Fields::new();
    for (key, default) in [
        ("dept", "○○"),
        ("disclosure", "○○"),
        ("intro", "○○"),
        ("subtitle", ""),
        ("sender", "○○"),
        ("date", "○○"),
        ("via", ""),
        ("label", "개  요"),
        ("to", "○○"),
    ] {
        let s = get(key);
        values.insert(key.into(), escape(if s.is_empty() { default } else { s }));
    }
    values.insert("title".into(), escape(&plain(runs)));
    let multiple = get("to").contains(',');
    values.insert(
        "receivers".into(),
        if multiple {
            escape(get("to"))
        } else {
            String::new()
        },
    );
    if multiple {
        values.insert("to".into(), "수신자참조".into());
    }
    for (key, prefix, max) in [
        ("approval", "a", 4),
        ("cooperation", "c", if kind == "gongmun" { 3 } else { 6 }),
    ] {
        let mut positions = get(key).split([',', '/']).map(str::trim);
        for i in 0..max {
            values.insert(
                format!("{prefix}{i}"),
                escape(positions.next().unwrap_or("")),
            );
        }
        if positions.next().is_some() {
            return Err(Error::TooLarge);
        }
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| Error::Failed)?;
    let p: Fields =
        serde_json::from_reader(archive.by_name("parts.json").map_err(|_| Error::Failed)?)
            .map_err(|_| Error::Failed)?;
    let mut xml = if kind == "gongmun" {
        letter(&p, &mut values, body, get("attachments"))?
    } else {
        report_body(kind, &p, body)?
    };
    if !matches!(get("photo"), "" | "없음" | "○○") && kind != "gongmun" {
        let (left, right) = if kind == "yoji" {
            get("photo").split_once('/').unwrap_or((get("photo"), ""))
        } else {
            (get("photo"), "")
        };
        values.insert("caption".into(), escape(left));
        values.insert("right".into(), escape(right));
        xml.push_str(&fill(&p["photo"], &values));
    }
    if let Some(end) = p.get("end") {
        let pos = xml.rfind("</hp:p>").ok_or(Error::Failed)?;
        xml.insert_str(pos, end);
    }
    values.insert("body".into(), xml);
    let subline = if kind == "report_b" && !get("subtitle").is_empty() {
        fill(&p["subtitle"], &values)
    } else {
        String::new()
    };
    values.insert("subline".into(), subline);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|_| Error::Failed)?;
        let name = file.name().map_err(|_| Error::Failed)?.into_owned();
        if name == "parts.json" {
            continue;
        }
        let method = if name == "mimetype" || name == "version.xml" || name.ends_with(".png") {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        writer
            .start_file(
                &name,
                SimpleFileOptions::default().compression_method(method),
            )
            .map_err(|_| Error::Failed)?;
        if name.starts_with("Contents/section") {
            let mut section = String::new();
            file.read_to_string(&mut section)
                .map_err(|_| Error::Failed)?;
            writer
                .write_all(fill(&section, &values).as_bytes())
                .map_err(|_| Error::Failed)?;
        } else {
            std::io::copy(&mut file, &mut writer).map_err(|_| Error::Failed)?;
        }
    }
    let output = writer.finish().map_err(|_| Error::Failed)?.into_inner();
    let core = open(&output)?;
    if kind == "yoji" && core.page_count() > 1 {
        return Err(Error::YojiOverflow);
    }
    Ok(output)
}
