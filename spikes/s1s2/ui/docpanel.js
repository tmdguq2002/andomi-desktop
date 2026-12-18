"use strict";

// 안도미 공문서 도우미 팔레트 (OFC-04). Contract: docs/docs-helper.md §8.
// Document content (markdown, fields, previews, responses) lives only in the
// DOM and in local variables: no web storage, no logging, rendered as text.
const $ = id => document.getElementById(id);
let clearSubscribed = false;
const invoke = (name, args) => {
  if (!clearSubscribed && name !== "docs_close") return Promise.reject("locked");
  return window.__TAURI__.core.invoke(name, args);
};
const listen = (name, fn) => window.__TAURI__.event.listen(name, fn,
  {target: {kind: "WebviewWindow", label: "docpanel"}});

const DESTINATION = "api.exaone.ai · k-exaone (LG AI연구원)";
const MD_LIMIT = 20000;
const errors = {
  hwp_not_installed: "이 PC에 한글이 있어야 해요. 한글을 설치한 뒤 [다시 연결]을 눌러 주세요.",
  hwp_not_running: "한글에서 문서를 연 뒤 [다시 연결]을 눌러 주세요.",
  hwp_busy: "한글 창의 대화상자를 닫거나 진행 중인 작업이 끝난 뒤 다시 눌러 주세요.",
  hwp_readonly: "편집할 수 없는 문서예요(읽기 전용 또는 배포용 문서).",
  hwp_unresponsive: "한글이 응답하지 않아요. 한글에서 결과를 확인하고 필요하면 Ctrl+Z로 되돌려 주세요.",
  hwp_failed: "일부만 바뀌었을 수 있어요. 한글에서 결과를 확인하고 필요하면 Ctrl+Z로 되돌려 주세요.",
  security_denied: "로고 파일 접근이 허용되지 않아 로고 없이 넣었어요.",
  duplicate_title: "같은 제목이 있어요. 한글 문서를 확인해 주세요.",
  no_selection: "한글에서 범위를 먼저 선택해 주세요.",
  unsupported_selection: "본문이나 표 셀 하나 안에서만 선택해 주세요.",
  too_large: "한 번에 처리하기에 너무 커요. 나눠서 해 주세요.",
  invalid_markdown: "마크다운에 오류가 있어요. 아래 줄 번호와 내용을 확인해 주세요.",
  revert_unavailable: "되돌릴 기록이 없어요. 한글에서 범위를 선택한 뒤 [입력란으로만]을 눌러 입력란으로 복원해 확인해 주세요.",
  preview_expired: "확인 시간이 지났어요. 보낼 내용을 다시 확인해 주세요.",
  invalid_input: "입력한 값과 길이를 확인하세요.",
  cancelled: "보내지 않았어요.",
  busy: "다른 작업을 처리 중이에요. 잠시 후 다시 시도하세요.",
  locked: "요청이 거부됐어요. 공문서 도우미를 닫고 말풍선에서 다시 열어 주세요.",
  invalid_key: "개인 API 키가 없어요. 말풍선 > 설정에서 키를 등록해 주세요.",
  authentication: "EXAONE 인증에 실패했어요. 발급받은 키를 확인하세요.",
  rate_limit: "EXAONE 사용 한도에 도달했어요. 나중에 다시 시도하세요.",
  connection: "EXAONE에 연결할 수 없어요. 네트워크를 확인하세요.",
  invalid_response: "EXAONE 응답을 확인할 수 없어요."
};
const GENERIC = "요청을 처리할 수 없어요. 잠시 후 다시 시도해 주세요.";
// Short labels for the 56px palette; the full text goes to the live region and sheet.
const shortErrors = {
  hwp_busy: "대화상자", hwp_unresponsive: "응답 없음", hwp_failed: "확인 필요", no_selection: "선택 필요",
  unsupported_selection: "선택 확인", too_large: "너무 큼", hwp_readonly: "읽기 전용",
  hwp_not_running: "연결 끊김", hwp_not_installed: "한글 필요"
};
const issueText = {
  control_char: "쓸 수 없는 제어 문자가 있어요",
  title_not_first: "제목(#)은 맨 앞에 한 번만 쓸 수 있어요",
  heading_overflow: "가나다 번호는 14개(하)까지예요",
  table_shape: "표의 열 수가 머리 행보다 많아요",
  table_too_large: "표는 30행 × 10열까지예요",
  cell_too_long: "표 칸 하나는 500자까지예요",
  orgchart_shape: "조직도 형식이 맞지 않아요(최상위 하나, 2칸 들여쓰기)",
  orgchart_too_large: "조직도는 깊이 4, 40칸까지예요",
  too_large: "입력이 너무 커요(20,000자, 400블록까지)",
  level_skip: "항목 수준을 건너뛰었어요",
  indent_rounded: "들여쓰기를 가까운 단계로 맞췄어요",
  empty_table_cell_row: "빈 칸만 있는 표 행이 있어요"
};
const revertWarnings = {
  bold_lost: "굵게 표시는 되돌리지 못했어요.",
  orgchart_table: "조직도는 표로 되돌렸어요.",
  orgchart_as_table: "조직도는 표로 되돌렸어요."
};
const levelNames = {l1: "1단계", l2: "2단계", l3: "3단계", l4: "4단계", note: "주석", ref: "참고"};
const DEFAULT_LEVELS = [
  {id: "l1", symbol: "□", font: "휴먼명조", size: 15}, {id: "l2", symbol: "○", font: "휴먼명조", size: 15},
  {id: "l3", symbol: "−", font: "휴먼명조", size: 15}, {id: "l4", symbol: "·", font: "휴먼명조", size: 15},
  {id: "note", symbol: "*", font: "중고딕", size: 13}, {id: "ref", symbol: "※", font: "중고딕", size: 13}
];
const HWP_CODES = ["hwp_not_installed", "hwp_not_running", "hwp_busy", "hwp_readonly", "hwp_unresponsive"];

let status = {hwp: "not_running", securityModule: "absent", mode: "compact", ai: "none", rules: "default"};
let everConnected = false;
let mode = "compact";
let tab = "md";
let hwpPending = false;     // one document operation at a time
let rulesWarning = false;
let templates = [];
let checked = null;         // {text, ok} of the last finished check
let checkSeq = 0;
let checkTimer;
let aiGen = 0;              // bumps on cancel/clear so late replies are dropped
let aiWaiting = false;
let preparing = false;
let clearGeneration = 0;
let preview = null;         // {id, purpose, expiresAt, opener}
let expiryTimer;
let askResolve = null;
let lastOpener = null;

const codeOf = e => typeof e === "string" ? e : (e && typeof e.code === "string" ? e.code : "unknown");
const message = code => Object.hasOwn(errors, code) ? errors[code] : GENERIC;
const text = (el, value) => { el.textContent = value == null ? "" : String(value); return el; };
const make = (tag, cls, value) => { const el = document.createElement(tag); if (cls) el.className = cls; if (value != null) el.textContent = String(value); return el; };
const isStr = v => typeof v === "string";
const connected = () => status.hwp === "connected";
const readable = () => status.hwp === "connected" || status.hwp === "readonly";
const aiReady = () => status.ai === "saved";

function seoulToday() {
  const p = {};
  for (const {type, value} of new Intl.DateTimeFormat("en-CA", {timeZone: "Asia/Seoul", year: "numeric", month: "2-digit", day: "2-digit"}).formatToParts(new Date())) p[type] = value;
  return p.year + "-" + p.month + "-" + p.day;
}

// ---------- feedback ----------
function notify(msg, error = false, short = "") {
  text($("feedback"), msg);
  $("feedback").classList.toggle("error", error);
  text($("p-live"), msg);
  if (error) document.body.dataset.alert = "1"; else delete document.body.dataset.alert;
  paletteLabel(short);
}
function fail(code, fallbackShort = "오류") {
  notify(message(code), true, shortErrors[code] || fallbackShort);
  if (HWP_CODES.includes(code)) refreshStatus();
}

// ---------- status ----------
function validStatus(s) {
  return s && ["not_installed", "not_running", "connected", "busy", "readonly"].includes(s.hwp);
}
function applyStatus(s) {
  if (!validStatus(s)) return;
  if (s.hwp !== status.hwp) delete document.body.dataset.alert;
  status = {...status, ...s};
  if (status.hwp === "connected" || status.hwp === "busy" || status.hwp === "readonly") everConnected = true;
  renderStatus();
}
function hwpView() {
  if (status.hwp === "not_running" && everConnected) return "lost";
  return status.hwp;
}
function renderStatus() {
  const view = hwpView();
  document.body.dataset.hwp = view;
  const sheetText = {
    not_installed: "이 PC에 한글이 있어야 해요.",
    not_running: "한글에서 문서를 열어 주세요. 연 뒤 [다시 연결]을 누르세요.",
    lost: "한글 연결이 끊겼어요. 쓰려는 한글 창을 한 번 클릭한 뒤 [다시 연결]을 누르세요.",
    connected: "한글" + (isStr(status.version) ? " " + status.version : "") + "에 연결됐어요.",
    busy: "한글에 대화상자가 열려 있어요. 닫은 뒤 다시 눌러 주세요.",
    readonly: "편집할 수 없는 문서예요(읽기 전용 또는 배포용)."
  }[view];
  const short = {not_installed: "한글 필요", not_running: "한글 없음", lost: "연결 끊김", busy: "대화상자", readonly: "읽기 전용", connected: ""}[view];
  text($("hwp-text"), sheetText);
  const showReconnect = view !== "connected";
  $("s-reconnect").hidden = !showReconnect;
  $("p-reconnect").hidden = !showReconnect;
  $("p-state").setAttribute("aria-label", "연결 상태: " + sheetText + " (작업 시트 열기)");
  $("p-state").title = sheetText;
  if (!document.body.dataset.alert) paletteLabel(short);
  $("rules-note").hidden = !(status.rules === "user_invalid" || rulesWarning);
  text($("rules-note"), "서식 파일 오류로 기본값 사용");
  $("ai-key-note").hidden = aiReady();
  renderStateList();
  updateControls();
}
function paletteLabel(short) {
  if (!short) {
    const view = hwpView();
    short = {not_installed: "한글 필요", not_running: "한글 없음", lost: "연결 끊김", busy: "대화상자", readonly: "읽기 전용"}[view] || "";
  }
  text($("p-label"), short);
}
function renderStateList() {
  const rows = [
    ["한글", {not_installed: "설치 안 됨", not_running: "연결 안 됨", lost: "연결 끊김", connected: "연결됨", busy: "대화상자 열림", readonly: "읽기 전용 문서"}[hwpView()]],
    ["버전", isStr(status.version) ? status.version : "-"],
    ["보안 모듈", status.securityModule === "registered" ? "등록됨" : "없음"],
    ["서식 규칙", {default: "기본값", user: "사용자 파일", user_invalid: "사용자 파일 오류 · 기본값 사용"}[status.rules] || "기본값"],
    ["AI 키", aiReady() ? "이 PC에 저장됨" : "없음"]
  ];
  const dl = $("state-list");
  dl.replaceChildren();
  for (const [k, v] of rows) dl.append(make("dt", "", k), make("dd", "", v));
}
async function refreshStatus() {
  try { applyStatus(await invoke("docs_status")); } catch { /* keep the last known state */ }
}
async function reconnect() {
  if (hwpPending) return;
  hwpPending = true; updateControls();
  notify("한글에 연결하고 있어요.");
  try {
    const s = await invoke("docs_reconnect");
    applyStatus(s);
    notify(connected() ? "한글에 연결했어요." : $("hwp-text").textContent, !connected());
  } catch (e) {
    const code = codeOf(e);
    if (code === "hwp_not_installed") applyStatus({...status, hwp: "not_installed"});
    if (code === "hwp_not_running") applyStatus({...status, hwp: "not_running"});
    notify(code === "hwp_not_running" && everConnected
      ? "연결할 한글 창을 찾지 못했어요. 쓰려는 한글 창을 한 번 클릭한 뒤 [다시 연결]을 누르세요."
      : message(code), true, shortErrors[code]);
  } finally {
    hwpPending = false; updateControls();
  }
}

// ---------- controls ----------
function updateControls() {
  const edit = connected() && !hwpPending;
  for (const b of document.querySelectorAll(".bullets button")) b.disabled = !edit;
  $("cover-insert").disabled = !edit;
  $("md-import").disabled = !readable() || hwpPending;
  $("md-revert-doc").disabled = !edit;
  $("md-revert-text").disabled = !readable() || hwpPending;
  $("s-reconnect").disabled = $("p-reconnect").disabled = hwpPending;
  const md = $("md-text").value;
  $("md-check").disabled = !md.trim();
  $("md-apply").disabled = !edit || !checked || !checked.ok || checked.text !== md || !md.trim();
  const ai = aiReady() && !aiWaiting && !preview && !preparing;
  $("ai-preview").disabled = !ai || !templates.some(t => t.id !== "cover-title");
  $("ai-template").disabled = !aiReady();
  $("ai-selection").disabled = !aiReady() || !readable();
  if ($("ai-selection").disabled) $("ai-selection").checked = false;
  $("cover-ai").disabled = !ai || !templates.some(t => t.id === "cover-title");
  for (const el of $("ai-fields").querySelectorAll("input,textarea")) el.disabled = !aiReady();
}

// ---------- mode & tabs ----------
for (const grip of document.querySelectorAll("[data-doc-drag]")) {
  grip.addEventListener("mousedown", e => {
    if (e.button !== 0 || e.target.closest("button")) return;
    e.preventDefault();
    invoke("docs_layout", {mode, drag: true}).catch(e => fail(codeOf(e)));
  });
}
async function setMode(next, opener) {
  if (next === "expanded" && opener) lastOpener = opener;
  try {
    const r = await invoke("docs_layout", {mode: next});
    if (r && isStr(r.side)) document.body.dataset.side = r.side;
  } catch (e) { fail(codeOf(e)); return; }
  mode = next;
  document.body.dataset.mode = next;
  status.mode = next;
  if (next === "compact") {
    (lastOpener && document.contains(lastOpener) ? lastOpener : $("p-state")).focus();
  }
}
function selectTab(name, focus = false) {
  tab = name;
  for (const t of document.querySelectorAll("[role=tab]")) {
    const on = t.getAttribute("aria-controls") === name;
    t.setAttribute("aria-selected", String(on));
    t.tabIndex = on || (name === "state" && t.id === "tab-cover") ? 0 : -1;
    if (on && focus) t.focus();
  }
  for (const id of ["cover", "md", "ai", "state"]) $(id).hidden = id !== name;
}
async function openSheet(section, opener) {
  selectTab(section);
  await setMode("expanded", opener);
  if (mode !== "expanded") return;
  const tabEl = document.querySelector(`[role=tab][aria-controls=${section}]`);
  (tabEl || $("s-compact")).focus();
}
document.querySelector("[role=tablist]").addEventListener("keydown", e => {
  const tabs = [...document.querySelectorAll("[role=tab]")];
  let i = tabs.indexOf(document.activeElement);
  if (i < 0) return;
  if (e.key === "ArrowRight") i = (i + 1) % tabs.length;
  else if (e.key === "ArrowLeft") i = (i + tabs.length - 1) % tabs.length;
  else if (e.key === "Home") i = 0;
  else if (e.key === "End") i = tabs.length - 1;
  else return;
  e.preventDefault();
  selectTab(tabs[i].getAttribute("aria-controls"), true);
});
for (const t of document.querySelectorAll("[role=tab]")) t.onclick = () => selectTab(t.getAttribute("aria-controls"));
for (const b of document.querySelectorAll("[data-open]")) b.onclick = () => openSheet(b.dataset.open, b);
$("s-compact").onclick = () => setMode("compact");
$("p-reconnect").onclick = $("s-reconnect").onclick = reconnect;

async function closePanel() {
  if (preview || aiWaiting || preparing) {
    aiGen++;
    try { await invoke("docs_ai_cancel"); } catch { /* closing anyway */ }
  }
  try { await invoke("docs_close"); } catch (e) { notify(message(codeOf(e)), true); }
}
$("p-close").onclick = $("s-close").onclick = closePanel;
document.addEventListener("keydown", e => {
  if (e.key !== "Escape" || e.isComposing || $("confirm").open || $("ask").open) return;
  if (mode === "expanded") { e.preventDefault(); setMode("compact"); }
});

// ---------- generic yes/no ----------
function ask(title, body, yes) {
  text($("ask-title"), title);
  text($("ask-text"), body);
  text($("ask-yes"), yes);
  $("ask").showModal();
  $("ask-no").focus();
  return new Promise(resolve => { askResolve = resolve; });
}
function settleAsk(value) {
  if ($("ask").open) $("ask").close();
  const r = askResolve; askResolve = null;
  if (r) r(value);
}
$("ask-no").onclick = () => settleAsk(false);
$("ask-yes").onclick = () => settleAsk(true);
$("ask").addEventListener("cancel", e => { e.preventDefault(); settleAsk(false); });

// ---------- document operations ----------
async function hwpOp(fn) {
  if (hwpPending) return;
  hwpPending = true; updateControls();
  try { await fn(); }
  catch (e) { fail(codeOf(e)); }
  finally { hwpPending = false; updateControls(); }
}

function renderBullets(levels) {
  for (const box of [$("p-bullets"), $("s-bullets")]) {
    box.replaceChildren();
    for (const l of levels) {
      const name = levelNames[l.id] || l.id;
      const b = make("button", "", l.symbol);
      b.type = "button";
      b.dataset.level = l.id;
      const tip = name + " " + l.symbol + " (" + l.font + " " + l.size + "pt)";
      b.title = tip;
      b.setAttribute("aria-label", "글머리 " + tip);
      box.append(b);
    }
    const none = make("button", "none", "지움");
    none.type = "button";
    none.dataset.level = "none";
    none.title = "글머리 기호와 들여쓰기 지우기";
    none.setAttribute("aria-label", "글머리 기호와 들여쓰기 지우기");
    box.append(none);
  }
  updateControls();
}
function validLevels(list) {
  return Array.isArray(list) && list.length > 0 && list.every(l => l && isStr(l.id) && isStr(l.symbol) && isStr(l.font) && typeof l.size === "number");
}
function onBullet(e) {
  const b = e.target.closest("button[data-level]");
  if (!b || b.disabled) return;
  const level = b.dataset.level;
  hwpOp(async () => {
    const r = await invoke("docs_bullet", {level});
    if (!r || typeof r.paragraphs !== "number") throw "invalid_response";
    notify(level === "none" ? `문단 ${r.paragraphs}개의 기호를 지웠어요.` : `문단 ${r.paragraphs}개에 ${b.textContent} 기호를 적용했어요.`, false, "✓ " + r.paragraphs + "문단");
  });
}
$("p-bullets").addEventListener("click", onBullet);
$("s-bullets").addEventListener("click", onBullet);

// ---------- cover ----------
$("cover-form").addEventListener("submit", e => {
  e.preventDefault();
  const title = $("cover-title").value.trim();
  const subtitle = $("cover-subtitle").value.trim();
  const org = $("cover-org").value.trim();
  const date = $("cover-date").value;
  const logo = $("cover-logo").checked;
  if (!title || [...title].length > 100) { notify("표지 제목을 1~100자로 입력해 주세요.", true); $("cover-title").focus(); return; }
  if ([...subtitle].length > 100 || [...org].length > 100) { notify(message("invalid_input"), true); return; }
  if (!/^\d{4}-\d\d-\d\d$/.test(date)) { notify("날짜를 확인해 주세요.", true); $("cover-date").focus(); return; }
  const args = {title, date, logo};
  if (subtitle) args.subtitle = subtitle;
  if (org) args.org = org;
  if (logo) notify("한글 창에 '접근 허용' 창이 뜨면 [허용]을 눌러 주세요.");
  hwpOp(async () => {
    const generation = clearGeneration;
    let r;
    try {
      r = await invoke("docs_cover", args);
    } catch (error) {
      if (generation !== clearGeneration) return;
      if (codeOf(error) !== "duplicate_title") throw error;
      if (!await ask("표지가 이미 있는 것 같아요", "첫 문단에 같은 제목이 있어요. 그래도 넣을까요?", "표지 넣기")) {
        if (generation === clearGeneration) notify("표지를 넣지 않았어요.");
        return;
      }
      if (generation !== clearGeneration) return;
      r = await invoke("docs_cover", {...args, confirmed: true});
    }
    if (!r || !["inserted", "skipped", "denied"].includes(r.logo)) throw "invalid_response";
    if (r.logo === "denied") notify("표지를 넣었어요. " + errors.security_denied, true, "로고 없음");
    else if (r.logo === "skipped" && logo) notify("표지를 넣었어요. 로고 파일이 없어 로고는 빼고 넣었어요(로고 파일을 넣으면 쓸 수 있어요).");
    else notify(r.logo === "inserted" ? "표지를 넣었어요(로고 포함)." : "표지를 넣었어요.");
  });
});
$("cover-ai").onclick = async () => {
  const title = $("cover-title").value.trim();
  if (!title) { notify("먼저 표지 제목을 입력해 주세요.", true); $("cover-title").focus(); return; }
  const t = templates.find(x => x.id === "cover-title");
  if (!t) { notify(GENERIC, true); return; }
  const key = (t.fields.find(f => f.id === "title") || t.fields[0] || {id: "title"}).id;
  await requestPreview({templateId: "cover-title", fields: {[key]: title}, includeSelection: false}, "cover", $("cover-ai"));
};
function showCandidates(list) {
  const ul = $("candidates");
  ul.replaceChildren();
  for (const c of list) {
    const title = isStr(c) ? c : (c && isStr(c.title) ? c.title : null);
    if (!title) continue;
    const subtitle = c && isStr(c.subtitle) ? c.subtitle : null;
    const li = document.createElement("li");
    const b = make("button", "", subtitle ? title + "\n" + subtitle : title);
    b.type = "button";
    b.onclick = () => {
      $("cover-title").value = [...title].slice(0, 100).join("");
      if (subtitle) $("cover-subtitle").value = [...subtitle].slice(0, 100).join("");
      ul.hidden = true; ul.replaceChildren();
      notify("후보를 입력란에 채웠어요. 확인한 뒤 [표지 넣기]를 누르세요.");
      $("cover-title").focus();
    };
    li.append(b);
    ul.append(li);
  }
  ul.hidden = !ul.childElementCount;
  if (ul.hidden) throw "invalid_response";
  ul.querySelector("button").focus();
}

// ---------- markdown ----------
function mdChanged() {
  const n = [...$("md-text").value].length;
  text($("md-count"), n.toLocaleString("ko-KR") + " / " + MD_LIMIT.toLocaleString("ko-KR") + "자");
  clearTimeout(checkTimer);
  if ($("md-text").value.trim()) checkTimer = setTimeout(runCheck, 500);
  else { checked = null; checkSeq++; renderIssues(null); }
  updateControls();
}
$("md-text").addEventListener("input", mdChanged);
function renderIssues(result, error) {
  const ul = $("md-issues");
  ul.replaceChildren();
  if (error) { text($("md-summary"), message(error)); return; }
  if (!result) { text($("md-summary"), ""); return; }
  const issues = result.issues.slice().sort((a, b) => a.line - b.line);
  // Errors first, at most three rows: the panel never scrolls.
  const shown = issues.filter(i => i.severity === "error").concat(issues.filter(i => i.severity !== "error")).slice(0, 3)
    .sort((a, b) => a.line - b.line);
  for (const i of shown) {
    const li = make("li", i.severity === "error" ? "error" : "warning");
    li.append(make("span", "line", i.line + "줄"),
      make("span", "", (i.severity === "error" ? "오류: " : "경고: ") + (issueText[i.code] || "확인이 필요한 부분이 있어요 (" + i.code + ")")));
    ul.append(li);
  }
  if (issues.length > shown.length) ul.append(make("li", "more", `외 ${issues.length - shown.length}개는 위 항목을 고친 뒤 다시 검사하면 보여요.`));
  const errs = issues.filter(i => i.severity === "error").length;
  const s = result.stats || {};
  const num = k => typeof s[k] === "number" ? s[k] : 0;
  const stats = `항목 ${num("headings")} · 글머리 ${num("bullets")} · 표 ${num("tables")} · 조직도 ${num("orgcharts")} · 본문 ${num("paragraphs")}`;
  text($("md-summary"), (errs ? `오류 ${errs}개를 고쳐야 적용할 수 있어요. ` : result.ok ? "검사 통과. " : "")
    + (issues.length - errs ? `경고 ${issues.length - errs}개. ` : "") + stats);
}
function validCheck(r) {
  return r && typeof r.ok === "boolean" && Array.isArray(r.issues)
    && r.issues.every(i => i && Number.isInteger(i.line) && isStr(i.code) && ["error", "warning"].includes(i.severity));
}
function acceptCheck(src, r) {
  if (!validCheck(r)) throw "invalid_response";
  const ok = r.ok && !r.issues.some(i => i.severity === "error");
  checked = {text: src, ok};
  renderIssues(r);
  updateControls();
  return ok;
}
async function runCheck() {
  clearTimeout(checkTimer);
  const src = $("md-text").value;
  if (!src.trim()) return false;
  const seq = ++checkSeq;
  try {
    const r = await invoke("docs_md_check", {markdown: src});
    if (seq !== checkSeq || src !== $("md-text").value) return false;
    return acceptCheck(src, r);
  } catch (e) {
    if (seq !== checkSeq) return false;
    checked = {text: src, ok: false};
    renderIssues(null, codeOf(e));
    updateControls();
    return false;
  }
}
$("md-check").onclick = async () => { if (await runCheck()) notify("검사를 통과했어요."); };
async function fillEditor(markdown, note) {
  if ($("md-text").value.trim() && $("md-text").value !== markdown
      && !await ask("입력란을 바꿀까요?", "지금 입력란에 있는 내용은 지워져요.", "바꾸기")) return false;
  $("md-text").value = markdown;
  mdChanged();
  await runCheck();
  if (note) notify(note);
  return true;
}
$("md-import").onclick = () => hwpOp(async () => {
  const generation = clearGeneration;
  const r = await invoke("docs_md_import");
  if (generation !== clearGeneration) return;
  if (!r || !isStr(r.markdown)) throw "invalid_response";
  await fillEditor(r.markdown, "선택한 내용을 가져왔어요.");
});
$("md-apply").onclick = async () => {
  const src = $("md-text").value;
  const target = document.querySelector("input[name=target]:checked").value;
  if (!checked || checked.text !== src || !checked.ok) return;
  if (target === "selection" && !await ask("선택한 내용을 바꿉니다", "한글에서 선택한 범위를 지우고 그 자리에 넣어요.", "바꾸기")) return;
  hwpOp(async () => {
    try {
      const r = await invoke("docs_md_apply", {markdown: src, target});
      if (!r || typeof r.paragraphs !== "number") throw "invalid_response";
      const fallback = Array.isArray(r.warnings) && r.warnings.includes("orgchart_fallback");
      const note = fallback ? "조직도는 수준과 이름을 담은 표로 넣었어요. " : "";
      notify(note + `문단 ${r.paragraphs}개${r.tables ? `, 표 ${r.tables}개` : ""}를 넣었어요. 되돌리려면 [문서에 되돌리기]를 누르세요.`);
    } catch (e) {
      if (codeOf(e) === "invalid_markdown") { checked = null; runCheck(); }
      throw e;
    }
  });
};
function revertNote(r) {
  const parts = [];
  if (!r.exact) parts.push("표기 방식이 조금 달라질 수 있어요.");
  for (const w of Array.isArray(r.warnings) ? r.warnings : []) {
    const code = isStr(w) ? w : (w && isStr(w.code) ? w.code : "");
    parts.push(revertWarnings[code] || "확인할 점이 있어요 (" + code + ").");
  }
  return parts.join(" ");
}
async function revert(write) {
  if (write && !await ask("문서에 되돌릴까요?", "변환한 범위를 지우고 마크다운 원문을 본문으로 넣어요.", "되돌리기")) return;
  hwpOp(async () => {
    const generation = clearGeneration;
    const r = await invoke("docs_md_revert", {write});
    if (generation !== clearGeneration) return;
    if (!r || !isStr(r.markdown) || typeof r.exact !== "boolean") throw "invalid_response";
    const note = revertNote(r);
    if (write) notify("문서를 마크다운 원문으로 되돌렸어요. " + note, !r.exact);
    else if (await fillEditor(r.markdown)) notify("마크다운을 입력란에 채웠어요. 문서는 그대로예요. " + note, !r.exact);
  });
}
$("md-revert-doc").onclick = () => revert(true);
$("md-revert-text").onclick = () => revert(false);

// ---------- AI templates ----------
function validTemplates(list) {
  return Array.isArray(list) && list.every(t => t && isStr(t.id) && isStr(t.title) && Array.isArray(t.fields)
    && t.fields.every(f => f && isStr(f.id) && isStr(f.label) && ["line", "text"].includes(f.kind)));
}
function renderTemplateOptions() {
  const sel = $("ai-template");
  sel.replaceChildren();
  for (const t of templates) if (t.id !== "cover-title") {
    const o = make("option", "", t.title); o.value = t.id; sel.append(o);
  }
  renderFields();
}
function currentTemplate() { return templates.find(t => t.id === $("ai-template").value); }
function renderFields() {
  const box = $("ai-fields");
  box.replaceChildren();
  const t = currentTemplate();
  if (!t) return updateControls();
  t.fields.forEach((f, i) => {
    const id = "ai-f-" + i;
    const label = make("label", "", f.label + " ");
    label.htmlFor = id;
    label.append(make("small", "", (f.required ? "필수" : "선택") + (f.max ? ", " + f.max + "자" : "")));
    const input = document.createElement(f.kind === "text" ? "textarea" : "input");
    input.id = id;
    input.dataset.field = f.id;
    input.spellcheck = false;
    if (f.kind === "text") input.rows = 2;
    if (Number.isInteger(f.max) && f.max > 0) input.maxLength = f.max;
    if (f.required) input.setAttribute("aria-required", "true");
    box.append(label, input);
  });
  updateControls();
}
$("ai-template").addEventListener("change", renderFields);
$("ai-form").addEventListener("submit", async e => {
  e.preventDefault();
  const t = currentTemplate();
  if (!t) return;
  const fields = {};
  for (const [i, f] of t.fields.entries()) {
    const el = $("ai-f-" + i);
    const v = el.value.trim();
    if (f.required && !v) { notify(f.label + "을(를) 입력해 주세요.", true); el.focus(); return; }
    if (f.max && [...v].length > f.max) { notify(f.label + "은(는) " + f.max + "자까지예요.", true); el.focus(); return; }
    fields[f.id] = v;
  }
  await requestPreview({templateId: t.id, fields, includeSelection: $("ai-selection").checked}, "template", $("ai-preview"));
});

async function requestPreview(args, purpose, opener) {
  if (!aiReady()) { notify(errors.invalid_key, true); return; }
  if (preview || aiWaiting || preparing) return;
  const gen = aiGen;
  preparing = true;
  updateControls();
  notify("보낼 내용을 준비하고 있어요.");
  try {
    const r = await invoke("docs_ai_preview", args);
    if (gen !== aiGen) return;
    if (!r || !isStr(r.previewId) || !isStr(r.message)) throw "invalid_response";
    openConfirm(r, purpose, opener);
  } catch (e) {
    if (gen !== aiGen) return;
    const code = codeOf(e);
    notify(code === "invalid_input" ? "필수 항목과 글자 수를 확인해 주세요." : message(code), true);
    if (HWP_CODES.includes(code)) refreshStatus();
  } finally {
    if (gen === aiGen) { preparing = false; updateControls(); }
  }
}

function openConfirm(r, purpose, opener) {
  const secs = Number.isFinite(r.expiresInSec) && r.expiresInSec > 0 ? r.expiresInSec : 120;
  preview = {id: r.previewId, purpose, opener, expiresAt: Date.now() + secs * 1000};
  text($("confirm-dest"), isStr(r.destination) && r.destination ? r.destination : DESTINATION);
  text($("confirm-message"), r.message);
  $("confirm-message").scrollTop = 0;
  const chars = Number.isFinite(r.chars) ? r.chars : [...r.message].length;
  text($("confirm-chars"), chars.toLocaleString("ko-KR") + (Number.isFinite(r.limit) ? " / " + r.limit.toLocaleString("ko-KR") : "") + "자");
  $("confirm-selection").hidden = r.includesSelection !== true;
  $("confirm-replace").hidden = purpose === "cover" || !$("md-text").value.trim();
  $("confirm-send").disabled = false;
  tickExpiry();
  clearInterval(expiryTimer);
  expiryTimer = setInterval(tickExpiry, 1000);
  updateControls();
  $("confirm").showModal();
  $("confirm-cancel").focus();
  notify("");
}
function tickExpiry() {
  if (!preview) return;
  const left = Math.max(0, Math.ceil((preview.expiresAt - Date.now()) / 1000));
  const el = $("confirm-expiry");
  el.classList.toggle("expired", left === 0);
  if (left === 0) {
    clearInterval(expiryTimer);
    $("confirm-send").disabled = true;
    text(el, "확인 시간이 지났어요. 취소하고 다시 미리 보세요.");
  } else text(el, "남은 시간 " + Math.floor(left / 60) + ":" + String(left % 60).padStart(2, "0"));
}
function closeConfirm() {
  clearInterval(expiryTimer);
  if ($("confirm").open) $("confirm").close();
  text($("confirm-message"), "");
  const opener = preview && preview.opener;
  preview = null;
  updateControls();
  return opener;
}
async function cancelConfirm() {
  if (!preview) { closeConfirm(); return; }
  const opener = closeConfirm();
  notify(errors.cancelled);
  if (opener && !opener.disabled) opener.focus();
  try { await invoke("docs_ai_cancel"); } catch { /* the preview expires on its own */ }
}
$("confirm-cancel").onclick = cancelConfirm;
$("confirm").addEventListener("cancel", e => { e.preventDefault(); cancelConfirm(); });
$("confirm-send").onclick = async () => {
  if (!preview || !preview.id || $("confirm-send").disabled) return;
  const {id, purpose, opener} = preview;
  const previousDraft = $("md-text").value;
  preview.id = null;                    // a preview is sent at most once
  $("confirm-send").disabled = true;
  closeConfirm();
  const gen = ++aiGen;
  aiWaiting = true;
  $("ai-pending").hidden = false;
  updateControls();
  $("ai-abort").focus();
  try {
    const r = await invoke("docs_ai_send", {previewId: id, confirmed: true});
    if (gen !== aiGen) return;
    if (purpose === "cover") {
      if (!r || !Array.isArray(r.candidates)) throw "invalid_response";
      selectTab("cover");
      notify("제목 후보를 받았어요. 하나를 고르면 입력란에 채워요.");
      showCandidates(r.candidates);
    } else {
      if (!r || !isStr(r.markdown)) throw "invalid_response";
      if ($("md-text").value !== previousDraft && $("md-text").value.trim()) {
        if (askResolve || !await ask("응답으로 바꿀까요?", "답변을 기다리는 동안 편집한 마크다운 내용이 지워져요.", "바꾸기")) return;
        if (gen !== aiGen) return;
      }
      selectTab("md");
      $("md-text").value = r.markdown;            // review first: never applied automatically
      mdChanged();
      if (validCheck(r.check)) acceptCheck(r.markdown, r.check); else await runCheck();
      notify("응답을 마크다운 입력란에 넣었어요. 검토하고 고친 뒤 [문서에 적용]을 누르세요.");
      $("md-text").focus();
    }
  } catch (e) {
    if (gen !== aiGen) return;
    notify(message(codeOf(e)), true);
    if (opener && !opener.disabled) opener.focus();
  } finally {
    if (gen === aiGen) { aiWaiting = false; $("ai-pending").hidden = true; updateControls(); }
  }
};
$("ai-abort").onclick = async () => {
  aiGen++;
  aiWaiting = false;
  $("ai-pending").hidden = true;
  updateControls();
  notify("응답을 기다리지 않아요. 이미 보낸 요청은 되돌릴 수 없어요.");
  $("ai-preview").focus();
  try { await invoke("docs_ai_cancel"); } catch { /* ignore */ }
};

// ---------- clear (docs://cleared) ----------
function clearAll() {
  clearGeneration++;
  preparing = false;
  aiGen++;
  checkSeq++;
  clearTimeout(checkTimer);
  aiWaiting = false;
  $("ai-pending").hidden = true;
  closeConfirm();
  settleAsk(false);
  $("md-text").value = "";
  checked = null;
  renderIssues(null);
  text($("md-count"), "");
  for (const id of ["cover-title", "cover-subtitle", "cover-org"]) $(id).value = "";
  $("cover-date").value = seoulToday();
  $("candidates").replaceChildren();
  $("candidates").hidden = true;
  for (const el of $("ai-fields").querySelectorAll("input,textarea")) el.value = "";
  $("ai-selection").checked = false;
  notify("보안을 위해 입력한 내용과 AI 미리보기·응답을 지웠어요.");
  mdChanged();
}

// ---------- start ----------
async function start() {
  // Keep actions inaccessible until the session-clear listener is active.
  document.body.inert = true;
  try {
    await listen("docs://cleared", clearAll);
    clearSubscribed = true;
  } catch {
    clearAll();
    notify("잠금 알림을 받을 수 없어 공문서 도우미를 닫아요.", true, "잠금 오류");
    try { await invoke("docs_close"); }
    catch { notify("안도미를 종료하고 다시 열어 주세요.", true, "재시작 필요"); }
    return;
  }
  document.body.inert = false;
  $("cover-date").value = seoulToday();
  renderBullets(DEFAULT_LEVELS);
  mdChanged();
  try {
    await Promise.all([
      listen("docs://status", e => applyStatus(e.payload)),
      listen("docs://layout", e => { if (e.payload && isStr(e.payload.side)) document.body.dataset.side = e.payload.side; })
    ]);
  } catch { /* events unavailable: status still loads on demand */ }
  const [s, rules, tpl] = await Promise.allSettled([invoke("docs_status"), invoke("docs_rules"), invoke("docs_templates")]);
  if (rules.status === "fulfilled" && rules.value?.logoAvailable === false) {
    $("cover-logo").checked = false;
    $("cover-logo").disabled = true;
    text($("cover-logo-note"), "등록된 로고가 없어 표지에 로고를 넣지 않아요.");
  }
  if (rules.status === "fulfilled" && rules.value && validLevels(rules.value.levels)) {
    renderBullets(rules.value.levels);
    rulesWarning = rules.value.warning != null && rules.value.warning !== "";
  }
  if (tpl.status === "fulfilled" && validTemplates(tpl.value)) templates = tpl.value;
  renderTemplateOptions();
  if (s.status === "fulfilled" && validStatus(s.value)) {
    applyStatus(s.value);
    if (s.value.mode === "expanded") { mode = "expanded"; document.body.dataset.mode = "expanded"; }
  } else {
    renderStatus();
    if (s.status === "rejected") notify(message(codeOf(s.reason)), true);
  }
  selectTab(tab);
}
start();
