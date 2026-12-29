use super::{list, optional, parts, string, Result, V};
use andomi_docfmt::{layout, Block, BulletId, ColAlign, Rules, Run};

const TABLE: &str = "auc_json_table";
fn row(v: &V) -> Result<Vec<String>> {
    list(v)?
        .iter()
        .map(|c| string(c).map(str::to_owned))
        .collect()
}
fn runs(v: &V) -> Result<Vec<Run>> {
    Ok(parts(v)?
        .into_iter()
        .map(|(s, bold)| Run {
            text: s.into(),
            bold,
        })
        .collect())
}
fn block(v: &V) -> Result<Block> {
    if let Some(t) = v.get("table") {
        let header = row(&t["header"])?;
        let rows = list(&t["rows"])?
            .iter()
            .map(row)
            .collect::<Result<Vec<_>>>()?;
        if !(1..=10).contains(&header.len())
            || !(1..=30).contains(&rows.len())
            || rows.iter().any(|r| r.len() != header.len())
        {
            return Err(TABLE);
        }
        return Ok(Block::Table {
            align: vec![ColAlign::Default; header.len()],
            header,
            rows,
        });
    }
    for (key, id) in [
        ("circle", BulletId::L1),
        ("square", BulletId::L1),
        ("agenda", BulletId::L1),
        ("num", BulletId::L1),
        ("dash", BulletId::L2),
        ("bullet", BulletId::L2),
        ("note", BulletId::Ref),
    ] {
        if let Some(value) = v.get(key) {
            return Ok(Block::Bullet {
                id,
                runs: runs(value)?,
            });
        }
    }
    Err("auc_json_block")
}
pub(super) fn render(doc: &V) -> Result<(Vec<u8>, V)> {
    if doc["type"] != "report" {
        return Err("auc_json_type");
    }
    let mut blocks = vec![Block::Title {
        runs: runs(&doc["title"])?,
    }];
    for (i, s) in list(&doc["sections"])?.iter().enumerate() {
        if let Some(title) = s.get("title") {
            blocks.push(Block::Heading {
                level: 1,
                number: format!("{}.", i + 1),
                runs: runs(title)?,
            });
        }
        for item in optional(s, "blocks")? {
            blocks.push(block(item)?)
        }
    }
    let rules = Rules::from_json(include_str!("../../../andomi-docfmt/rules/general.v1.json"))
        .expect("general rules");
    let built =
        crate::create(&layout::plan(&blocks, &rules), &rules, None).map_err(|e| e.code())?;
    Ok((built.bytes, V::Null))
}

// The shared report parser aliases "bullet" to a top-level item in style A.
// Preserve the general format's nesting before applying its validation.
pub(super) fn parse(reply: &str) -> Result<V> {
    let mut raw = super::chat::extract(reply)?;
    if raw["type"] != "report" {
        return Err("auc_json_type");
    }
    for section in raw
        .get_mut("sections")
        .and_then(V::as_array_mut)
        .into_iter()
        .flatten()
    {
        for item in section
            .get_mut("blocks")
            .and_then(V::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(obj) = item.as_object_mut() {
                if obj.contains_key("photo") {
                    return Err("auc_json_block");
                }
                if let Some(value) = obj.remove("bullet") {
                    obj.insert("dash".into(), value);
                }
            }
        }
    }
    super::chat::parse(&raw.to_string())
}
