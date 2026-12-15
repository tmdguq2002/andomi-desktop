//! Generates the JSON Schema and the TypeScript types. See `README.md`.

use std::path::{Path, PathBuf};

use schemars::generate::{SchemaGenerator, SchemaSettings};
use serde_json::{json, Value};
use ts_rs::TS;

use crate::*;

struct Output {
    ts: Vec<String>,
    /// Names of the declared types, and names that the declarations refer to.
    declared: Vec<String>,
    referenced: Vec<String>,
    schema: SchemaGenerator,
}

impl Output {
    fn add<T: TS + schemars::JsonSchema + 'static>(&mut self, cfg: &ts_rs::Config) {
        let docs = T::docs().unwrap_or_default();
        let docs = docs.trim_end();
        let separator = if docs.is_empty() { "" } else { "\n" };
        self.ts
            .push(format!("{docs}{separator}export {}\n", T::decl(cfg)));
        self.declared.push(T::ident(cfg));
        self.referenced
            .extend(T::dependencies(cfg).into_iter().map(|d| d.ts_name));
        self.schema.subschema_for::<T>();
    }
}

fn collect() -> Output {
    let cfg = ts_rs::Config::new().with_large_int("number");
    let mut out = Output {
        ts: Vec::new(),
        declared: Vec::new(),
        referenced: Vec::new(),
        // The schema describes what our side writes; readers are more lenient.
        schema: SchemaSettings::draft2020_12()
            .for_serialize()
            .into_generator(),
    };
    macro_rules! add {
        ($($ty:ty),* $(,)?) => { $(out.add::<$ty>(&cfg);)* };
    }
    // §5.2 common types
    add!(
        JobApi,
        JobId,
        HelperId,
        FileKind,
        InputFile,
        OutputDir,
        OnConflict,
        OutputPolicy,
        OutputPolicyPatch,
        JobOrigin,
        JobRequest,
        JobState,
        Progress,
        OutputRole,
        OutputFile,
        MetricValue,
        JobSummary,
        ErrorCode,
        JobError,
        JobPartial,
        JobSnapshot,
    );
    // §5.3 commands
    add!(
        Empty,
        OkResponse,
        JobRef,
        PathRef,
        AllHelpers,
        HelperSelector,
        PreflightRequest,
        PreflightResult,
        JobsRerunRequest,
        JobsListRequest,
        DialogPickFilesRequest,
        Rect,
        PetSetMenuOpenRequest,
        AppChannel,
        AppInfo,
    );
    // §5.4 events
    add!(
        JobEvent,
        PetDragPhase,
        PetDragEvent,
        PetVisibilityReason,
        PetVisibilityEvent,
        WorkerStatus,
        WorkerStatusEvent,
    );
    // §5.7 settings
    add!(
        PetScale,
        PetPosition,
        PetClickAction,
        PetSettings,
        StartupSettings,
        HelperSettings,
        PrivacySettings,
        Settings,
        SettingsPatch,
    );
    // §7.1 helper manifest
    add!(
        HelperTier,
        HelperCard,
        HelperAccepts,
        MultiMode,
        HelperRedirect,
        NeedsOptions,
        HelperOutput,
        HelperSpeech,
        HelperRequires,
        HelperAgentTool,
        HelperManifest,
        UnavailableReason,
        HelperAvailability,
        HelperDescriptor,
    );
    // §5.5 worker protocol
    add!(
        WorkerProtocol,
        HelloParams,
        RunOutput,
        RunLimits,
        RunParams,
        CancelParams,
        WorkerCall,
        WorkerCommand,
        WorkerErrorResponse,
        WorkerResultResponse,
        ProgressParams,
        WorkerEvent,
        WorkerEventMessage,
        WorkerMessage,
        HelloResult,
        ProcessorCapability,
        ModelCapability,
        RunResult,
        CapabilitiesResult,
    );
    out
}

/// Command name, request type, response type (§5.3).
const COMMANDS: &[(&str, &str, &str)] = &[
    (command_names::HELPERS_LIST, "Empty", "HelperDescriptor[]"),
    (
        command_names::JOBS_PREFLIGHT,
        "PreflightRequest",
        "PreflightResult[]",
    ),
    (command_names::JOBS_SUBMIT, "JobRequest", "JobRef"),
    (command_names::JOBS_CANCEL, "JobRef", "OkResponse"),
    (command_names::JOBS_RERUN, "JobsRerunRequest", "JobRef"),
    (command_names::JOBS_GET, "JobRef", "JobSnapshot"),
    (command_names::JOBS_LIST, "JobsListRequest", "JobSnapshot[]"),
    (command_names::SHELL_REVEAL, "PathRef", "OkResponse"),
    (
        command_names::DIALOG_PICK_FILES,
        "DialogPickFilesRequest",
        "string[]",
    ),
    (command_names::SETTINGS_GET, "Empty", "Settings"),
    (command_names::SETTINGS_SET, "SettingsPatch", "Settings"),
    (command_names::CLIPBOARD_COPY_IMAGE, "PathRef", "OkResponse"),
    (
        command_names::PET_SET_MENU_OPEN,
        "PetSetMenuOpenRequest",
        "Empty",
    ),
    (command_names::APP_INFO, "Empty", "AppInfo"),
    (command_names::LOGS_EXPORT, "Empty", "PathRef"),
];

/// Event name, payload type (§5.4).
const EVENTS: &[(&str, &str)] = &[
    (event_names::JOB, "JobEvent"),
    (event_names::PET_DRAG, "PetDragEvent"),
    (event_names::PET_VISIBILITY, "PetVisibilityEvent"),
    (event_names::APP_SETTINGS, "Settings"),
    (event_names::APP_WORKER, "WorkerStatusEvent"),
];

fn typescript() -> String {
    let mut ts = String::from(
        "// Generated from crates/andomi-api. Do not edit.\n\
         // Regenerate: cargo run -p andomi-api --features codegen --bin andomi-api-codegen\n\
         /* eslint-disable */\n\n",
    );
    ts.push_str(&collect().ts.join("\n"));
    ts.push_str(
        "\n/** Tauri command name -> request and response. */\nexport type CommandMap = {\n",
    );
    for (name, request, response) in COMMANDS {
        ts.push_str(&format!(
            "  {name}: {{ request: {request}; response: {response} }};\n"
        ));
    }
    ts.push_str("};\n\n/** Tauri event name -> payload. */\nexport type EventMap = {\n");
    for (name, payload) in EVENTS {
        ts.push_str(&format!("  \"{name}\": {payload};\n"));
    }
    ts.push_str("};\n");
    ts
}

/// One document with every type under `$defs`; refer to `#/$defs/JobRequest` and so on.
fn json_schema() -> String {
    let mut generator = collect().schema;
    let schema = sort_keys(json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "andomi-api",
        "description": "andomi.job/1 and andomi.worker/1. Generated from crates/andomi-api, do not edit.",
        "$defs": generator.take_definitions(true),
    }));
    let mut text = serde_json::to_string_pretty(&schema).expect("schema is valid JSON");
    text.push('\n');
    text
}

/// Keeps the output stable even if another crate enables `serde_json/preserve_order`.
fn sort_keys(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().map(|(k, v)| (k, sort_keys(v))).collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(entries.into_iter().collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sort_keys).collect()),
        other => other,
    }
}

/// Generated files: path and expected content.
pub fn outputs() -> Vec<(PathBuf, String)> {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    vec![
        (
            crate_dir.join("../../apps/desktop/src/generated/andomi-api.ts"),
            typescript(),
        ),
        (
            crate_dir.join("schema/andomi-api.schema.json"),
            json_schema(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_referenced_type_is_declared() {
        let out = collect();
        for name in &out.referenced {
            assert!(out.declared.contains(name), "{name} is not exported");
        }
    }

    #[test]
    fn every_schema_reference_resolves() {
        fn check(value: &Value, defs: &Value) {
            match value {
                Value::Object(map) => {
                    if let Some(Value::String(reference)) = map.get("$ref") {
                        let name = reference.strip_prefix("#/$defs/").unwrap();
                        assert!(defs.get(name).is_some(), "{name}");
                    }
                    map.values().for_each(|v| check(v, defs));
                }
                Value::Array(items) => items.iter().for_each(|v| check(v, defs)),
                _ => {}
            }
        }
        let schema: Value = serde_json::from_str(&json_schema()).unwrap();
        check(&schema, &schema["$defs"]);
    }
}
