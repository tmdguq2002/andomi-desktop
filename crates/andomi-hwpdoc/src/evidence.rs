//! Text and fence values for one body paragraph, computed from bytes the
//! editor exported (rhwp document_agent_command.md §3). The editor checks
//! them again before it changes anything.
use crate::{open, Error};
use rhwp::DocumentCore;
use sha2::{Digest, Sha256};

/// Longest paragraph the editor accepts as a target (code points).
pub const MAX_TARGET_CHARS: usize = 4000;

#[derive(Debug, PartialEq, Eq)]
pub struct Paragraph {
    pub text: String,
    /// Code points.
    pub length: usize,
    pub before_sha256: String,
    pub format_sha256: String,
    pub adjacent_sha256: String,
}

/// Lower-case hex SHA-256.
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn id(json: Result<String, rhwp::HwpError>, key: &str) -> Result<u64, Error> {
    let value: serde_json::Value =
        serde_json::from_str(&json.map_err(|_| Error::InvalidFile)?).map_err(|_| Error::Failed)?;
    value[key].as_u64().ok_or(Error::Failed)
}

struct Facts {
    text: String,
    length: usize,
    para_shape: u64,
    style: u64,
    char_shapes: Vec<u64>,
    controls: Vec<usize>,
}

fn facts(core: &DocumentCore, s: usize, p: usize) -> Result<Facts, Error> {
    let para = core
        .document()
        .sections
        .get(s)
        .and_then(|sec| sec.paragraphs.get(p))
        .ok_or(Error::InvalidFile)?;
    let length = core
        .get_paragraph_length_native(s, p)
        .map_err(|_| Error::InvalidFile)?;
    let text = if length > 0 {
        core.get_text_range_native(s, p, 0, length)
            .map_err(|_| Error::InvalidFile)?
    } else {
        String::new()
    };
    let char_shapes = (0..length.max(1))
        .map(|o| id(core.get_char_properties_at_native(s, p, o), "charShapeId"))
        .collect::<Result<_, _>>()?;
    Ok(Facts {
        text,
        length,
        para_shape: id(core.get_para_properties_at_native(s, p), "paraShapeId")?,
        style: para.style_id as u64,
        char_shapes,
        controls: para.control_text_positions(),
    })
}

fn list<T: ToString>(items: &[T]) -> String {
    items.iter().map(T::to_string).collect::<Vec<_>>().join(",")
}

/// `JSON.stringify` of AdjacentParagraphV1.
fn semantic(s: usize, p: usize, f: &Facts) -> String {
    format!(
        r#"{{"section":{s},"paragraph":{p},"length":{},"textSha256":"{}","paraShapeId":{},"styleId":{},"charShapeIds":[{}],"controls":[{}]}}"#,
        f.length,
        digest(f.text.as_bytes()),
        f.para_shape,
        f.style,
        list(&f.char_shapes),
        list(&f.controls),
    )
}

fn neighbour(core: &DocumentCore, s: usize, p: Option<usize>) -> Result<String, Error> {
    let count = core
        .get_paragraph_count_native(s)
        .map_err(|_| Error::InvalidFile)?;
    match p.filter(|&p| p < count) {
        Some(p) => Ok(semantic(s, p, &facts(core, s, p)?)),
        None => Ok("null".into()),
    }
}

fn format_json(char_shape: u64, para_shape: u64, style: u64) -> String {
    format!(
        r#"{{"schemaVersion":1,"charShapeId":{char_shape},"paraShapeId":{para_shape},"styleId":{style}}}"#
    )
}

/// The paragraph's text and the three SHA values `applyTextCommand` expects.
pub fn paragraph(bytes: &[u8], section: usize, paragraph: usize) -> Result<Paragraph, Error> {
    let core = open(bytes)?;
    let f = facts(&core, section, paragraph)?;
    validate(&core, section, paragraph, &f)?;
    let format = format_json(f.char_shapes[0], f.para_shape, f.style);

    let adjacent = format!(
        r#"{{"schemaVersion":1,"previous":{},"next":{}}}"#,
        neighbour(&core, section, paragraph.checked_sub(1))?,
        neighbour(&core, section, Some(paragraph + 1))?,
    );
    Ok(Paragraph {
        before_sha256: digest(f.text.as_bytes()),
        format_sha256: digest(format.as_bytes()),
        adjacent_sha256: digest(adjacent.as_bytes()),
        text: f.text,
        length: f.length,
    })
}

/// Enumerate body targets once without computing neighbour hashes until apply.
pub fn polish_targets(bytes: &[u8]) -> Result<Vec<(usize, usize, String)>, Error> {
    let core = open(bytes)?;
    let mut targets = Vec::new();
    for (s, section) in core.document().sections.iter().enumerate() {
        for (p, para) in section.paragraphs.iter().enumerate() {
            if !para.controls.is_empty()
                || para.text.trim().is_empty()
                || para.text.contains("○○")
                || para.text.chars().count() > MAX_TARGET_CHARS
            {
                continue;
            }
            let f = facts(&core, s, p)?;
            if validate(&core, s, p, &f).is_ok() && f.text == para.text {
                targets.push((s, p, f.text));
            }
        }
    }
    Ok(targets)
}

fn validate(core: &DocumentCore, section: usize, paragraph: usize, f: &Facts) -> Result<(), Error> {
    let in_field = (0..=f.length).any(|o| {
        core.get_field_info_at(section, paragraph, o)
            .contains(r#""inField":true"#)
    });
    let char_shape = f.char_shapes[0];
    if !f.controls.is_empty()
        || in_field
        || f.length > MAX_TARGET_CHARS
        || f.char_shapes.iter().any(|&c| c != char_shape)
    {
        return Err(Error::Unsupported);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    // Vectors from rhwp document_agent_command.md §3 (v0.9.2).
    #[test]
    fn canonical_forms_match_the_editor_contract() {
        assert_eq!(
            digest("기존 문단".as_bytes()),
            "73b107c1b8b366ea082beba6cf29568890d48845fa212849f74b516209a6378e"
        );
        assert_eq!(
            digest(format_json(4, 2, 3).as_bytes()),
            "5479c59c8c99dde1c9bb45c70a4689eab28233b28dcf31976db9ab8e4b74ec71"
        );
        let side = |text: &str| Facts {
            text: text.into(),
            length: text.chars().count(),
            para_shape: 2,
            style: 3,
            char_shapes: vec![4; text.chars().count()],
            controls: vec![],
        };
        let adjacent = format!(
            r#"{{"schemaVersion":1,"previous":{},"next":{}}}"#,
            semantic(0, 0, &side("앞 문단")),
            semantic(0, 2, &side("뒤 문단"))
        );
        assert_eq!(
            digest(adjacent.as_bytes()),
            "17026195f4004b9995060c1dd27a14fb8619c9afc502a371cbdebf94025b7568"
        );
    }
}
