//! Core -> frontend events (architecture.md §5.4).

use serde::{Deserialize, Serialize};

use super::common::{
    JobApi, JobError, JobId, JobPartial, JobSnapshot, JobSummary, OutputFile, Progress,
};

/// Tauri event names. `agent://*` is reserved (§10).
pub mod event_names {
    pub const JOB: &str = "andomi://job";
    pub const PET_DRAG: &str = "pet://drag";
    pub const PET_VISIBILITY: &str = "pet://visibility";
    pub const APP_SETTINGS: &str = "app://settings";
    pub const APP_WORKER: &str = "app://worker";
}

/// Payload of `andomi://job`.
///
/// Order for one job: `accepted`, `started`, `progress`*, then one of
/// `succeeded`, `failed`, `cancelled`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(
    tag = "type",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum JobEvent {
    Accepted {
        api: JobApi,
        ts: String,
        snapshot: Box<JobSnapshot>,
    },
    Started {
        api: JobApi,
        ts: String,
        job_id: JobId,
    },
    Progress {
        api: JobApi,
        ts: String,
        job_id: JobId,
        progress: Progress,
    },
    Succeeded {
        api: JobApi,
        ts: String,
        job_id: JobId,
        outputs: Vec<OutputFile>,
        summary: JobSummary,
        elapsed_ms: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "codegen", ts(optional))]
        partial: Option<JobPartial>,
    },
    Failed {
        api: JobApi,
        ts: String,
        job_id: JobId,
        error: JobError,
    },
    Cancelled {
        api: JobApi,
        ts: String,
        job_id: JobId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum PetDragPhase {
    Enter,
    Over,
    Drop,
    Leave,
}

/// Payload of `pet://drag`. Coordinates are logical pixels from the top left corner of the
/// window's client area, like `Rect`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PetDragEvent {
    pub phase: PetDragPhase,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub paths: Option<Vec<String>>,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum PetVisibilityReason {
    User,
    Presentation,
    Fullscreen,
}

/// Payload of `pet://visibility`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PetVisibilityEvent {
    pub visible: bool,
    pub reason: PetVisibilityReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum WorkerStatus {
    Idle,
    Starting,
    Ready,
    Busy,
    Crashed,
    Stopped,
}

/// Payload of `app://worker`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorkerStatusEvent {
    pub status: WorkerStatus,
}
