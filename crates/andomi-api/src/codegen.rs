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
        PetSettingsPatch,
        StartupSettingsPatch,
        HelperSettingsPatch,
        PrivacySettingsPatch,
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
    // ts-rs leaves trailing spaces before comments.
    ts.lines()
        .map(|line| line.trim_end().to_owned() + "\n")
        .collect()
}

/// One document with every type under `$defs`; refer to `#/$defs/JobRequest` and so on.
fn json_schema() -> String {
    let mut definitions = Value::Object(collect().schema.take_definitions(true));
    forbid_null_in_optional_properties(&mut definitions);
    let schema = sort_keys(json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "andomi-api",
        "description": "andomi.job/1 and andomi.worker/1. Generated from crates/andomi-api, do not edit.",
        "$defs": definitions,
    }));
    let mut text = serde_json::to_string_pretty(&schema).expect("schema is valid JSON");
    text.push('\n');
    text
}

/// schemars describes an omittable `Option<T>` as `T | null`. The contract is `key?: T`: such
/// keys are left out, never `null`. Fields where `null` has a meaning carry `x-nullable`.
fn forbid_null_in_optional_properties(schema: &mut Value) {
    match schema {
        Value::Object(map) => {
            let required = map.get("required").cloned().unwrap_or_default();
            let is_required = |key: &str| {
                required
                    .as_array()
                    .is_some_and(|keys| keys.iter().any(|k| k == key))
            };
            if let Some(Value::Object(properties)) = map.get_mut("properties") {
                for (key, property) in properties {
                    if !is_required(key) {
                        remove_null(property);
                    }
                }
            }
            map.values_mut()
                .for_each(forbid_null_in_optional_properties);
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(forbid_null_in_optional_properties),
        _ => {}
    }
}

fn remove_null(property: &mut Value) {
    let Value::Object(map) = property else { return };
    if map.remove("x-nullable").is_some() {
        return;
    }
    if let Some(Value::Array(types)) = map.get_mut("type") {
        types.retain(|t| t != "null");
        if let [only] = types.as_slice() {
            let only = only.clone();
            map.insert("type".to_owned(), only);
        }
    }
    if let Some(Value::Array(variants)) = map.get_mut("anyOf") {
        variants.retain(|v| *v != json!({ "type": "null" }));
        if let [Value::Object(only)] = variants.as_slice() {
            let only = only.clone();
            map.remove("anyOf");
            map.extend(only);
        }
    }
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
    fn only_required_properties_are_nullable() {
        let schema: Value = serde_json::from_str(&json_schema()).unwrap();
        let property = |ty: &str, key: &str| schema["$defs"][ty]["properties"][key].clone();
        assert_eq!(property("JobError", "hint")["type"], "string");
        assert_eq!(property("JobSnapshot", "error")["$ref"], "#/$defs/JobError");
        assert_eq!(
            property("Progress", "percent")["type"],
            json!(["integer", "null"])
        );
        assert_eq!(
            property("RunOutput", "suffix")["type"],
            json!(["string", "null"])
        );
        // The three settings that can be cleared.
        let patch = "HelperSettingsPatch";
        assert_eq!(property(patch, "suffix")["type"], json!(["string", "null"]));
        assert_eq!(
            property(patch, "lastOptions")["type"],
            json!(["object", "null"])
        );
        assert_eq!(
            property("PetSettingsPatch", "position")["anyOf"][1],
            json!({ "type": "null" })
        );
        assert_eq!(property(patch, "enabled")["type"], "boolean");
        assert!(!json_schema().contains("x-nullable"));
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
