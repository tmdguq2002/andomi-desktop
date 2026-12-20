//! Local templates and one-use, short-lived consent tokens. No network access.
use crate::DocError;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
const LIMIT: usize = 6000;
const TTL: u64 = 120;
const FORMAT:&str="머리말·맺음말 없이 마크다운 본문만 작성하세요. 첫 줄은 # 제목, 항목은 ## 부터 ##### 까지 순서대로, 글머리는 - 와 두 칸씩 들여쓰기(최대 4단계), 주석은 * , 참고는 ※ , 표는 머리 행과 구분 행이 있는 파이프 표만 사용하세요. 자료 밖 날짜·기한·금액·근거·결정 사항을 만들지 말고 필수 미상 값은 ○○로 남기세요. 자료에 있어도 이름은 ○○○, 전화는 031-389-○○○○, 이메일은 ○○○@auc.or.kr로 가리세요. 문서번호·시행일자는 직접 채울 수 있게 ○○로 두세요.";
#[derive(Deserialize, Serialize)]
pub struct Field {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub question: String,
    pub kind: String,
    pub required: bool,
    pub max: usize,
}
#[derive(Deserialize, Serialize)]
pub struct Template {
    pub id: String,
    pub title: String,
    pub fields: Vec<Field>,
    #[serde(skip_serializing)]
    prompt: String,
}
pub fn templates() -> Vec<Template> {
    [
        include_str!("../templates/yoji.json"),
        include_str!("../templates/result.json"),
        include_str!("../templates/gongmun.json"),
        include_str!("../templates/cover-title.json"),
        include_str!("../templates/polish.json"),
    ]
    .iter()
    .map(|s| serde_json::from_str(s).expect("embedded template"))
    .collect()
}
fn safe(s: &str) -> bool {
    !s.chars()
        .any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
}
pub fn render(
    id: &str,
    fields: &HashMap<String, String>,
    selection: Option<&str>,
) -> Result<String, DocError> {
    let t = templates()
        .into_iter()
        .find(|t| t.id == id)
        .ok_or(DocError::InvalidInput)?;
    if id == "polish" && selection.is_none_or(|s| s.chars().count() > 4000) {
        return Err(DocError::InvalidInput);
    }
    if (id == "cover-title" && selection.is_some())
        || fields.keys().any(|k| !t.fields.iter().any(|f| &f.id == k))
    {
        return Err(DocError::InvalidInput);
    }
    for f in &t.fields {
        let value = fields.get(&f.id).map_or("", String::as_str);
        if !safe(value)
            || (f.required && value.trim().is_empty())
            || value.trim().chars().count() > f.max
            || (f.kind == "line" && value.contains('\n'))
        {
            return Err(DocError::InvalidInput);
        }
    }
    let mut rest = t.prompt.as_str();
    let mut out = String::new();
    while let Some((prefix, tail)) = rest.split_once("{{") {
        out.push_str(prefix);
        let (name, next) = tail.split_once("}}").ok_or(DocError::InvalidInput)?;
        let (key, default) = name.split_once('|').unwrap_or((name, ""));
        out.push_str(if key == ">format" {
            FORMAT
        } else {
            fields
                .get(key)
                .map(|v| v.trim())
                .filter(|v| !v.is_empty())
                .unwrap_or(default)
        });
        rest = next;
    }
    out.push_str(rest);
    if let Some(s) = selection {
        if s.trim().is_empty() {
            return Err(DocError::NoSelection);
        }
        if !safe(s) {
            return Err(DocError::InvalidInput);
        }
        out.push_str("\n\n참고 자료:\n");
        out.push_str(s);
    }
    if out.chars().count() > LIMIT {
        return Err(DocError::TooLarge);
    }
    Ok(out)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub preview_id: String,
    pub message: String,
    pub chars: usize,
    pub limit: usize,
    pub destination: &'static str,
    pub includes_selection: bool,
    pub expires_in_sec: u64,
}
struct Pending {
    id: String,
    template_id: String,
    message: String,
    created: Instant,
}
#[derive(Default)]
pub struct PreviewStore(Option<Pending>);
impl PreviewStore {
    pub fn clear(&mut self) {
        self.0 = None;
    }
    pub fn preview(
        &mut self,
        template_id: &str,
        fields: &HashMap<String, String>,
        selection: Option<&str>,
    ) -> Result<Preview, DocError> {
        self.clear();
        let message = render(template_id, fields, selection)?;
        let mut buf = [0u8; 16];
        getrandom::fill(&mut buf).map_err(|_| DocError::InvalidInput)?;
        buf[6] = (buf[6] & 15) | 64;
        buf[8] = (buf[8] & 63) | 128;
        let hex = format!("{:032x}", u128::from_be_bytes(buf));
        let id = format!(
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..]
        );
        self.0 = Some(Pending {
            id: id.clone(),
            template_id: template_id.into(),
            message: message.clone(),
            created: Instant::now(),
        });
        Ok(Preview {
            preview_id: id,
            chars: message.chars().count(),
            message,
            limit: LIMIT,
            destination: "api.exaone.ai · k-exaone (LG AI연구원)",
            includes_selection: selection.is_some(),
            expires_in_sec: TTL,
        })
    }
    pub fn take(&mut self, id: &str, confirmed: bool) -> Result<(String, String), DocError> {
        let pending = self.0.take();
        if !confirmed {
            return Err(DocError::Cancelled);
        }
        let p = pending
            .filter(|p| p.id == id && p.created.elapsed() < Duration::from_secs(TTL))
            .ok_or(DocError::PreviewExpired)?;
        Ok((p.template_id, p.message))
    }
}
pub fn clean_response(s: &str) -> String {
    let s = s.trim();
    if let Some((first, body)) = s.split_once('\n') {
        if matches!(first.trim(), "```" | "```markdown" | "```md") {
            if let Some(inner) = body.strip_suffix("\n```") {
                return inner.trim().to_string();
            }
        }
    }
    s.into()
}
#[derive(Serialize)]
pub struct Candidate {
    pub title: String,
    pub subtitle: Option<String>,
}
pub fn candidates(s: &str) -> Result<Vec<Candidate>, DocError> {
    let clean = clean_response(s);
    let field = |label: &str| {
        clean
            .lines()
            .find_map(|line| line.trim().strip_prefix(label))
            .map(str::trim)
            .filter(|s| {
                !s.is_empty() && s.chars().count() <= 100 && !s.chars().any(char::is_control)
            })
            .map(str::to_string)
    };
    let subtitle = field("부제:");
    ["제목1:", "제목2:", "제목3:"]
        .iter()
        .map(|key| {
            Ok(Candidate {
                title: field(key).ok_or(DocError::InvalidResponse)?,
                subtitle: subtitle.clone(),
            })
        })
        .collect()
}
#[test]
fn expiry() {
    let mut store = PreviewStore::default();
    let p = store
        .preview(
            "cover-title",
            &HashMap::from([("title".into(), "제목".into())]),
            None,
        )
        .unwrap();
    store.0.as_mut().unwrap().created -= Duration::from_secs(TTL);
    assert_eq!(
        store.take(&p.preview_id, true),
        Err(DocError::PreviewExpired)
    );
}

#[test]
fn polish_requires_a_paragraph_and_explicit_consent() {
    let mut store = PreviewStore::default();
    let fields = HashMap::new();
    assert!(store.preview("polish", &fields, None).is_err());
    assert!(store
        .preview("polish", &fields, Some(&"가".repeat(4001)))
        .is_err());
    let p = store.preview("polish", &fields, Some("점검 실시")).unwrap();
    assert!(p.includes_selection && p.message.ends_with("점검 실시"));
    assert!(store.take(&p.preview_id, false).is_err());
    assert!(store.take(&p.preview_id, true).is_err());
}
