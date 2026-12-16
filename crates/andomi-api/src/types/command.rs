//! Frontend -> core commands (architecture.md §5.3).

use serde::{Deserialize, Serialize};

use super::common::{HelperId, InputFile, JobError, JobId, JsonObject, OutputPolicyPatch};
use super::event::WorkerStatus;

/// Tauri command names.
pub mod command_names {
    pub const HELPERS_LIST: &str = "helpers_list";
    pub const JOBS_PREFLIGHT: &str = "jobs_preflight";
    pub const JOBS_SUBMIT: &str = "jobs_submit";
    pub const JOBS_CANCEL: &str = "jobs_cancel";
    pub const JOBS_RERUN: &str = "jobs_rerun";
    pub const JOBS_GET: &str = "jobs_get";
    pub const JOBS_LIST: &str = "jobs_list";
    pub const SHELL_REVEAL: &str = "shell_reveal";
    pub const DIALOG_PICK_FILES: &str = "dialog_pick_files";
    pub const SETTINGS_GET: &str = "settings_get";
    pub const SETTINGS_SET: &str = "settings_set";
    pub const CLIPBOARD_COPY_IMAGE: &str = "clipboard_copy_image";
    pub const PET_SET_MENU_OPEN: &str = "pet_set_menu_open";
    pub const APP_INFO: &str = "app_info";
    pub const LOGS_EXPORT: &str = "logs_export";
}

/// `{}`: request without arguments, or response without data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[cfg_attr(feature = "codegen", ts(type = "Record<string, never>"))]
pub struct Empty {}

/// `{ ok }`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OkResponse {
    pub ok: bool,
}

/// `{ jobId }`: response of `jobs_submit`/`jobs_rerun`, request of `jobs_cancel`/`jobs_get`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JobRef {
    pub job_id: JobId,
}

/// `{ path }`: request of `shell_reveal`/`clipboard_copy_image`, response of `logs_export`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PathRef {
    pub path: String,
}

/// Literal `"*"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub enum AllHelpers {
    #[serde(rename = "*")]
    All,
}

/// `HelperId | "*"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(untagged)]
pub enum HelperSelector {
    All(AllHelpers),
    One(HelperId),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PreflightRequest {
    pub helper_id: HelperSelector,
    pub inputs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PreflightResult {
    pub helper_id: HelperId,
    pub accepted: bool,
    /// Why the helper does not accept the inputs.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub reason: Option<JobError>,
    /// Helper-defined, for example `merge` or `split`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub mode: Option<String>,
    /// Natural sort order if the helper's `multiMode` is `combine`, otherwise as received.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub normalized_inputs: Option<Vec<InputFile>>,
    /// Show the options UI before submitting.
    pub needs_options: bool,
    #[cfg_attr(feature = "codegen", ts(type = "Record<string, unknown>"))]
    pub default_options: JsonObject,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub warnings: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JobsRerunRequest {
    pub job_id: JobId,
    #[cfg_attr(feature = "codegen", ts(type = "Record<string, unknown>"))]
    pub options: JsonObject,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub output: Option<OutputPolicyPatch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JobsListRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DialogPickFilesRequest {
    pub helper_id: HelperId,
}

/// Logical pixels. The origin is the top left corner of the window's client area, so
/// `getBoundingClientRect()` values can be used as they are. Width and height are not negative.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PetSetMenuOpenRequest {
    pub open: bool,
    /// Replaces the previous list. Empty when `open` is `false`.
    pub card_rects: Vec<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum AppChannel {
    LocalTest,
    Store,
    Dev,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub channel: AppChannel,
    pub webview2_version: String,
    pub worker_status: WorkerStatus,
}
