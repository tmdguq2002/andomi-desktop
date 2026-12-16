//! Core <-> worker NDJSON protocol `andomi.worker/1` (architecture.md §5.5).
//!
//! One JSON value per line. A message with an `id` must be answered with the same `id`;
//! `cancel` and `shutdown` are notifications without one.

use serde::{Deserialize, Serialize};

use super::common::{
    HelperId, InputFile, JobError, JobId, JobPartial, JobSummary, JsonObject, OnConflict,
    OutputFile, Progress, VersionOne,
};
use super::helper::UnavailableReason;

/// Literal `"andomi.worker/1"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[derive(Default)]
pub enum WorkerProtocol {
    #[default]
    #[serde(rename = "andomi.worker/1")]
    V1,
}

/// Core -> worker line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct WorkerCommand {
    #[cfg_attr(feature = "codegen", ts(type = "1"))]
    pub v: VersionOne,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub id: Option<String>,
    #[serde(flatten)]
    pub call: WorkerCall,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(tag = "method", content = "params", rename_all = "lowercase")]
pub enum WorkerCall {
    Hello(HelloParams),
    Run(Box<RunParams>),
    Cancel(CancelParams),
    Ping,
    Capabilities,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelloParams {
    pub core_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RunParams {
    pub job_id: JobId,
    pub helper_id: HelperId,
    pub inputs: Vec<InputFile>,
    #[cfg_attr(feature = "codegen", ts(type = "Record<string, unknown>"))]
    pub options: JsonObject,
    pub output: RunOutput,
    pub limits: RunLimits,
}

/// Output policy after the core resolved the directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RunOutput {
    pub dir: String,
    /// `null`: the helper's default suffix.
    pub suffix: Option<String>,
    pub on_conflict: OnConflict,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RunLimits {
    pub timeout_ms: u64,
    pub max_memory_mb: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CancelParams {
    pub job_id: JobId,
}

/// Worker -> core line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(untagged)]
pub enum WorkerMessage {
    Error(WorkerErrorResponse),
    Result(WorkerResultResponse),
    Event(WorkerEventMessage),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct WorkerErrorResponse {
    #[cfg_attr(feature = "codegen", ts(type = "1"))]
    pub v: VersionOne,
    pub id: String,
    pub error: JobError,
}

/// `result` is `HelloResult`, `RunResult` or `CapabilitiesResult`, depending on the method
/// that was sent with this `id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct WorkerResultResponse {
    #[cfg_attr(feature = "codegen", ts(type = "1"))]
    pub v: VersionOne,
    pub id: String,
    #[cfg_attr(feature = "codegen", ts(type = "unknown"))]
    pub result: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub struct WorkerEventMessage {
    #[cfg_attr(feature = "codegen", ts(type = "1"))]
    pub v: VersionOne,
    #[serde(flatten)]
    pub event: WorkerEvent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(tag = "event", content = "params", rename_all = "lowercase")]
pub enum WorkerEvent {
    Progress(ProgressParams),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProgressParams {
    pub job_id: JobId,
    pub progress: Progress,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelloResult {
    pub worker_version: String,
    pub protocol: WorkerProtocol,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub outputs: Vec<OutputFile>,
    pub summary: JobSummary,
    pub partial: Option<JobPartial>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CapabilitiesResult {
    pub processors: Vec<ProcessorCapability>,
    pub models: Vec<ModelCapability>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProcessorCapability {
    pub helper_id: HelperId,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub version: Option<String>,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub reason: Option<UnavailableReason>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ModelCapability {
    pub id: String,
    pub sha256: String,
    pub loaded: bool,
}
