// Document content (markdown, conversation, responses, file names) lives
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

const MD_LIMIT = 20000;
const errors = {
  file_changed: "원본이 바뀌었어요. 다른 이름으로 저장해 주세요.",
  stale: "편집 내용이 달라졌어요. 문단을 다시 확인해 주세요.",
  target_unsupported: "서식이 한 가지인 본문 문단 하나에 커서를 놓거나 문단 전체를 선택하세요. ○○가 있으면 먼저 채워 주세요.",
  studio: "편집기를 열지 못했어요. 오프라인 번들과 문서 형식을 확인하세요.",
  too_large: "한 번에 처리하기에 너무 커요. 나눠서 해 주세요.",
  auc_content: "첫 줄에 # 제목을 쓰고 본문을 입력해 주세요. 조직도는 원본 서식을 해제한 뒤 열 수 있어요.",
  auc_windows: "auc-docs JSON 가져오기는 Windows에서 사용할 수 있어요.",
  auc_size: "auc-docs JSON 파일은 256 KiB까지 가져올 수 있어요.",
  auc_read: "선택한 JSON 파일을 읽을 수 없어요. 파일 위치와 읽기 권한을 확인하세요.",
  auc_privacy: "개인정보 검사에 걸렸어요. 이름·전화·이메일을 자리표시로 바꿔 주세요.",
  auc_json: "문서 형식을 읽지 못했어요. 내용을 더 간단히 요청하거나 가져올 JSON을 확인하세요.",
  auc_pages: "요지가 한 장을 넘어요. 내용을 줄이거나 사진 칸을 빼 주세요.",
  invalid_markdown: "마크다운에 오류가 있어요. 아래 줄 번호와 내용을 확인해 주세요.",
  invalid_file: "열 수 없는 파일이에요. 암호나 배포용 문서인지 확인해 주세요.",
  same_file: "원본과 같은 파일에는 저장할 수 없어요. 다른 이름을 골라 주세요.",
  content_loss: "이 문서에는 안도미가 그대로 저장할 수 없는 요소가 있어 저장하지 않았어요. 원본은 그대로예요.",
  save_failed: "저장하지 못했어요. 다른 폴더나 이름으로 다시 시도해 주세요.",
  no_file: "먼저 [파일 열기…]로 파일을 골라 주세요.",
  consent_required: "AI 동의가 필요해요. 다시 시도해 주세요.",
  chat_limit: "대화가 길어졌어요. 요청을 줄이거나 새 대화를 시작하세요.",
  invalid_input: "입력한 값과 길이를 확인하세요.",
  cancelled: "보내지 않았어요.",
  busy: "다른 작업을 처리 중이에요. 잠시 후 다시 시도하세요.",
  locked: "요청이 거부됐어요. 공문서 도우미를 닫고 말풍선에서 다시 열어 주세요.",
  gpt_login: "ChatGPT 인증을 확인할 수 없습니다. 같은 계정으로 다시 로그인하세요.",
  gpt_plan: "이 계정이나 워크스페이스에서 ChatGPT 요금제를 사용할 수 없습니다. 요금제와 사용 권한을 확인하세요.",
  gpt_limit: "ChatGPT 사용 한도에 도달했습니다. ChatGPT 설정에서 사용량과 앱별 한도를 확인하세요.",
  invalid_key: "안도미 설정에서 AI 연결을 확인하세요.",
  authentication: "AI 서비스 인증에 실패했어요. 발급받은 키를 확인하세요.",
  rate_limit: "요청이 잠시 많습니다. 몇 초 뒤 다시 시도하세요.",
  connection: "AI 서비스에 연결할 수 없어요. 네트워크를 확인하세요.",
  token_limit: "답변 전에 토큰 한도에 도달했습니다. 글을 줄여 다시 시도하세요.",
  empty_reply: "AI가 빈 답변을 보냈습니다. 다시 시도하세요.",
  invalid_response: "AI 응답 형식이 예상과 다르거나 크기 한도를 넘었어요.",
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
let checked = null; // {text, ok} of the last finished check
let checkSeq = 0;
let checkTimer;
let aiGen = 0; // bumps on cancel/clear so late replies are dropped
let aiWaiting = false;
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
function ask(title, body, yes, consent = false) {
  $("ai-consent").hidden = !consent;
  $("ai-safe").checked = false;
  $("ask-yes").disabled = consent;
  $("ai-safe").onchange = () => { $("ask-yes").disabled = !$("ai-safe").checked; };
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
let turns = [];
let lastDocument = null;
let generatedEditor = null;
function resetChat() {
  turns = [];
  lastDocument = generatedEditor = null;
  $("chat-input").value = "";
  $("chat-log").replaceChildren();
}
function bubble(content, cls = "") {
  const log = $("chat-log");
  log.append(make("p", cls, content));
  log.scrollTop = log.scrollHeight;
}
$("ai-reset").onclick = () => {
  resetChat();
  $("chat-input").focus();
};
$("chat-input").onkeydown = e => {
  if (e.key !== "Enter" || e.shiftKey || e.isComposing || e.keyCode === 229) return;
  e.preventDefault();
  if (!e.repeat) $("ai-form").requestSubmit();
};
$("ai-form").onsubmit = e => {
  e.preventDefault();
  const input = $("chat-input").value.trim();
  if (!input || busy || aiWaiting) return;
  requestAI({templateId:"chat", fields:{}, conversation:{previous:lastDocument, turns, input}});
};

function finishAI() {
  aiWaiting = false;
  $("ai-pending").hidden = true;
  $("ai-abort").disabled = false;
  updateControls();
}
$("ai-abort").onclick = () => {
  aiGen++;
  proposal = null;
  finishAI();
  const note = "대기를 중단했어요. 이미 보낸 요청은 취소할 수 없어요.";
  if ($("ai").open) bubble(note);
  else if ($("cover").open) notify(note, true);
  else notify(note);
  invoke("docs_ai_cancel").catch(() => {});
};
for (const id of ["ai", "cover"]) {
  $(id).oncancel = e => {
    if (aiWaiting) {
      e.preventDefault();
      $("ai-abort").click();
    }
  };
}

async function requestAI(args, batch = null) {
  if (aiWaiting || !aiReady()) return;
  const gen = ++aiGen;
  const chat = args.templateId === "chat";
  const cover = args.templateId === "cover-title";
  const panel = chat ? $("ai") : cover ? $("cover") : document.querySelector("footer");
  const input = args.conversation?.input;
  aiWaiting = true;
  panel.append($("ai-pending"));
  text($("ai-progress"), chat ? "생각하는 중…" : cover ? "제목 작성 중…" : "문단 다듬는 중…");
  $("ai-pending").hidden = false;
  $("ai-pending").scrollIntoView({block:"nearest"});
  updateControls();
  notify("");
  try {
    const consent = await invoke("docs_ai_consent", {agreed:false});
    if (gen !== aiGen) return;
    if (!consent.agreed) {
      const ok = await ask("AI 사용 전에 한 번만 확인해 주세요",
        "일정과 공문서 대화, AI 작성본, 요청한 제목·문단을 " + consent.destination +
        "에 전송합니다. 동의는 이 PC에 저장되며 이후 공문서 요청은 바로 전송됩니다.", "동의하고 계속", true);
      if (!ok || gen !== aiGen) return;
      if (!(await invoke("docs_ai_consent", {agreed:true})).agreed) throw "consent_required";
    }
    if (gen !== aiGen) return;
    if (batch) return await collectChanges(batch, gen);
    if (chat) {
      bubble(input, "user");
      $("ai-pending").scrollIntoView({block:"nearest"});
    }
    const result = await invoke("docs_ai_send", args);
    if (gen !== aiGen) return;
    if (cover) {
      showCandidates(result.candidates);
    } else if (!chat) {
      if (!proposal || !result.replacement) throw "invalid_response";
      proposal.command.replacement = result.replacement;
      $("review").hidden = true;
      text($("apply"), "바꾸기");
      showChanges(proposal.text, result.replacement);
    } else if (result.question) {
      $("chat-input").value = "";
      turns.push({input, question:result.question});
      bubble(result.question);
    } else {
      if (!result.document) throw "invalid_response";
      text($("ai-progress"), "문서 만드는 중…");
      const data = await invoke("docs_chat_render", {document:result.document});
      if (gen !== aiGen) return;
      const unchanged = generatedEditor && generatedEditor === editor && !(await editor.getDocumentState()).dirty;
      if (gen !== aiGen) return;
      if (!unchanged && !(await discard())) return;
      if (gen !== aiGen) return;
      $("ai-abort").disabled = true;
      await load(data, "markdown", null, gen, result.document.type === "report" && result.document.style === "b");
      if (gen !== aiGen) return;
      $("chat-input").value = "";
      lastDocument = result.document;
      generatedEditor = editor;
      turns = [];
      bubble("편집기에 열었어요. 이어서 수정할 내용을 알려 주세요.");
      $("ai").close();
      notify("AI 작성본을 열었어요. 이름·연락처·문서번호와 날짜를 확인하세요.");
      autoCheck(data, "ai");
    }
  } catch (e) {
    if (gen !== aiGen) return;
    if (chat) {
      bubble(message(codeOf(e)), "error");
    } else notify(message(codeOf(e)), true);
  } finally {
    if (gen === aiGen) {
      finishAI();
      if (chat && $("ai").open) $("chat-input").focus();
    }
  }
}

let editor, surface, file, proposal, receipt;
// ---------- 제출 전 점검 ----------
const checkNames = {
  rrn: "주민등록번호", mobile: "휴대전화", email: "전자우편", sum: "합계가 달라요",
  ending: "끝맺음", emoji: "이모지", unfilled: "채우지 않은 자리",
};
let checkRun = 0;
const checkPanel = $("check");
const results = $("check-results");
$("check-close").onclick = () => {
  checkPanel.hidden = true;
  $("check-open").focus();
};

function badge({fix = 0, review = 0} = {}) {
  const button = $("check-open");
  text(button, fix + review ? "점검 " + (fix + review) : "점검");
  button.classList.toggle("has-fix", fix > 0);
  button.setAttribute("aria-label", `점검, 고칠 것 ${fix}개, 살펴볼 것 ${review}개`);
}
function clearReport() {
  checkRun++;
  badge();
  results.replaceChildren();
  checkPanel.hidden = true;
}
const cellLabel = ({row, col}) => `${row + 1}행 ${col + 1}열`;
function showReport(report, state) {
  badge(report);
  results.replaceChildren();
  checkPanel.scrollTop = 0;
  const rows = new Map();
  if (!report.fix && !report.review)
    results.append(make("p", "", "찾은 항목이 없어요. 내용은 직접 한 번 더 확인하세요."));
  for (const [severity, name] of [["fix", "고칠 것"], ["review", "살펴볼 것"]]) {
    results.append(make("h2", severity, name + " " + report[severity]));
    if (!report[severity]) results.append(make("span", "", "없어요"));
    for (const item of report.items) {
      if (item.severity !== severity) continue;
      const {at, kind, sum, suggestion} = item;
      const row = make(at.movable ? "button" : "div", "check-item");
      let label = checkNames[kind];
      if (kind === "unfilled" || item.count > 1) label += " " + item.count + "곳";
      if (at.cell) label += " · 표 " + cellLabel(at.cell);
      if (!at.movable) label += " · " + ({header:"머리말", footer:"꼬리말"}[at.part] || "긴 문단");
      const context = make("span", "", item.before);
      context.append(make("mark", "", item.text), make("span", "", item.after));
      row.append(make("b", "", label), context);
      if (sum) row.append(make("span", "", `적힌 값 ${sum.written} · 더한 값 ${sum.added}`));
      if (suggestion) row.append(make("span", "hint", "→ " + suggestion));
      if (at.movable) row.onclick = () => goToItem(item, row, state);
      rows.set(item, row);
      results.append(row);
    }
  }
  if (report.truncated) results.append(make("p", "", "앞의 200개만 보여요."));
  return rows;
}

async function autoCheck(data, reason) {
  const run = ++checkRun;
  const feedback = $("feedback").textContent;
  try {
    const [state, report] = await Promise.all([editor.getDocumentState(), invoke("docs_check", {data})]);
    if (run !== checkRun) return;
    if (checkPanel.hidden) badge(report);
    else showReport(report, state);
    if ($("feedback").textContent !== feedback) return;
    if (reason === "save" && report.fix)
      notify(`저장했어요. 고칠 것 ${report.fix}개가 있어요. [점검]에서 확인하세요.`);
    if (reason === "ai" && report.unfilled)
      notify(feedback + ` 빨간 ○○ ${report.unfilled}곳을 채워 주세요.`);
  } catch {
    if (run === checkRun) badge();
  }
}
async function inspectDocument(previous) {
  const run = ++checkRun;
  const state = await editor.getDocumentState();
  if (run !== checkRun) return;
  if (previous && previous.documentEpoch === state.documentEpoch && previous.changeSeq === state.changeSeq)
    return {run};
  const data = encode(await (state.format === "hwp" ? editor.exportHwp() : editor.exportHwpx()));
  if (run !== checkRun) return;
  const report = await invoke("docs_check", {data});
  if (run !== checkRun) return;
  const rows = showReport(report, state);
  if (!previous) checkPanel.hidden = false;
  return {run, rows};
}
async function goToItem(item, row, state) {
  let checked;
  await operation(async () => { checked = await inspectDocument(state); })();
  // Studio can only take focus after operation releases workspace.inert.
  if (!checked || checkPanel.hidden || checked.run !== checkRun) return;
  if (checked.rows) {
    const distance = other => Math.abs(other.at.paragraph - item.at.paragraph);
    const match = [...checked.rows.keys()]
      .filter(other => ["kind", "text", "before", "after"].every(key => other[key] === item[key]))
      .sort((a, b) => distance(a) - distance(b))[0];
    if (!match) return notify("고쳤거나 위치가 바뀌었어요. 목록을 새로 고쳤어요.");
    item = match;
    row = checked.rows.get(match);
  }
  const {section, paragraph, length, cell, movable} = item.at;
  const failed = "이 위치로 이동하지 못했어요. 문서에서 직접 찾아 주세요.";
  if (!movable) return notify(failed);
  results.querySelector("[aria-current]")?.removeAttribute("aria-current");
  row.setAttribute("aria-current", "true");
  row.scrollIntoView({block: "nearest"});
  try {
    const {focused, page} = await editor.focusTarget({kind:"body_paragraph", section, paragraph, charOffset:0, length});
    if (checked.run !== checkRun || !row.hasAttribute("aria-current")) return;
    if (!focused) return notify(failed);
    notify(cell ? `${page}쪽 표의 ${cellLabel(cell)}을 확인하세요.` : `${page}쪽으로 이동했어요.`);
  } catch {
    if (checked.run === checkRun) notify(failed);
  }
}

let busy = false,
  modified = false;
function updateControls() {
  const blocked = busy || aiWaiting;
  document.querySelectorAll("[data-action],[data-doc]").forEach((b) => {
    b.disabled = blocked || (b.hasAttribute("data-doc") && !editor);
  });
  $("undo").disabled = blocked || !receipt;
  $("chat-send").disabled = blocked || !aiReady();
  $("chat-input").disabled = $("ai-reset").disabled = $("auc-import").disabled = blocked;
  for (const el of document.querySelectorAll("#ai [data-cancel], #cover [data-cancel]")) el.disabled = blocked;
  for (const id of ["ai-form", "cover-form", "workspace"]) $(id).setAttribute("aria-busy", String(aiWaiting));
  $("cover-ai").disabled = blocked || !aiReady();
  $("ai-key-note").hidden = aiReady();
  $("md-save").disabled = blocked || !checked?.ok || checked.text !== $("md-text").value;
  $("save-file").disabled = blocked;
  $("apply").disabled = blocked || !proposal || (proposal.changes ? !proposal.changes.some(c => c.include) : proposal.text === proposal.command.replacement);
  $("filename").textContent = editor ? (modified ? "● " : "") + (file?.name || "새 문서.hwpx") : "";
  $("workspace").inert = blocked;
  checkPanel.inert = blocked;
}
function operation(fn) {
  return async () => {
    if (busy || aiWaiting) return;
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
const writingMotion = $("writing-motion");
writingMotion.checked = !matchMedia("(prefers-reduced-motion: reduce)").matches;
try {
  const saved = localStorage.getItem("writing-motion");
  if (saved !== null) writingMotion.checked = saved === "true";
} catch { /* Per-window preference when storage is disabled. */ }
$("chat-motion").checked = writingMotion.checked;
$("chat-motion").onchange = () => {
  writingMotion.checked = $("chat-motion").checked;
  writingMotion.onchange();
};
writingMotion.onchange = () => {
  $("chat-motion").checked = writingMotion.checked;
  try { localStorage.setItem("writing-motion", String(writingMotion.checked)); } catch {}
};

// Install the mask while the new frame is still hidden. Never block opening
// a valid document if Studio cannot provide the optional animation.
function prepareWriting(frame, hasCover) {
  return new Promise(resolve => {
    const {port1, port2} = new MessageChannel();
    const finish = () => {
      clearTimeout(timer);
      port1.close();
      resolve();
    };
    const timer = setTimeout(finish, 500);
    port1.onmessage = finish;
    const message = hasCover ? (writingMotion.checked ? "andomi-writing-body" : "andomi-show-body") : "andomi-writing";
    frame.contentWindow.postMessage(message, "http://studio.localhost", [port2]);
  });
}

// Keep the original editor and its Rust write target until loading succeeds.
async function load(data, kind, source = null, generation = null, hasCover = false) {
  const next = make("div", "surface staging");
  $("workspace").append(next);
  let candidate;
  try {
    const { connectStudio } = await import("./studio-host.js");
    candidate = await connectStudio(next);
    await candidate.loadFile(decode(data), source?.name || "새 문서.hwpx", { skipUnsavedGuard: true });
    if (generation !== null && generation !== aiGen) throw "cancelled";
    if (kind !== "transform") await invoke("docs_file_close", { acceptOpen: !!source });
  } catch {
    candidate?.destroy();
    next.remove();
    throw "studio";
  }
  if (hasCover) {
    // report_b keeps the cover in section 0. Position the caret before masking.
    try {
      await candidate.focusTarget({kind:"body_paragraph", section:1, paragraph:0, charOffset:0, length:0});
    } catch { /* Keep the document usable if navigation fails. */ }
  }
  if (kind === "markdown" && (hasCover || writingMotion.checked)) {
    try { await prepareWriting(next.querySelector("iframe"), hasCover); } catch { /* Optional effect. */ }
  }
  if (generation !== null && generation !== aiGen) {
    candidate.destroy();
    next.remove();
    // The backend has already detached the old write target.
    file = null;
    updateControls();
    return;
  }
  clearReport();
  editor?.destroy();
  surface?.remove();
  if (kind !== "transform" && generation === null) resetChat();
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
  const data = await invoke("docs_create", { markdown, form:null });
  await load(data, markdown === null ? "new" : "markdown");
  if (markdown !== null) autoCheck(data);
  $("md").close();
}
$("auc-import").onclick = operation(async () => {
  $("ai").close();
  if (!(await discard())) return;
  const gen = aiGen;
  const data = await invoke("docs_auc_import");
  if (gen !== aiGen) return;
  await load(data, "markdown");
  autoCheck(data);
  notify("auc-docs 검사 완료 · 이름, 연락처, 문서번호, 시행일자를 확인하고 저장하세요.");
});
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
  autoCheck(data, "save");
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
  proposal = {text: original, command: paragraphCommand(state, target, hashes)};
  void requestAI({ templateId: "polish", fields: {}, selection: original });
}
function paragraphCommand(state, target, hashes) {
  return {
    schemaVersion: 1,
    commandId: crypto.randomUUID(),
    target,
    ...hashes,
    expectedDocumentEpoch: state.documentEpoch,
    expectedChangeSeq: state.changeSeq,
    expectedDocumentSha256: state.documentSha256,
  };
}
async function exportCurrent(state) {
  return encode(await (state.format === "hwp" ? editor.exportHwp() : editor.exportHwpx()));
}
async function polishAll() {
  if (!aiReady()) throw "invalid_key";
  const gen = aiGen;
  notify("다듬을 본문 문단을 찾는 중…");
  const state = await editor.getDocumentState();
  const data = await exportCurrent(state);
  const targets = await invoke("docs_polish_targets", {data});
  if (gen !== aiGen) return;
  if (!targets.length) {
    notify("다듬을 문단이 없어요. 표·제어 요소·혼합 서식·○○·개인정보 의심·4,000자 초과 문단은 제외해요.");
    return autoCheck(data);
  }
  const ok = await ask("전체 문단을 다듬을까요?",
    `본문 ${targets.length}개를 AI에 한 문단씩 전송해요. 표·제어 요소·혼합 서식·○○·개인정보 의심·4,000자 초과 문단은 제외해요. 개인정보를 확인하세요. 변경은 비교 후 적용해요.`,
    "계속");
  if (ok && gen === aiGen) void requestAI({templateId:"polish", fields:{}}, {state, targets});
  else notify("전송하지 않았어요.");
}
async function collectChanges({state, targets}, gen) {
  const changes = [];
  for (const [i, [section, paragraph, original]] of targets.entries()) {
    text($("ai-progress"), `문단 다듬는 중… ${i + 1}/${targets.length}`);
    const {replacement} = await invoke("docs_ai_send", {
      templateId:"polish", fields:{}, selection:original,
    });
    if (gen !== aiGen) return;
    if (!replacement?.trim() || replacement.includes("○○")) throw "invalid_response";
    if (replacement !== original) changes.push({section, paragraph, original, replacement, include:true});
  }
  if (!changes.length) return notify("바뀐 문단이 없어요.");
  proposal = {changes, state, index:0};
  reviewChange(0);
}
function reviewChange(index) {
  proposal.index = index;
  const {changes} = proposal;
  const c = changes[index];
  $("review").hidden = false;
  $("previous-change").disabled = !index;
  $("next-change").disabled = index === changes.length - 1;
  text($("change-position"), `변경 ${index + 1}/${changes.length} · ${c.section + 1}구역 ${c.paragraph + 1}문단`);
  $("include-change").checked = c.include;
  text($("apply"), `선택한 ${changes.filter(item => item.include).length}개 바꾸기`);
  showChanges(c.original, c.replacement);
  updateControls();
}
$("previous-change").onclick = () => reviewChange(proposal.index - 1);
$("next-change").onclick = () => reviewChange(proposal.index + 1);
$("include-change").onchange = () => {
  proposal.changes[proposal.index].include = $("include-change").checked;
  reviewChange(proposal.index);
};

// Earlier replacements change adjacent hashes. Refresh evidence but keep
// the document fence chained to the original snapshot and our own receipts.
async function applyChanges({changes, state}, gen) {
  const selected = changes.filter(c => c.include);
  let done = 0;
  try {
    for (const {section, paragraph, original, replacement} of selected) {
      notify(`문단 적용 중… ${done + 1}/${selected.length}`);
      const data = await exportCurrent(state);
      const {text, length, ...hashes} = await invoke("docs_paragraph", {data, section, paragraph});
      if (gen !== aiGen) return;
      if (text !== original) throw "stale";
      const target = {kind:"body_paragraph", section, paragraph, charOffset:0, length};
      const result = await editor.applyTextCommand({...paragraphCommand(state, target, hashes), replacement});
      modified = true;
      if (gen !== aiGen) return;
      receipt = result;
      done++;
      state = {...state, changeSeq:result.afterChangeSeq, documentSha256:result.afterDocumentSha256};
    }
    notify(`${done}개 문단을 바꿨어요. 마지막 한 문단은 AI 메뉴에서 되돌릴 수 있어요.`);
  } catch {
    notify(`${selected.length}개 중 ${done}개 적용 후 중단했어요. 문서 내용을 확인하세요.`, true);
  } finally {
    if (done && gen === aiGen) {
      await refreshCheck(gen, state);
    }
  }
}
// Compare graphemes so a changed particle does not obscure the entire noun.
// Use word alignment for long passages and cap the LCS matrix at 2 MB.
function showChanges(original, replacement) {
  const granularity = original.length * replacement.length > 900000 ? "word" : "grapheme";
  const segmenter = new Intl.Segmenter("ko", { granularity });
  const segments = (s) => Array.from(segmenter.segment(s), (part) => part.segment);
  const a = segments(original), b = segments(replacement);
  const before = $("before"), after = $("after");
  before.replaceChildren();
  after.replaceChildren();
  const cols = b.length + 1;
  const size = (a.length + 1) * cols;
  if (size > 1000000) {
    before.append(make("del", "", original));
    after.append(make("ins", "", replacement));
  } else {
    const lengths = new Uint16Array(size);
    for (let i = a.length - 1; i >= 0; --i) {
      for (let j = b.length - 1; j >= 0; --j) {
        const k = i * cols + j;
        lengths[k] = a[i] === b[j] ? 1 + lengths[k + cols + 1] : Math.max(lengths[k + cols], lengths[k + 1]);
      }
    }
    let i = 0, j = 0;
    while (i < a.length || j < b.length) {
      const start = i, end = j;
      while ((i < a.length || j < b.length) && a[i] !== b[j]) {
        const k = i * cols + j;
        if (j === b.length || (i < a.length && lengths[k + cols] >= lengths[k + 1])) i++;
        else j++;
      }
      if (i > start) before.append(make("del", "", a.slice(start, i).join("")));
      if (j > end) after.append(make("ins", "", b.slice(end, j).join("")));
      if (i < a.length) {
        before.append(a[i++]);
        after.append(b[j++]);
      }
    }
  }
  $("unchanged").hidden = original !== replacement;
  if (!$("compare").open) $("compare").showModal();
  for (const box of [before, after]) {
    box.scrollTop = 0;
    const first = box.firstElementChild;
    if (first) box.scrollTop = first.getBoundingClientRect().top - box.getBoundingClientRect().top - 36;
  }
}
$("apply").onclick = operation(async () => {
  try {
    const gen = aiGen;
    if (proposal.changes) {
      const batch = proposal;
      $("compare").close();
      return await applyChanges(batch, gen);
    }
    const command = proposal.command;
    const frame = document.querySelector(".surface:not(.staging) iframe");
    const {port1, port2} = new MessageChannel();
    $("compare").close();
    await new Promise(resolve => {
      port1.onmessage = resolve;
      setTimeout(resolve, 200);
      frame?.contentWindow?.postMessage("andomi-before-apply", "http://studio.localhost", [port2]);
    });
    port1.close();
    if (gen !== aiGen) return;
    receipt = await editor.applyTextCommand(command);
    frame?.contentWindow?.postMessage("andomi-applied", "http://studio.localhost");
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
async function refreshCheck(gen, state) {
  clearReport();
  try {
    const data = await exportCurrent(state ?? await editor.getDocumentState());
    if (gen === aiGen) autoCheck(data, "ai");
  } catch {
    if (gen === aiGen) notify($("feedback").textContent + " 자동 점검에 실패했어요.");
  }
}
async function undo() {
  const gen = aiGen;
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
    if (gen !== aiGen) return;
    notify("다듬기 전 문단으로 되돌렸어요.");
    await refreshCheck(gen);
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
  if (askResolve || $("ai-abort").disabled) return;
  if (aiWaiting) $("ai-abort").click();
  if (busy) return;
  await close();
}
const actions = {
  check: operation(() => inspectDocument()),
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
  ai: () => { $("ai").showModal(); $("chat-input").focus(); },
  title: () => {
    $("cover").showModal();
    $("cover-title").focus();
  },
  polish: operation(polish),
  polishAll: operation(polishAll),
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
  requestAI({ templateId: "cover-title", fields: { title: $("cover-title").value.trim() } });
$("insert").onclick = operation(async () => {
  const c = coverArgs();
  if (c) await transform(c);
});
$("md-save").onclick = operation(() => create($("md-text").value));
$("save-file").onclick = operation(() => save(true));

function clearAll() {
  clearReport();
  aiGen++;
  finishAI();
  proposal = receipt = null;
  resetChat();
  settleAsk(false);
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
  const [current, rules] = await Promise.all([
    invoke("docs_status"),
    invoke("docs_rules"),
  ]);
  status = current;
  $("cover-date").value = seoulToday();
  if (!rules.logoAvailable) {
    $("cover-logo").checked = false;
    $("cover-logo").disabled = true;
  }
  $("cover-logo-note").hidden = !!rules.logoAvailable;
  text($("rules-note"), rules.warning ? "규칙 파일을 읽지 못해 기본 서식을 사용해요." : rules.name);
  updateControls();
  mdChanged();
  document.body.inert = false;
}
start().catch(() => {
  notify("편집기 연결에 실패했어요. 창을 다시 열어 주세요.", true);
  invoke("docs_close").catch(() => {});
});
