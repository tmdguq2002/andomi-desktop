//! Helper manifest (architecture.md §7.1) and the `helpers_list` descriptor (§5.3).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::common::{ErrorCode, FileKind, HelperId, JsonObject};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
pub enum HelperTier {
    P0,
    P1,
    P2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperCard {
    pub name: String,
    pub feature: String,
    pub tagline: String,
    pub pose: String,
    pub order: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperAccepts {
    pub kinds: Vec<FileKind>,
    pub exts: Vec<String>,
    pub min_files: u32,
    pub max_files: u32,
    pub max_file_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum MultiMode {
    Single,
    /// One independent run per file.
    Batch,
    /// Several files, one result.
    Combine,
}

/// Suggests another helper when the condition matches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperRedirect {
    pub when_files_gte: u32,
    pub to: HelperId,
    pub ask: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum NeedsOptions {
    Never,
    Always,
    IfAmbiguous,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperOutput {
    pub suffix: String,
    pub ext: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperSpeech {
    pub start: String,
    /// Stage key -> speech bubble text.
    #[cfg_attr(feature = "codegen", ts(type = "Record<string, string>"))]
    pub stages: BTreeMap<String, String>,
    pub done: String,
    pub summary_template: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperRequires {
    pub models: Vec<String>,
    pub external: Vec<String>,
}

/// Automatic tool registration for the agent stage (§10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperAgentTool {
    pub name: String,
    pub description: String,
    pub side_effects: String,
}

/// `helpers/<id>/helper.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperManifest {
    pub id: HelperId,
    pub version: String,
    pub tier: HelperTier,
    pub card: HelperCard,
    pub accepts: HelperAccepts,
    pub multi_mode: MultiMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub redirect: Option<HelperRedirect>,
    /// JSON Schema 2020-12, or a `$ref` to it.
    #[cfg_attr(feature = "codegen", ts(type = "Record<string, unknown>"))]
    pub options_schema: JsonObject,
    #[cfg_attr(feature = "codegen", ts(type = "Record<string, unknown>"))]
    pub ui_schema: JsonObject,
    #[cfg_attr(feature = "codegen", ts(type = "Record<string, unknown>"))]
    pub default_options: JsonObject,
    pub needs_options: NeedsOptions,
    pub output: HelperOutput,
    pub speech: HelperSpeech,
    pub timeout_ms: u64,
    pub requires: HelperRequires,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub agent_tool: Option<HelperAgentTool>,
}

/// Why a helper cannot run on this PC. Subset of `JobError`, as in the §5.5 example.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UnavailableReason {
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperAvailability {
    pub available: bool,
    /// Present if and only if `available` is `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub reason: Option<UnavailableReason>,
}

/// Manifest plus runtime `availability`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(ts_rs::TS, schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HelperDescriptor {
    #[serde(flatten)]
    pub manifest: HelperManifest,
    pub availability: HelperAvailability,
}
