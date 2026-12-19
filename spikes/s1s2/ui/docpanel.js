"use strict";

// 안도미 공문서 도우미 (docs/design/rhwp-migration.md §7). Contract: docs/docs-helper.md.
// Document content (markdown, fields, previews, responses, file names) lives
// only in the DOM and in local variables: no web storage, no logging,
// rendered as text. Full paths never reach this page.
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
  too_large: "한 번에 처리하기에 너무 커요. 나눠서 해 주세요.",
  invalid_markdown: "마크다운에 오류가 있어요. 아래 줄 번호와 내용을 확인해 주세요.",
  invalid_file: "열 수 없는 파일이에요. 암호나 배포용 문서인지 확인해 주세요.",
  same_file: "원본과 같은 파일에는 저장할 수 없어요. 다른 이름을 골라 주세요.",
  content_loss: "이 문서에는 안도미가 그대로 저장할 수 없는 요소가 있어 저장하지 않았어요. 원본은 그대로예요.",
  save_failed: "저장하지 못했어요. 다른 폴더나 이름으로 다시 시도해 주세요.",
  no_file: "먼저 [파일 열기…]로 파일을 골라 주세요.",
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

let status = {ai: "none", rules: "default", file: null};
let tab = "md";
let saving = false;        // one file operation at a time
let opened = null;         // {name, format, paragraphs, targets, tables}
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

const codeOf = e => typeof e === "string" ? e : (e && typeof e.code === "string" ? e.code : "unknown");
const message = code => Object.hasOwn(errors, code) ? errors[code] : GENERIC;
const text = (el, value) => { el.textContent = value == null ? "" : String(value); return el; };
const make = (tag, cls, value) => { const el = document.createElement(tag); if (cls) el.className = cls; if (value != null) el.textContent = String(value); return el; };
const isStr = v => typeof v === "string";
const aiReady = () => status.ai === "saved";

function seoulToday() {
  const p = {};
  for (const {type, value} of new Intl.DateTimeFormat("en-CA", {timeZone: "Asia/Seoul", year: "numeric", month: "2-digit", day: "2-digit"}).formatToParts(new Date())) p[type] = value;
  return p.year + "-" + p.month + "-" + p.day;
}

// ---------- feedback ----------
function notify(msg, error = false) {
  text($("feedback"), msg);
  $("feedback").classList.toggle("error", error);
}

// ---------- status ----------
function validStatus(s) {
  return s && ["none", "saved"].includes(s.ai)
    && (s.file === null || (s.file && isStr(s.file.name) && ["hwp", "hwpx"].includes(s.file.format)));
}
function applyStatus(s) {
  if (!validStatus(s)) return;
  status = {...status, ...s};
  if (!status.file) opened = null;
  else if (!opened || opened.name !== status.file.name) opened = {name: status.file.name, format: status.file.format};
  renderStatus();
}
function renderStatus() {
  $("rules-note").hidden = !(status.rules === "user_invalid" || rulesWarning);
  text($("rules-note"), "서식 파일 오류로 기본값 사용");
  $("ai-key-note").hidden = aiReady();
  renderFile();
  updateControls();
}
function renderFile() {
  text($("file-name"), opened ? opened.name : "열린 파일이 없어요");
  $("file-card").classList.toggle("empty", !opened);
  const n = k => opened && Number.isInteger(opened[k]) ? opened[k] : null;
  text($("file-meta"), opened
    ? [opened.format.toUpperCase(), n("paragraphs") != null && `문단 ${n("paragraphs")}`,
       n("targets") != null && `서식 대상 ${n("targets")}`, n("tables") != null && `표 ${n("tables")}`].filter(Boolean).join(" · ")
    : "HWP나 HWPX 파일을 열면 여기에 보여요.");
}

// ---------- controls ----------
function updateControls() {
  const md = $("md-text").value;
  $("md-check").disabled = !md.trim();
  $("md-save").disabled = saving || !checked || !checked.ok || checked.text !== md || !md.trim();
  $("file-open").disabled = saving;
  $("file-save").disabled = saving || !opened;
  $("file-close").disabled = saving || !opened;
  const ai = aiReady() && !aiWaiting && !preview && !preparing;
  $("ai-preview").disabled = !ai || !templates.some(t => t.id !== "cover-title");
  $("ai-template").disabled = !aiReady();
  $("cover-ai").disabled = !ai || !templates.some(t => t.id === "cover-title");
  for (const el of $("ai-fields").querySelectorAll("input,textarea")) el.disabled = !aiReady();
}

// ---------- window & tabs ----------
document.querySelector("[data-doc-drag]").addEventListener("mousedown", e => {
  if (e.button !== 0 || e.target.closest("button")) return;
  e.preventDefault();
  invoke("docs_drag").catch(() => {});
});
function selectTab(name, focus = false) {
  tab = name;
  for (const t of document.querySelectorAll("[role=tab]")) {
    const on = t.getAttribute("aria-controls") === name;
    t.setAttribute("aria-selected", String(on));
    t.tabIndex = on ? 0 : -1;
    if (on && focus) t.focus();
  }
  for (const id of ["md", "file", "cover", "ai"]) $(id).hidden = id !== name;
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

async function closePanel() {
  if (preview || aiWaiting || preparing) {
    aiGen++;
    try { await invoke("docs_ai_cancel"); } catch { /* closing anyway */ }
  }
  try { await invoke("docs_close"); } catch (e) { notify(message(codeOf(e)), true); }
}
$("s-close").onclick = closePanel;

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

// ---------- saving ----------
/** The cover tab as a `Cover`, or null after telling the user what is missing. */
function coverArgs() {
  const title = $("cover-title").value.trim();
  const subtitle = $("cover-subtitle").value.trim();
  const org = $("cover-org").value.trim();
  const date = $("cover-date").value;
  const fix = (msg, id) => { selectTab("cover"); notify(msg, true); $(id).focus(); return null; };
  if (!title || [...title].length > 100) return fix("표지 제목을 1~100자로 입력해 주세요.", "cover-title");
  if ([...subtitle].length > 100) return fix(message("invalid_input"), "cover-subtitle");
  if ([...org].length > 100) return fix(message("invalid_input"), "cover-org");
  if (!/^\d{4}-\d\d-\d\d$/.test(date)) return fix("날짜를 확인해 주세요.", "cover-date");
  const c = {title, date, logo: $("cover-logo").checked};
  if (subtitle) c.subtitle = subtitle;
  if (org) c.org = org;
  return c;
}
function logoNote(r, wanted) {
  return wanted && r.logo === "skipped" ? " 로고 파일이 없어 로고는 빼고 넣었어요." : "";
}
async function fileOp(button, fn) {
  if (saving) return;
  saving = true;
  const label = button.textContent;
  text(button, "만드는 중…");
  updateControls();
  const generation = clearGeneration;
  try { await fn(generation); }
  catch (e) {
    if (generation !== clearGeneration) return;
    const code = codeOf(e);
    notify(code === "cancelled" ? "저장하지 않았어요." : message(code), code !== "cancelled");
  } finally {
    text(button, label);
    saving = false;
    updateControls();
  }
}
$("md-save").onclick = () => {
  const src = $("md-text").value;
  if (!checked || checked.text !== src || !checked.ok) return;
  let cover = null;
  if ($("md-cover").checked && !(cover = coverArgs())) return;
  fileOp($("md-save"), async generation => {
    try {
      const r = await invoke("docs_md_save", {markdown: src, cover});
      if (generation !== clearGeneration) return;
      if (!r || !isStr(r.name)) throw "invalid_response";
      notify("저장했어요: " + r.name + logoNote(r, cover && cover.logo));
    } catch (e) {
      if (codeOf(e) === "invalid_markdown") { checked = null; runCheck(); }
      throw e;
    }
  });
};
$("file-open").onclick = () => {
  const button = $("file-open");
  if (saving) return;
  saving = true;
  updateControls();
  const generation = clearGeneration;
  (async () => {
    try {
      const r = await invoke("docs_file_open");
      if (generation !== clearGeneration) return;
      if (!r || !isStr(r.name) || !["hwp", "hwpx"].includes(r.format)) throw "invalid_response";
      opened = r;
      status.file = {name: r.name, format: r.format};
      renderFile();
      notify(r.targets ? `서식 대상 문단 ${r.targets}개를 찾았어요.` : "서식 대상 문단이 없어요. 표지만 넣을 수 있어요.");
    } catch (e) {
      if (generation !== clearGeneration) return;
      const code = codeOf(e);
      notify(code === "cancelled" ? "파일을 열지 않았어요." : code === "too_large" ? "파일이 너무 커요(50MB까지)." : message(code), code !== "cancelled");
    } finally {
      saving = false;
      updateControls();
      if (!button.disabled) button.focus();
    }
  })();
};
$("file-save").onclick = () => {
  if (!opened) { notify(errors.no_file, true); return; }
  let cover = null;
  if ($("file-cover").checked && !(cover = coverArgs())) return;
  const format = document.querySelector("input[name=format]:checked").value;
  fileOp($("file-save"), async generation => {
    const r = await invoke("docs_file_save", {cover, format});
    if (generation !== clearGeneration) return;
    if (!r || !isStr(r.name)) throw "invalid_response";
    const n = Number.isInteger(r.formatted) ? r.formatted : 0;
    notify("저장했어요: " + r.name + ` (서식 적용 문단 ${n}개)` + logoNote(r, cover && cover.logo));
  });
};
$("file-close").onclick = async () => {
  try { await invoke("docs_file_close"); } catch { /* the status event or next open fixes it */ }
  opened = null;
  status.file = null;
  renderFile();
  updateControls();
  notify("파일을 닫았어요.");
  $("file-open").focus();
};

// ---------- cover ----------
$("cover-ai").onclick = async () => {
  const title = $("cover-title").value.trim();
  if (!title) { notify("먼저 표지 제목을 입력해 주세요.", true); $("cover-title").focus(); return; }
  const t = templates.find(x => x.id === "cover-title");
  if (!t) { notify(GENERIC, true); return; }
  const key = (t.fields.find(f => f.id === "title") || t.fields[0] || {id: "title"}).id;
  await requestPreview({templateId: "cover-title", fields: {[key]: title}}, "cover", $("cover-ai"));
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
      notify("후보를 입력란에 채웠어요.");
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
  text($("md-summary"), (errs ? `오류 ${errs}개를 고쳐야 저장할 수 있어요. ` : result.ok ? "검사 통과. " : "")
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
  await requestPreview({templateId: t.id, fields}, "template", $("ai-preview"));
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
      notify("응답을 마크다운 입력란에 넣었어요. 검토하고 고친 뒤 [새 HWPX로 저장…]을 누르세요.");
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
  opened = null;
  status.file = null;
  renderFile();
  notify("보안을 위해 입력한 내용, 열어 둔 파일, AI 미리보기·응답을 지웠어요.");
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
    notify("잠금 알림을 받을 수 없어 공문서 도우미를 닫아요.", true);
    try { await invoke("docs_close"); }
    catch { notify("안도미를 종료하고 다시 열어 주세요.", true); }
    return;
  }
  document.body.inert = false;
  $("cover-date").value = seoulToday();
  mdChanged();
  try {
    await listen("docs://status", e => applyStatus(e.payload));
  } catch { /* events unavailable: status still loads on demand */ }
  const [s, rules, tpl] = await Promise.allSettled([invoke("docs_status"), invoke("docs_rules"), invoke("docs_templates")]);
  if (rules.status === "fulfilled" && rules.value?.logoAvailable === false) {
    $("cover-logo").checked = false;
    $("cover-logo").disabled = true;
    text($("cover-logo-note"), "등록된 로고가 없어 표지에 로고를 넣지 않아요.");
  }
  if (rules.status === "fulfilled" && rules.value) rulesWarning = rules.value.warning != null && rules.value.warning !== "";
  if (tpl.status === "fulfilled" && validTemplates(tpl.value)) templates = tpl.value;
  renderTemplateOptions();
  if (s.status === "fulfilled" && validStatus(s.value)) applyStatus(s.value);
  else {
    renderStatus();
    if (s.status === "rejected") notify(message(codeOf(s.reason)), true);
  }
  selectTab(tab);
}
start();
