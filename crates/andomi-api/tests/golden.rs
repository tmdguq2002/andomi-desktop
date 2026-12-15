//! Pins the wire format. `golden/<Type>.json` is an array of examples written by hand from
//! architecture.md §5 and §7.1. Each must survive deserialize -> serialize unchanged, so a
//! renamed field, a changed enum value or an extra `null` fails here.

use andomi_api::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

/// JSON does not distinguish `1` from `1.0`.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| same(a, b)))
        }
        _ => a == b,
    }
}

fn round_trip<T: Serialize + DeserializeOwned>(text: &str) {
    let name = std::any::type_name::<T>();
    let examples: Vec<Value> = serde_json::from_str(text).unwrap();
    assert!(!examples.is_empty());
    for example in examples {
        let typed: T = serde_json::from_value(example.clone())
            .unwrap_or_else(|error| panic!("{name}: {error}\n{example:#}"));
        let written = serde_json::to_value(&typed).unwrap();
        assert!(
            same(&example, &written),
            "{name}\nexpected {example:#}\nwritten  {written:#}"
        );
        // The worker protocol is one message per line.
        assert!(!serde_json::to_string(&typed).unwrap().contains('\n'));
    }
}

macro_rules! golden {
    ($($name:ident: $ty:ident),* $(,)?) => {
        $(#[test]
        fn $name() {
            round_trip::<$ty>(include_str!(concat!("golden/", stringify!($ty), ".json")));
        })*

        #[test]
        fn every_golden_file_is_tested() {
            let tested = [$(concat!(stringify!($ty), ".json")),*];
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
            for entry in std::fs::read_dir(dir).unwrap() {
                let file = entry.unwrap().file_name().into_string().unwrap();
                assert!(tested.contains(&file.as_str()), "{file}");
            }
        }
    };
}

golden! {
    input_file: InputFile,
    output_policy: OutputPolicy,
    job_request: JobRequest,
    progress: Progress,
    output_file: OutputFile,
    job_summary: JobSummary,
    job_error: JobError,
    error_code: ErrorCode,
    job_snapshot: JobSnapshot,
    empty: Empty,
    ok_response: OkResponse,
    job_ref: JobRef,
    path_ref: PathRef,
    preflight_request: PreflightRequest,
    preflight_result: PreflightResult,
    jobs_rerun_request: JobsRerunRequest,
    jobs_list_request: JobsListRequest,
    dialog_pick_files_request: DialogPickFilesRequest,
    pet_set_menu_open_request: PetSetMenuOpenRequest,
    app_info: AppInfo,
    job_event: JobEvent,
    pet_drag_event: PetDragEvent,
    pet_visibility_event: PetVisibilityEvent,
    worker_status_event: WorkerStatusEvent,
    settings: Settings,
    settings_patch: SettingsPatch,
    helper_manifest: HelperManifest,
    helper_descriptor: HelperDescriptor,
    worker_command: WorkerCommand,
    worker_message: WorkerMessage,
    hello_result: HelloResult,
    run_result: RunResult,
    capabilities_result: CapabilitiesResult,
}

const JOB_ID: &str = "01JF8Z0M3N4P5Q6R7S8T9V0W1X";

fn parses<T: DeserializeOwned>(value: Value) -> bool {
    serde_json::from_value::<T>(value).is_ok()
}

#[test]
fn protocol_constants_match_the_literals() {
    assert_eq!(json!(JobApi::V1), json!(JOB_API));
    assert_eq!(json!(WorkerProtocol::V1), json!(WORKER_PROTOCOL));
}

#[test]
fn unknown_fields_are_ignored() {
    assert!(parses::<JobRef>(json!({ "jobId": JOB_ID, "new": 1 })));
    assert!(parses::<JobEvent>(
        json!({ "api": JOB_API, "type": "started", "ts": "t", "jobId": JOB_ID, "new": 1 })
    ));
    assert!(parses::<WorkerCommand>(
        json!({ "v": 1, "id": "m1", "method": "ping", "new": 1 })
    ));
    assert!(parses::<WorkerMessage>(json!({
        "v": 1, "new": 1, "event": "progress",
        "params": { "jobId": JOB_ID, "progress": { "stage": "a", "message": "b", "percent": null } },
    })));
}

#[test]
fn other_versions_and_values_are_rejected() {
    assert!(!parses::<JobApi>(json!("andomi.job/2")));
    assert!(!parses::<WorkerCommand>(
        json!({ "v": 2, "method": "ping" })
    ));
    assert!(!parses::<PetScale>(json!(2)));
    assert!(!parses::<PetClickAction>(json!("open-chat")));
    assert!(!parses::<ErrorCode>(json!("input_drm")));
}

#[test]
fn job_id_must_be_a_canonical_ulid() {
    assert!(parses::<JobId>(json!(JOB_ID)));
    for id in [
        "",
        "01JF",
        "01jf8z0m3n4p5q6r7s8t9v0w1x",
        "81JF8Z0M3N4P5Q6R7S8T9V0W1X",
        "01JF8Z0M3N4P5Q6R7S8T9V0W1U",
        "..\\..\\..\\..\\..\\..\\..\\..\\ab",
    ] {
        assert!(!parses::<JobId>(json!(id)), "{id:?}");
    }
}

#[test]
fn worker_messages_are_told_apart() {
    let examples: Vec<WorkerMessage> =
        serde_json::from_str(include_str!("golden/WorkerMessage.json")).unwrap();
    assert!(matches!(
        examples.as_slice(),
        [
            WorkerMessage::Result(_),
            WorkerMessage::Event(_),
            WorkerMessage::Result(_),
            WorkerMessage::Error(_),
        ]
    ));
}

#[test]
fn all_helpers_selector() {
    let selector: HelperSelector = serde_json::from_value(json!("*")).unwrap();
    assert_eq!(selector, HelperSelector::All(AllHelpers::All));
}

#[test]
fn output_policy_defaults() {
    let patch: OutputPolicyPatch = serde_json::from_value(json!({})).unwrap();
    assert_eq!(
        json!(patch.into_policy()),
        json!({ "dir": "same-as-input", "onConflict": "rename" })
    );
}
