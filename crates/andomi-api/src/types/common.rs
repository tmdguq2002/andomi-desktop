//! Common types (architecture.md §5.2).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// JSON object with helper-defined keys (`Record<string, unknown>`).
pub type JsonObject = serde_json::Map<String, serde_json::Value>;

/// Literal `"andomi.job/1"`. Any other version fails to deserialize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[derive(Default)]
pub enum JobApi {
    #[default]
    #[serde(rename = "andomi.job/1")]
    V1,
}

/// Literal number `1`, used for `v` and `schemaVersion`. Any other value fails to deserialize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct VersionOne;

impl From<VersionOne> for u32 {
    fn from(_: VersionOne) -> u32 {
        1
    }
}

impl TryFrom<u32> for VersionOne {
    type Error = String;

    fn try_from(value: u32) -> Result<Self, String> {
        match value {
            1 => Ok(Self),
            other => Err(format!("unsupported version {other}, expected 1")),
        }
    }
}

#[cfg(feature = "codegen")]
impl schemars::JsonSchema for VersionOne {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "VersionOne".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "integer", "const": 1 })
    }
}

/// Canonical ULID: 26 uppercase Crockford base32 characters.
///
/// The value is validated because it becomes part of temporary file names (§5.5).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(
    feature = "codegen",
    ts(type = "string"),
    schemars(with = "String", extend("pattern" = "^[0-7][0-9A-HJKMNP-TV-Z]{25}$"))
)]
pub struct JobId(String);

impl JobId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for JobId {
    type Error = String;

    fn try_from(value: String) -> Result<Self, String> {
        let crockford =
            |b: u8| b.is_ascii_digit() || (b.is_ascii_uppercase() && !b"ILOU".contains(&b));
        let valid =
            value.len() == 26 && value.bytes().all(crockford) && value.as_bytes()[0] <= b'7';
        if valid {
            Ok(Self(value))
        } else {
            Err(format!("invalid ULID: {value:?}"))
        }
    }
}

impl From<JobId> for String {
    fn from(value: JobId) -> String {
        value.0
    }
}

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Helper identifier. Open set: new helpers add values without an API version change.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(transparent)]
pub struct HelperId(pub String);

impl HelperId {
    pub const BG_REMOVE: &'static str = "bg-remove";
    pub const PDF_MERGE: &'static str = "pdf-merge";
    pub const PDF_SPLIT: &'static str = "pdf-split";
    pub const FACE_BLUR: &'static str = "face-blur";
    pub const HWP_TO_PDF: &'static str = "hwp-to-pdf";
    pub const UPSCALE: &'static str = "upscale";

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for HelperId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Image,
    Pdf,
    Hwp,
    Hwpx,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InputFile {
    /// Absolute Windows path (drive letter or UNC).
    pub path: String,
    /// Display name including the extension.
    pub name: String,
    /// Lowercase, with the leading dot: `.jpg`.
    pub ext: String,
    pub kind: FileKind,
    pub size_bytes: u64,
}

/// `"same-as-input"` or `{ "path": "..." }`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub enum OutputDir {
    /// Folder of the first input.
    #[default]
    #[serde(rename = "same-as-input")]
    SameAsInput,
    #[serde(rename = "path")]
    Path(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[derive(Default)]
#[serde(rename_all = "lowercase")]
pub enum OnConflict {
    /// `name (2).ext`, `name (3).ext`, ...
    #[default]
    Rename,
    Overwrite,
    Fail,
}

/// `Default` is the documented default: same folder as the input, helper suffix, rename.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OutputPolicy {
    pub dir: OutputDir,
    /// Omitted: the helper's default suffix.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub suffix: Option<String>,
    pub on_conflict: OnConflict,
}

/// `Partial<OutputPolicy>`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OutputPolicyPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub dir: Option<OutputDir>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub suffix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub on_conflict: Option<OnConflict>,
}

impl OutputPolicyPatch {
    /// Fills omitted fields with the documented defaults.
    pub fn into_policy(self) -> OutputPolicy {
        OutputPolicy {
            dir: self.dir.unwrap_or_default(),
            suffix: self.suffix,
            on_conflict: self.on_conflict.unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum JobOrigin {
    Drop,
    Picker,
    Rerun,
    Agent,
    Menu,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JobRequest {
    pub api: JobApi,
    pub helper_id: HelperId,
    /// Absolute paths. The merge order is the order of this array and nothing else.
    pub inputs: Vec<String>,
    /// Validated against the helper's `optionsSchema`.
    #[cfg_attr(feature = "codegen", ts(type = "Record<string, unknown>"))]
    pub options: JsonObject,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub output: Option<OutputPolicyPatch>,
    pub origin: JobOrigin,
    /// Lets the core drop duplicate submissions.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub client_request_id: Option<String>,
    /// Original job when `origin` is `rerun`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub parent_job_id: Option<JobId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Machine key: `validate`, `load_model`, `infer`, `postprocess`, `write`, `open_doc`, `pages`, ...
    pub stage: String,
    /// Korean sentence for the speech bubble.
    pub message: String,
    /// 0 to 100, or `null` when unknown.
    #[cfg_attr(feature = "codegen", schemars(range(min = 0, max = 100)))]
    pub percent: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub current: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub total: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum OutputRole {
    /// The first primary output represents the job in the toast.
    Primary,
    Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OutputFile {
    pub path: String,
    pub name: String,
    pub kind: FileKind,
    pub size_bytes: u64,
    pub role: OutputRole,
}

/// `number | string`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(untagged)]
pub enum MetricValue {
    Number(#[cfg_attr(feature = "codegen", ts(type = "number"))] serde_json::Number),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JobSummary {
    /// Feature name shown to the user: "배경 지우기".
    pub title: String,
    /// "사진 3장 완료", "12쪽 → 3개 파일".
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "codegen",
        ts(optional, type = "Record<string, MetricValue>")
    )]
    pub metrics: Option<BTreeMap<String, MetricValue>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InputNotFound,
    InputUnsupported,
    InputTooLarge,
    InputTooMany,
    /// Dropped item without a file system path.
    InputVirtualFile,
    /// Password-protected PDF.
    InputEncrypted,
    /// Probably encrypted by document security software (header mismatch).
    InputDrm,
    InputCorrupt,
    /// For example a page range syntax error.
    OptionInvalid,
    /// No write permission, controlled folder access, ...
    OutputDenied,
    /// The file already exists (`onConflict: "fail"`), or no numbered name is free.
    OutputExists,
    OutputDiskFull,
    OutputPathTooLong,
    ModelMissing,
    ModelLoadFailed,
    OutOfMemory,
    /// For example Hancom Office is not installed.
    DependencyMissing,
    /// Hancom automation failed or stopped responding.
    DependencyFailed,
    WorkerCrashed,
    Timeout,
    Cancelled,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JobError {
    pub code: ErrorCode,
    /// Korean sentence for the user.
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub hint: Option<String>,
    /// For developers: logs and the details view only.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub detail: Option<String>,
    pub retryable: bool,
    /// Which input caused the error.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub input_path: Option<String>,
}

/// Partial failure of a batch job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JobPartial {
    pub succeeded: u32,
    pub failed: u32,
    pub errors: Vec<JobError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JobSnapshot {
    pub job_id: JobId,
    pub helper_id: HelperId,
    pub state: JobState,
    pub request: JobRequest,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub progress: Option<Progress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub outputs: Option<Vec<OutputFile>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub summary: Option<JobSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub error: Option<JobError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub partial: Option<JobPartial>,
    /// ISO-8601 UTC, like every timestamp in this API.
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub finished_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub elapsed_ms: Option<u64>,
}
