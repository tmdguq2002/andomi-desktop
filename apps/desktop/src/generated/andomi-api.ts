// Generated from crates/andomi-api. Do not edit.
// Regenerate: cargo run -p andomi-api --features codegen --bin andomi-api-codegen
/* eslint-disable */

/**
 * Literal `"andomi.job/1"`. Any other version fails to deserialize.
 */
export type JobApi = "andomi.job/1";

/**
 * Canonical ULID: 26 uppercase Crockford base32 characters.
 *
 * The value is validated because it becomes part of temporary file names (§5.5).
 */
export type JobId = string;

/**
 * Helper identifier. Open set: new helpers add values without an API version change.
 */
export type HelperId = string;

export type FileKind = "image" | "pdf" | "hwp" | "hwpx" | "other";

export type InputFile = {
/**
 * Absolute Windows path (drive letter or UNC).
 */
path: string,
/**
 * Display name including the extension.
 */
name: string,
/**
 * Lowercase, with the leading dot: `.jpg`.
 */
ext: string, kind: FileKind, sizeBytes: number, };

/**
 * `"same-as-input"` or `{ "path": "..." }`.
 */
export type OutputDir = "same-as-input" | { "path": string };

export type OnConflict = "rename" | "overwrite" | "fail";

/**
 * `Default` is the documented default: same folder as the input, helper suffix, rename.
 */
export type OutputPolicy = { dir: OutputDir,
/**
 * Omitted: the helper's default suffix.
 */
suffix?: string, onConflict: OnConflict, };

/**
 * `Partial<OutputPolicy>`.
 */
export type OutputPolicyPatch = { dir?: OutputDir, suffix?: string, onConflict?: OnConflict, };

export type JobOrigin = "drop" | "picker" | "rerun" | "agent" | "menu";

export type JobRequest = { api: JobApi, helperId: HelperId,
/**
 * Absolute paths. The merge order is the order of this array and nothing else.
 */
inputs: Array<string>,
/**
 * Validated against the helper's `optionsSchema`.
 */
options: Record<string, unknown>, output?: OutputPolicyPatch, origin: JobOrigin,
/**
 * Lets the core drop duplicate submissions.
 */
clientRequestId?: string,
/**
 * Original job when `origin` is `rerun`.
 */
parentJobId?: JobId, };

export type JobState = "queued" | "running" | "succeeded" | "failed" | "cancelled";

export type Progress = {
/**
 * Machine key: `validate`, `load_model`, `infer`, `postprocess`, `write`, `open_doc`, `pages`, ...
 */
stage: string,
/**
 * Korean sentence for the speech bubble.
 */
message: string,
/**
 * 0 to 100, or `null` when unknown.
 */
percent: number | null, current?: number, total?: number, };

export type OutputRole = "primary" | "extra";

export type OutputFile = { path: string, name: string, kind: FileKind, sizeBytes: number, role: OutputRole, };

/**
 * `number | string`.
 */
export type MetricValue = number | string;

export type JobSummary = {
/**
 * Feature name shown to the user: "배경 지우기".
 */
title: string,
/**
 * "사진 3장 완료", "12쪽 → 3개 파일".
 */
detail: string, metrics?: Record<string, MetricValue>, };

export type ErrorCode = "INPUT_NOT_FOUND" | "INPUT_UNSUPPORTED" | "INPUT_TOO_LARGE" | "INPUT_TOO_MANY" | "INPUT_VIRTUAL_FILE" | "INPUT_ENCRYPTED" | "INPUT_DRM" | "INPUT_CORRUPT" | "OPTION_INVALID" | "OUTPUT_DENIED" | "OUTPUT_EXISTS" | "OUTPUT_DISK_FULL" | "OUTPUT_PATH_TOO_LONG" | "MODEL_MISSING" | "MODEL_LOAD_FAILED" | "OUT_OF_MEMORY" | "DEPENDENCY_MISSING" | "DEPENDENCY_FAILED" | "WORKER_CRASHED" | "TIMEOUT" | "CANCELLED" | "INTERNAL";

export type JobError = { code: ErrorCode,
/**
 * Korean sentence for the user.
 */
message: string, hint?: string,
/**
 * For developers: logs and the details view only.
 */
detail?: string, retryable: boolean,
/**
 * Which input caused the error.
 */
inputPath?: string, };

/**
 * Partial failure of a batch job.
 */
export type JobPartial = { succeeded: number, failed: number, errors: Array<JobError>, };

export type JobSnapshot = { jobId: JobId, helperId: HelperId, state: JobState, request: JobRequest, progress?: Progress, outputs?: Array<OutputFile>, summary?: JobSummary, error?: JobError, partial?: JobPartial,
/**
 * ISO-8601 UTC, like every timestamp in this API.
 */
createdAt: string, startedAt?: string, finishedAt?: string, elapsedMs?: number, };

/**
 * `{}`: request without arguments, or response without data.
 */
export type Empty = Record<string, never>;

/**
 * `{ ok }`
 */
export type OkResponse = { ok: boolean, };

/**
 * `{ jobId }`: response of `jobs_submit`/`jobs_rerun`, request of `jobs_cancel`/`jobs_get`.
 */
export type JobRef = { jobId: JobId, };

/**
 * `{ path }`: request of `shell_reveal`/`clipboard_copy_image`, response of `logs_export`.
 */
export type PathRef = { path: string, };

/**
 * Literal `"*"`.
 */
export type AllHelpers = "*";

/**
 * `HelperId | "*"`.
 */
export type HelperSelector = AllHelpers | HelperId;

export type PreflightRequest = { helperId: HelperSelector, inputs: Array<string>, };

export type PreflightResult = { helperId: HelperId, accepted: boolean,
/**
 * Why the helper does not accept the inputs.
 */
reason?: JobError,
/**
 * Helper-defined, for example `merge` or `split`.
 */
mode?: string,
/**
 * Natural sort order if the helper's `multiMode` is `combine`, otherwise as received.
 */
normalizedInputs?: Array<InputFile>,
/**
 * Show the options UI before submitting.
 */
needsOptions: boolean, defaultOptions: Record<string, unknown>, warnings?: Array<string>, };

export type JobsRerunRequest = { jobId: JobId, options: Record<string, unknown>, output?: OutputPolicyPatch, };

export type JobsListRequest = { limit?: number, };

export type DialogPickFilesRequest = { helperId: HelperId, };

/**
 * Logical pixels. The origin is the top left corner of the window's client area, so
 * `getBoundingClientRect()` values can be used as they are. Width and height are not negative.
 */
export type Rect = { x: number, y: number, width: number, height: number, };

export type PetSetMenuOpenRequest = { open: boolean,
/**
 * Replaces the previous list. Empty when `open` is `false`.
 */
cardRects: Array<Rect>, };

export type AppChannel = "local-test" | "store" | "dev";

export type AppInfo = { version: string, channel: AppChannel, webview2Version: string, workerStatus: WorkerStatus, };

/**
 * Payload of `andomi://job`.
 *
 * Order for one job: `accepted`, `started`, `progress`*, then one of
 * `succeeded`, `failed`, `cancelled`.
 */
export type JobEvent = { "type": "accepted", api: JobApi, ts: string, snapshot: JobSnapshot, } | { "type": "started", api: JobApi, ts: string, jobId: JobId, } | { "type": "progress", api: JobApi, ts: string, jobId: JobId, progress: Progress, } | { "type": "succeeded", api: JobApi, ts: string, jobId: JobId, outputs: Array<OutputFile>, summary: JobSummary, elapsedMs: number, partial?: JobPartial, } | { "type": "failed", api: JobApi, ts: string, jobId: JobId, error: JobError, } | { "type": "cancelled", api: JobApi, ts: string, jobId: JobId, };

export type PetDragPhase = "enter" | "over" | "drop" | "leave";

/**
 * Payload of `pet://drag`. Coordinates are logical pixels from the top left corner of the
 * window's client area, like `Rect`.
 */
export type PetDragEvent = { phase: PetDragPhase, paths?: Array<string>, x: number, y: number, };

export type PetVisibilityReason = "user" | "presentation" | "fullscreen";

/**
 * Payload of `pet://visibility`.
 */
export type PetVisibilityEvent = { visible: boolean, reason: PetVisibilityReason, };

export type WorkerStatus = "idle" | "starting" | "ready" | "busy" | "crashed" | "stopped";

/**
 * Payload of `app://worker`.
 */
export type WorkerStatusEvent = { status: WorkerStatus, };

/**
 * `0.75 | 1 | 1.25 | 1.5`.
 */
export type PetScale = 0.75 | 1 | 1.25 | 1.5;

export type PetPosition = { monitorId: string, x: number, y: number, };

/**
 * `open-chat` is reserved (§10) and not accepted yet.
 */
export type PetClickAction = "open-menu" | "copy-last-result";

export type PetSettings = { scale: PetScale, alwaysOnTop: boolean, hideInPresentation: boolean, position: PetPosition | null, clickAction: PetClickAction, reduceMotion: boolean, };

export type StartupSettings = {
/**
 * Kept in sync with the StartupTask state.
 */
launchAtLogin: boolean, };

export type HelperSettings = { enabled: boolean, suffix?: string, lastOptions?: Record<string, unknown>, };

export type PrivacySettings = {
/**
 * `false`: logs contain a hash and the extension instead of file names.
 */
logFileNames: boolean, };

export type Settings = { schemaVersion: 1, pet: PetSettings, startup: StartupSettings, helpers: Record<HelperId, HelperSettings>, privacy: PrivacySettings,
/**
 * Reserved (§10).
 */
agent?: unknown, };

/**
 * Request of `settings_set`: only the fields to change. Omitted fields keep their value.
 *
 * `null` is accepted only for `position`, `suffix` and `lastOptions`, where it clears the value.
 * `schemaVersion` and `agent` cannot be patched; like unknown fields they have no effect.
 */
export type SettingsPatch = { pet?: PetSettingsPatch, startup?: StartupSettingsPatch,
/**
 * Only the listed helpers change.
 */
helpers?: Record<HelperId, HelperSettingsPatch>, privacy?: PrivacySettingsPatch, };

export type PetSettingsPatch = { scale?: PetScale, alwaysOnTop?: boolean, hideInPresentation?: boolean,
/**
 * Replaced as a whole. `null`: default position.
 */
position?: PetPosition | null, clickAction?: PetClickAction, reduceMotion?: boolean, };

export type StartupSettingsPatch = { launchAtLogin?: boolean, };

export type HelperSettingsPatch = { enabled?: boolean,
/**
 * `null`: back to the helper's default suffix.
 */
suffix?: string | null,
/**
 * Replaced as a whole. `null`: removed.
 */
lastOptions?: Record<string, unknown> | null, };

export type PrivacySettingsPatch = { logFileNames?: boolean, };

export type HelperTier = "P0" | "P1" | "P2";

export type HelperCard = { name: string, feature: string, tagline: string, pose: string, order: number, };

export type HelperAccepts = { kinds: Array<FileKind>, exts: Array<string>, minFiles: number, maxFiles: number, maxFileBytes: number, };

export type MultiMode = "single" | "batch" | "combine";

/**
 * Suggests another helper when the condition matches.
 */
export type HelperRedirect = { whenFilesGte: number, to: HelperId, ask: boolean, };

export type NeedsOptions = "never" | "always" | "ifAmbiguous";

export type HelperOutput = { suffix: string, ext: string, };

export type HelperSpeech = { start: string,
/**
 * Stage key -> speech bubble text.
 */
stages: Record<string, string>, done: string, summaryTemplate: string, };

export type HelperRequires = { models: Array<string>, external: Array<string>, };

/**
 * Automatic tool registration for the agent stage (§10).
 */
export type HelperAgentTool = { name: string, description: string, sideEffects: string, };

/**
 * `helpers/<id>/helper.json`.
 */
export type HelperManifest = { id: HelperId, version: string, tier: HelperTier, card: HelperCard, accepts: HelperAccepts, multiMode: MultiMode, redirect?: HelperRedirect,
/**
 * JSON Schema 2020-12, or a `$ref` to it.
 */
optionsSchema: Record<string, unknown>, uiSchema: Record<string, unknown>, defaultOptions: Record<string, unknown>, needsOptions: NeedsOptions, output: HelperOutput, speech: HelperSpeech, timeoutMs: number, requires: HelperRequires, agentTool?: HelperAgentTool, };

/**
 * Why a helper cannot run on this PC. Subset of `JobError`, as in the §5.5 example.
 */
export type UnavailableReason = { code: ErrorCode, message: string, };

export type HelperAvailability = { available: boolean,
/**
 * Present if and only if `available` is `false`.
 */
reason?: UnavailableReason, };

/**
 * Manifest plus runtime `availability`.
 */
export type HelperDescriptor = { availability: HelperAvailability, id: HelperId, version: string, tier: HelperTier, card: HelperCard, accepts: HelperAccepts, multiMode: MultiMode, redirect?: HelperRedirect,
/**
 * JSON Schema 2020-12, or a `$ref` to it.
 */
optionsSchema: Record<string, unknown>, uiSchema: Record<string, unknown>, defaultOptions: Record<string, unknown>, needsOptions: NeedsOptions, output: HelperOutput, speech: HelperSpeech, timeoutMs: number, requires: HelperRequires, agentTool?: HelperAgentTool, };

/**
 * Literal `"andomi.worker/1"`.
 */
export type WorkerProtocol = "andomi.worker/1";

export type HelloParams = { coreVersion: string, };

/**
 * Output policy after the core resolved the directory.
 */
export type RunOutput = { dir: string,
/**
 * `null`: the helper's default suffix.
 */
suffix: string | null, onConflict: OnConflict, };

export type RunLimits = { timeoutMs: number, maxMemoryMb: number, };

export type RunParams = { jobId: JobId, helperId: HelperId, inputs: Array<InputFile>, options: Record<string, unknown>, output: RunOutput, limits: RunLimits, };

export type CancelParams = { jobId: JobId, };

export type WorkerCall = { "method": "hello", "params": HelloParams } | { "method": "run", "params": RunParams } | { "method": "cancel", "params": CancelParams } | { "method": "ping" } | { "method": "capabilities" } | { "method": "shutdown" };

/**
 * Core -> worker line.
 */
export type WorkerCommand = { v: 1, id?: string, } & ({ "method": "hello", "params": HelloParams } | { "method": "run", "params": RunParams } | { "method": "cancel", "params": CancelParams } | { "method": "ping" } | { "method": "capabilities" } | { "method": "shutdown" });

export type WorkerErrorResponse = { v: 1, id: string, error: JobError, };

/**
 * `result` is `HelloResult`, `RunResult` or `CapabilitiesResult`, depending on the method
 * that was sent with this `id`.
 */
export type WorkerResultResponse = { v: 1, id: string, result: unknown, };

export type ProgressParams = { jobId: JobId, progress: Progress, };

export type WorkerEvent = { "event": "progress", "params": ProgressParams };

export type WorkerEventMessage = { v: 1, } & ({ "event": "progress", "params": ProgressParams });

/**
 * Worker -> core line.
 */
export type WorkerMessage = WorkerErrorResponse | WorkerResultResponse | WorkerEventMessage;

export type HelloResult = { workerVersion: string, protocol: WorkerProtocol, };

export type ProcessorCapability = { helperId: HelperId, version?: string, available: boolean, reason?: UnavailableReason, };

export type ModelCapability = { id: string, sha256: string, loaded: boolean, };

export type RunResult = { outputs: Array<OutputFile>, summary: JobSummary, partial: JobPartial | null, };

export type CapabilitiesResult = { processors: Array<ProcessorCapability>, models: Array<ModelCapability>, };

/** Tauri command name -> request and response. */
export type CommandMap = {
  helpers_list: { request: Empty; response: HelperDescriptor[] };
  jobs_preflight: { request: PreflightRequest; response: PreflightResult[] };
  jobs_submit: { request: JobRequest; response: JobRef };
  jobs_cancel: { request: JobRef; response: OkResponse };
  jobs_rerun: { request: JobsRerunRequest; response: JobRef };
  jobs_get: { request: JobRef; response: JobSnapshot };
  jobs_list: { request: JobsListRequest; response: JobSnapshot[] };
  shell_reveal: { request: PathRef; response: OkResponse };
  dialog_pick_files: { request: DialogPickFilesRequest; response: string[] };
  settings_get: { request: Empty; response: Settings };
  settings_set: { request: SettingsPatch; response: Settings };
  clipboard_copy_image: { request: PathRef; response: OkResponse };
  pet_set_menu_open: { request: PetSetMenuOpenRequest; response: Empty };
  app_info: { request: Empty; response: AppInfo };
  logs_export: { request: Empty; response: PathRef };
};

/** Tauri event name -> payload. */
export type EventMap = {
  "andomi://job": JobEvent;
  "pet://drag": PetDragEvent;
  "pet://visibility": PetVisibilityEvent;
  "app://settings": Settings;
  "app://worker": WorkerStatusEvent;
};
