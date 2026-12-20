// Document content (markdown, fields, previews, responses, file names) lives
// only in the DOM and in local variables: no web storage, no logging,
// rendered as text. Full paths never reach this page.
const $ = (id) => document.getElementById(id);
let clearSubscribed = false;
const invoke = (name, args) => {
  if (!clearSubscribed && name !== "docs_close") return Promise.reject("locked");
  return window.__TAURI__.core.invoke(name, args, { headers: { "x-andomi-host": window.__DOC_HOST__ } });
};
const listen = (name, fn) =>
  window.__TAURI__.event.listen(name, fn, { target: { kind: "WebviewWindow", label: "docpanel" } });

const DESTINATION = "api.exaone.ai · k-exaone (LG AI연구원)";
const MD_LIMIT = 20000;
const errors = {
  file_changed: "원본이 바뀌었어요. 다른 이름으로 저장해 주세요.",
  stale: "편집 내용이 달라졌어요. 문단을 다시 확인해 주세요.",
  target_unsupported: "서식이 한 가지인 본문 문단 하나에 커서를 놓거나 문단 전체를 선택하세요.",
  studio: "편집기를 열지 못했어요. 오프라인 번들과 문서 형식을 확인하세요.",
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
  rate_limit: "요청이 잠시 많습니다. 몇 초 뒤 다시 시도하세요.",
  connection: "EXAONE에 연결할 수 없어요. 네트워크를 확인하세요.",
  invalid_response: "EXAONE 응답을 확인할 수 없어요.",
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
  empty_table_cell_row: "빈 칸만 있는 표 행이 있어요",
};

let status = { ai: "none", rules: "default", file: null };
let templates = [];
let checked = null; // {text, ok} of the last finished check
let checkSeq = 0;
let checkTimer;
let aiGen = 0; // bumps on cancel/clear so late replies are dropped
let aiWaiting = false;
let preparing = false;
let preview = null; // {id, purpose, expiresAt, opener}
let expiryTimer;
let askResolve = null;

const codeOf = (e) => (typeof e === "string" ? e : e && typeof e.code === "string" ? e.code : "unknown");
const message = (code) => (Object.hasOwn(errors, code) ? errors[code] : GENERIC);
const text = (el, value) => {
  el.textContent = value == null ? "" : String(value);
  return el;
};
const make = (tag, cls, value) => {
  const el = document.createElement(tag);
  if (cls) el.className = cls;
  if (value != null) el.textContent = String(value);
  return el;
};
const isStr = (v) => typeof v === "string";
const aiReady = () => status.ai === "saved";

function seoulToday() {
  const p = {};
  for (const { type, value } of new Intl.DateTimeFormat("en-CA", {
    timeZone: "Asia/Seoul",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).formatToParts(new Date()))
    p[type] = value;
  return p.year + "-" + p.month + "-" + p.day;
}

// ---------- feedback ----------
function notify(msg, error = false) {
  text($("feedback"), msg);
  $("feedback").classList.toggle("error", error);
  const modal = document.querySelector("dialog[open]");
  if (modal) {
    let note = modal.querySelector(".dialog-error");
    if (!note && error) {
      note = make("div", "dialog-error error");
      note.setAttribute("role", "alert");
      modal.append(note);
    }
    if (note) text(note, error ? msg : "");
  }
}

// ---------- generic yes/no ----------
function ask(title, body, yes) {
  text($("ask-title"), title);
  text($("ask-text"), body);
  text($("ask-yes"), yes);
  $("ask").showModal();
  $("ask-no").focus();
  return new Promise((resolve) => {
    askResolve = resolve;
  });
}
function settleAsk(value) {
  if ($("ask").open) $("ask").close();
  const r = askResolve;
  askResolve = null;
  if (r) r(value);
}
$("ask-no").onclick = () => settleAsk(false);
$("ask-yes").onclick = () => settleAsk(true);
$("ask").addEventListener("cancel", (e) => {
  e.preventDefault();
  settleAsk(false);
});

function coverArgs() {
  const title = $("cover-title").value.trim();
  const subtitle = $("cover-subtitle").value.trim();
  const org = $("cover-org").value.trim();
  const date = $("cover-date").value;
  const fix = (msg, id) => {
    notify(msg, true);
    $(id).focus();
    return null;
  };
  if (!title || [...title].length > 100) return fix("표지 제목을 1~100자로 입력해 주세요.", "cover-title");
  if ([...subtitle].length > 100) return fix(message("invalid_input"), "cover-subtitle");
  if ([...org].length > 100) return fix(message("invalid_input"), "cover-org");
  if (!/^\d{4}-\d\d-\d\d$/.test(date)) return fix("날짜를 확인해 주세요.", "cover-date");
  const c = { title, date, logo: $("cover-logo").checked };
  if (subtitle) c.subtitle = subtitle;
  if (org) c.org = org;
  return c;
}
function showCandidates(list) {
  const ul = $("candidates");
  ul.replaceChildren();
  for (const c of list) {
    const title = isStr(c) ? c : c && isStr(c.title) ? c.title : null;
    if (!title) continue;
    const subtitle = c && isStr(c.subtitle) ? c.subtitle : null;
    const li = document.createElement("li");
    const b = make("button", "", subtitle ? title + "\n" + subtitle : title);
    b.type = "button";
    b.onclick = () => {
      $("cover-title").value = [...title].slice(0, 100).join("");
      if (subtitle) $("cover-subtitle").value = [...subtitle].slice(0, 100).join("");
      ul.hidden = true;
      ul.replaceChildren();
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
  else {
    checked = null;
    checkSeq++;
    renderIssues(null);
  }
  updateControls();
}
$("md-text").addEventListener("input", mdChanged);
function renderIssues(result, error) {
  const ul = $("md-issues");
  ul.replaceChildren();
  if (error) {
    text($("md-summary"), message(error));
    return;
  }
  if (!result) {
    text($("md-summary"), "");
    return;
  }
  const issues = result.issues.slice().sort((a, b) => a.line - b.line);
  // Errors first, at most three rows: the panel never scrolls.
  const shown = issues
    .filter((i) => i.severity === "error")
    .concat(issues.filter((i) => i.severity !== "error"))
    .slice(0, 3)
    .sort((a, b) => a.line - b.line);
  for (const i of shown) {
    const li = make("li", i.severity === "error" ? "error" : "warning");
    li.append(
      make("span", "line", i.line + "줄"),
      make(
        "span",
        "",
        (i.severity === "error" ? "오류: " : "경고: ") +
          (issueText[i.code] || "확인이 필요한 부분이 있어요 (" + i.code + ")"),
      ),
    );
    ul.append(li);
  }
  if (issues.length > shown.length)
    ul.append(
      make("li", "more", `외 ${issues.length - shown.length}개는 위 항목을 고친 뒤 다시 검사하면 보여요.`),
    );
  const errs = issues.filter((i) => i.severity === "error").length;
  const s = result.stats || {};
  const num = (k) => (typeof s[k] === "number" ? s[k] : 0);
  const stats = `항목 ${num("headings")} · 글머리 ${num("bullets")} · 표 ${num("tables")} · 조직도 ${num("orgcharts")} · 본문 ${num("paragraphs")}`;
  text(
    $("md-summary"),
    (errs ? `오류 ${errs}개를 고쳐야 열 수 있어요. ` : result.ok ? "검사 통과. " : "") +
      (issues.length - errs ? `경고 ${issues.length - errs}개. ` : "") +
      stats,
  );
}
function validCheck(r) {
  return (
    r &&
    typeof r.ok === "boolean" &&
    Array.isArray(r.issues) &&
    r.issues.every(
      (i) => i && Number.isInteger(i.line) && isStr(i.code) && ["error", "warning"].includes(i.severity),
    )
  );
}
function acceptCheck(src, r) {
  if (!validCheck(r)) throw "invalid_response";
  const ok = r.ok && !r.issues.some((i) => i.severity === "error");
  checked = { text: src, ok };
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
    const r = await invoke("docs_md_check", { markdown: src });
    if (seq !== checkSeq || src !== $("md-text").value) return false;
    return acceptCheck(src, r);
  } catch (e) {
    if (seq !== checkSeq) return false;
    checked = { text: src, ok: false };
    renderIssues(null, codeOf(e));
    updateControls();
    return false;
  }
}
$("md-check").onclick = async () => {
  if (await runCheck()) notify("검사를 통과했어요.");
};
function validTemplates(list) {
  return (
    Array.isArray(list) &&
    list.every(
      (t) =>
        t &&
        isStr(t.id) &&
        isStr(t.title) &&
        Array.isArray(t.fields) &&
        t.fields.every((f) => f && isStr(f.id) && isStr(f.label) && ["line", "text"].includes(f.kind)),
    )
  );
}
function renderTemplateOptions() {
  const sel = $("ai-template");
  sel.replaceChildren();
  for (const t of templates)
    if (!["cover-title", "polish"].includes(t.id)) {
      const o = make("option", "", t.title);
      o.value = t.id;
      sel.append(o);
    }
  renderFields();
}
function currentTemplate() {
  return templates.find((t) => t.id === $("ai-template").value);
}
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
$("ai-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const t = currentTemplate();
  if (!t) return;
  const fields = {};
  for (const [i, f] of t.fields.entries()) {
    const el = $("ai-f-" + i);
    const v = el.value.trim();
    if (f.required && !v) {
      notify(f.label + "을(를) 입력해 주세요.", true);
      el.focus();
      return;
    }
    if (f.max && [...v].length > f.max) {
      notify(f.label + "은(는) " + f.max + "자까지예요.", true);
      el.focus();
      return;
    }
    fields[f.id] = v;
  }
  if (
    $("md-text").value.trim() &&
    !(await ask(
      "마크다운 초안을 바꿀까요?",
      "응답을 받으면 이전 마크다운 입력을 대체해요. 편집 중인 문서는 그대로 유지해요.",
      "계속",
    ))
  )
    return;
  await requestPreview({ templateId: t.id, fields }, "template", $("ai-preview"));
});

async function requestPreview(args, purpose, opener) {
  if (!aiReady()) {
    notify(errors.invalid_key, true);
    return;
  }
  if (preview || aiWaiting || preparing) return;
  const gen = aiGen;
  preparing = true;
  updateControls();
  notify("보낼 내용을 준비하고 있어요.");
  try {
    const r = await invoke("docs_ai_preview", args);
    if (gen !== aiGen) return;
    if (!r || r.includesSelection !== (purpose === "polish") || !isStr(r.previewId) || !isStr(r.message))
      throw "invalid_response";
    openConfirm(r, purpose, opener);
  } catch (e) {
    if (gen !== aiGen) return;
    const code = codeOf(e);
    notify(code === "invalid_input" ? "필수 항목과 글자 수를 확인해 주세요." : message(code), true);
  } finally {
    if (gen === aiGen) {
      preparing = false;
      updateControls();
    }
  }
}

function openConfirm(r, purpose, opener) {
  const secs = Number.isFinite(r.expiresInSec) && r.expiresInSec > 0 ? r.expiresInSec : 120;
  preview = { id: r.previewId, purpose, opener, expiresAt: Date.now() + secs * 1000 };
  text($("confirm-dest"), isStr(r.destination) && r.destination ? r.destination : DESTINATION);
  text($("confirm-message"), r.message);
  $("confirm-message").scrollTop = 0;
  const chars = Number.isFinite(r.chars) ? r.chars : [...r.message].length;
  text(
    $("confirm-chars"),
    chars.toLocaleString("ko-KR") +
      (Number.isFinite(r.limit) ? " / " + r.limit.toLocaleString("ko-KR") : "") +
      "자",
  );
  $("confirm-replace").hidden = purpose !== "polish";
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
  if (!preview) {
    closeConfirm();
    return;
  }
  if (preview.purpose === "polish") proposal = null;
  const opener = closeConfirm();
  notify(errors.cancelled);
  if (opener && !opener.disabled) opener.focus();
  try {
    await invoke("docs_ai_cancel");
  } catch {
    /* the preview expires on its own */
  }
}
$("confirm-cancel").onclick = cancelConfirm;
$("confirm").addEventListener("cancel", (e) => {
  e.preventDefault();
  cancelConfirm();
});
$("confirm-send").onclick = async () => {
  if (!preview || !preview.id || $("confirm-send").disabled) return;
  const { id, purpose } = preview;
  if (Date.now() >= preview.expiresAt) return cancelConfirm();
  closeConfirm();
  const gen = ++aiGen;
  aiWaiting = true;
  $("ai-pending").hidden = false;
  for (const dialog of document.querySelectorAll("dialog[open]")) dialog.close();
  updateControls();
  try {
    const result = await invoke("docs_ai_send", { previewId: id, confirmed: true });
    if (gen !== aiGen) return;
    if (purpose === "cover") {
      $("cover").showModal();
      showCandidates(result.candidates);
    } else if (purpose === "polish") {
      if (!proposal || !result.replacement) throw "invalid_response";
      proposal.command.replacement = result.replacement;
      text($("before"), proposal.text);
      text($("after"), result.replacement);
      $("compare").showModal();
    } else {
      $("md-text").value = result.markdown;
      mdChanged();
      acceptCheck(result.markdown, result.check);
      $("md").showModal();
    }
  } catch (e) {
    if (gen === aiGen) notify(message(codeOf(e)), true);
  } finally {
    if (gen === aiGen) {
      aiWaiting = false;
      $("ai-pending").hidden = true;
      updateControls();
    }
  }
};
$("ai-abort").onclick = () => {
  aiGen++;
  aiWaiting = false;
  proposal = null;
  $("ai-pending").hidden = true;
  updateControls();
  notify("응답 대기를 중단했어요. 이미 보낸 요청은 취소할 수 없어요.");
  invoke("docs_ai_cancel").catch(() => {});
};

let editor, surface, file, proposal, receipt;
let busy = false,
  modified = false;
function updateControls() {
  const blocked = busy || aiWaiting || preparing || !!preview;
  document.querySelectorAll("[data-action],[data-doc]").forEach((b) => {
    b.disabled = blocked || (b.hasAttribute("data-doc") && !editor);
  });
  $("undo").disabled = blocked || !receipt;
  $("ai-preview").disabled = blocked || !aiReady() || !currentTemplate();
  $("cover-ai").disabled = blocked || !aiReady();
  $("ai-key-note").hidden = aiReady();
  $("md-save").disabled = blocked || !checked?.ok || checked.text !== $("md-text").value;
  $("save-file").disabled = $("apply").disabled = blocked;
  $("filename").textContent = editor ? (modified ? "● " : "") + (file?.name || "새 문서.hwpx") : "";
  $("workspace").inert = busy;
}
function operation(fn) {
  return async () => {
    if (busy || aiWaiting || preparing || preview) return;
    busy = true;
    updateControls();
    notify("");
    try {
      await fn();
    } catch (e) {
      notify(e === "cancelled" ? "취소했어요." : message(codeOf(e)), true);
    } finally {
      busy = false;
      updateControls();
    }
  };
}
async function discard() {
  if (!editor) return true;
  let dirty = true;
  try {
    dirty = modified || (await editor.getDocumentState()).dirty;
  } catch {
    /* fail closed */
  }
  return !dirty || ask("저장하지 않은 변경이 있어요", "계속하면 변경한 내용이 사라져요.", "저장하지 않고 계속");
}
function encode(bytes) {
  const parts = [];
  for (let i = 0; i < bytes.length; i += 24576)
    parts.push(btoa(String.fromCharCode(...bytes.subarray(i, i + 24576))));
  return parts.join("");
}
function decode(data) {
  return Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
}
// Keep the original editor and its Rust write target until loading succeeds.
async function load(data, kind, source = null) {
  const next = make("div", "surface staging");
  $("workspace").append(next);
  let candidate;
  try {
    const { connectStudio } = await import("./studio-host.js");
    candidate = await connectStudio(next);
    await candidate.loadFile(decode(data), source?.name || "새 문서.hwpx", { skipUnsavedGuard: true });
    if (kind !== "transform") await invoke("docs_file_close", { acceptOpen: !!source });
  } catch {
    candidate?.destroy();
    next.remove();
    throw "studio";
  }
  editor?.destroy();
  surface?.remove();
  surface = next;
  editor = candidate;
  next.classList.remove("staging");
  $("home").hidden = true;
  if (kind !== "transform") file = source && { name: source.name, format: source.format };
  modified = kind === "transform" || kind === "markdown";
  receipt = proposal = null;
  notify("문서를 열었어요.");
}
async function create(markdown = null) {
  if (!(await discard())) return;
  await load(await invoke("docs_create", { markdown }), markdown === null ? "new" : "markdown");
  $("md").close();
}
async function openFile() {
  if (!(await discard())) return;
  const source = await invoke("docs_file_open");
  await load(source.data, "open", source);
}
async function save(saveAs) {
  const format = saveAs ? $("format").value : file?.format || "hwpx";
  const data = encode(await (format === "hwp" ? editor.exportHwp() : editor.exportHwpx()));
  file = await invoke("docs_file_save", { data, format, saveAs: saveAs || !file });
  $("saveAs").close();
  await editor.notifySaved(file.name);
  modified = false;
  notify("저장했어요.");
}
async function transform(cover = null) {
  if (
    !(await ask(
      cover ? "표지를 넣을까요?" : "글머리 문단에 규칙 서식을 적용할까요?",
      "HWPX로 다시 열어 편집기의 되돌리기 기록이 지워져요.",
      "적용",
    ))
  )
    return;
  const result = await invoke("docs_transform", { data: encode(await editor.exportHwpx()), cover });
  await load(result.data, "transform");
  $("cover").close();
  notify(cover ? "표지를 넣었어요." : result.formatted + "개 문단에 서식을 적용했어요.");
}
async function polish() {
  const gen = aiGen;
  if (!aiReady()) throw "invalid_key";
  const selection = await editor.getSelectionContext();
  const target = selection.target;
  if (!selection.editable || !target?.length) throw "target_unsupported";
  const state = await editor.getDocumentState();
  if (state.documentEpoch !== selection.documentEpoch || state.changeSeq !== selection.changeSeq) throw "stale";
  const data = encode(await (state.format === "hwp" ? editor.exportHwp() : editor.exportHwpx()));
  const {
    text: original,
    length,
    ...hashes
  } = await invoke("docs_paragraph", { data, section: target.section, paragraph: target.paragraph });
  if (gen !== aiGen) return;
  if (
    length !== target.length ||
    (!selection.collapsed && selection.selectedTextSha256 !== hashes.expectedBeforeSha256)
  )
    throw "target_unsupported";
  proposal = {
    text: original,
    command: {
      schemaVersion: 1,
      commandId: crypto.randomUUID(),
      target,
      ...hashes,
      expectedDocumentEpoch: state.documentEpoch,
      expectedChangeSeq: state.changeSeq,
      expectedDocumentSha256: state.documentSha256,
    },
  };
  await requestPreview({ templateId: "polish", fields: {}, selection: original }, "polish");
}
$("apply").onclick = operation(async () => {
  try {
    receipt = await editor.applyTextCommand(proposal.command);
    modified = true;
    notify("문단을 바꿨어요. AI 메뉴에서 되돌릴 수 있어요.");
  } catch {
    throw "stale";
  } finally {
    $("compare").close();
  }
});
$("compare").onclose = () => {
  proposal = null;
  text($("before"), "");
  text($("after"), "");
};
async function undo() {
  const r = receipt;
  try {
    await editor.revertTextCommand({
      schemaVersion: 1,
      commandId: r.commandId,
      expectedDocumentEpoch: r.documentEpoch,
      expectedChangeSeq: r.afterChangeSeq,
      expectedAfterDocumentSha256: r.afterDocumentSha256,
      expectedAfterSha256: r.afterTextSha256,
    });
    modified = true;
    notify("다듬기 전 문단으로 되돌렸어요.");
  } catch {
    throw "stale";
  } finally {
    receipt = null;
  }
}
const close = operation(async () => {
  if (await discard()) await invoke("docs_close");
});
async function nativeClose() {
  if (busy || askResolve) return;
  if (aiWaiting) $("ai-abort").click();
  if (preview) await cancelConfirm();
  if (preparing) {
    aiGen++;
    preparing = false;
    await invoke("docs_ai_cancel").catch(() => {});
  }
  await close();
}
const actions = {
  new: operation(() => create()),
  open: operation(openFile),
  save: operation(() => save(false)),
  close,
  saveAs: () => {
    $("format").value = file?.format || "hwpx";
    $("saveAs").showModal();
  },
  md: () => $("md").showModal(),
  cover: () => $("cover").showModal(),
  ai: () => $("ai").showModal(),
  title: () => {
    $("cover").showModal();
    $("cover-title").focus();
  },
  polish: operation(polish),
  undo: operation(undo),
  style: operation(() => transform()),
};
for (const dialog of document.querySelectorAll("dialog")) {
  dialog.addEventListener("close", () => {
    const note = dialog.querySelector(".dialog-error");
    if (note) text(note, "");
  });
}
function hideMenus() {
  for (const d of document.querySelectorAll("details")) d.open = false;
}
document.addEventListener("click", (event) => {
  const button = event.target.closest("button");
  if (!event.target.closest("summary")) hideMenus();
  if (button?.hasAttribute("data-cancel")) button.closest("dialog").close();
  if (button?.dataset.action) actions[button.dataset.action]();
});
window.addEventListener("blur", hideMenus);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") hideMenus();
});
$("cover-form").onsubmit = (e) => e.preventDefault();
$("cover-ai").onclick = () =>
  requestPreview(
    { templateId: "cover-title", fields: { title: $("cover-title").value.trim() } },
    "cover",
    $("cover-ai"),
  );
$("insert").onclick = operation(async () => {
  const c = coverArgs();
  if (c) await transform(c);
});
$("md-save").onclick = operation(() => create($("md-text").value));
$("save-file").onclick = operation(() => save(true));

function clearAll() {
  aiGen++;
  preparing = aiWaiting = false;
  proposal = receipt = null;
  settleAsk(false);
  closeConfirm();
  for (const d of document.querySelectorAll("dialog[open]")) d.close();
  for (const input of document.querySelectorAll("textarea,input:not([type=checkbox])")) input.value = "";
  $("cover-date").value = seoulToday();
  $("candidates").replaceChildren();
  text($("before"), "");
  text($("after"), "");
  $("ai-pending").hidden = true;
  mdChanged();
  notify("전송 내용과 AI 응답을 지웠어요.");
}
async function start() {
  document.body.inert = true;
  await listen("docs://cleared", clearAll);
  await listen("docs://close", nativeClose);
  await listen("docs://status", (e) => {
    status = e.payload;
    updateControls();
  });
  clearSubscribed = true;
  const [current, rules, list] = await Promise.all([
    invoke("docs_status"),
    invoke("docs_rules"),
    invoke("docs_templates"),
  ]);
  status = current;
  templates = validTemplates(list) ? list : [];
  $("cover-date").value = seoulToday();
  if (!rules.logoAvailable) {
    $("cover-logo").checked = false;
    $("cover-logo").disabled = true;
  }
  $("cover-logo-note").hidden = !!rules.logoAvailable;
  text($("rules-note"), rules.warning ? "규칙 파일을 읽지 못해 기본 서식을 사용해요." : rules.name);
  renderTemplateOptions();
  mdChanged();
  document.body.inert = false;
}
start().catch(() => {
  notify("편집기 연결에 실패했어요. 창을 다시 열어 주세요.", true);
  invoke("docs_close").catch(() => {});
});
