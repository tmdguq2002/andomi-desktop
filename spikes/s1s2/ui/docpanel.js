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

const DESTINATION = "등록한 AI 서비스";
const MD_LIMIT = 20000;
const errors = {
  file_changed: "원본이 바뀌었어요. 다른 이름으로 저장해 주세요.",
  stale: "편집 내용이 달라졌어요. 문단을 다시 확인해 주세요.",
  target_unsupported: "서식이 한 가지인 본문 문단 하나에 커서를 놓거나 문단 전체를 선택하세요.",
  studio: "편집기를 열지 못했어요. 오프라인 번들과 문서 형식을 확인하세요.",
  too_large: "한 번에 처리하기에 너무 커요. 나눠서 해 주세요.",
  auc_content: "첫 줄에 # 제목을 쓰고 본문을 입력해 주세요. 조직도는 원본 서식을 해제한 뒤 열 수 있어요.",
  auc_windows: "auc-docs JSON 가져오기는 Windows에서 사용할 수 있어요.",
  auc_size: "auc-docs JSON 파일은 256 KiB까지 가져올 수 있어요.",
  auc_read: "선택한 JSON 파일을 읽을 수 없어요. 파일 위치와 읽기 권한을 확인하세요.",
  auc_privacy: "개인정보 검사에 걸렸어요. 이름·전화·이메일을 자리표시로 바꿔 주세요.",
  auc_json: "auc-docs용 JSON 내용과 문서 종류를 확인하세요.",
  auc_pages: "요지가 한 장을 넘어요. 내용을 줄이거나 사진 칸을 빼 주세요.",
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
  gpt_login: "ChatGPT 인증을 확인할 수 없습니다. 같은 계정으로 다시 로그인하세요.",
  gpt_plan: "이 계정이나 워크스페이스에서 ChatGPT 요금제를 사용할 수 없습니다. 요금제와 사용 권한을 확인하세요.",
  gpt_limit: "ChatGPT 사용 한도에 도달했습니다. ChatGPT 설정에서 사용량과 앱별 한도를 확인하세요.",
  cli_missing: "설치 필요 · CLI 설치 후 PATH를 확인하고 안도미를 다시 시작하세요.",
  cli_login: "CLI에서 구독 또는 Google 계정으로 로그인한 뒤 다시 연결하세요. API 키 로그인은 지원하지 않습니다.",
  cli_failed: "CLI 요청 실패 · 지원 버전, 계정 이용 한도와 네트워크를 확인하세요.",
  cli_timeout: "CLI 응답 시간이 초과됐습니다. 로그인 상태와 연결을 확인하세요.",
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
  resetQuestions();
}
function currentTemplate() {
  return templates.find((t) => t.id === $("ai-template").value);
}
// Answers stay local. Only the reviewed snapshot travels with the one-use preview.
let step = -1;
let answers = {};
let revising = false;
let draftForm = null;
const layoutNames = { yoji: "요지", report: "결과서 A형", report_b: "결과서 B형", gongmun: "공문서" };

function recommend(t, a) {
  const facts = [a.subject, a.overview, a.results].join(" ");
  if (t.id === "result") {
    if (/대외|협의회|타 기관|외부|공단|시청/.test(facts)) return ["B형", "대외 회의로 보여 요약 상자와 안건별 구성을 권해요."];
    if (/복수|여러 안건|[2-9두]개?\s*안건|안건\s*2|제2호|(?:^|\n)2[.)]/.test(facts))
      return ["B형", "안건이 여럿이라 요약 상자와 안건별 구성을 권해요."];
    return ["A형", "내부 보고에 맞춰 목적 한 문장과 보라색 대제목을 권해요."];
  }
  if (t.id === "gongmun") {
    const internal = a.to?.split(",").every(v => /(팀|부|처|실|본부|센터|부서)장?$/.test(v.trim()));
    if (internal && !/점검|지시|시행|전사/.test(a.subject + a.content) && a.dept && a.dept !== "○○")
      return [a.dept.replace(/장$/, "") + "장", "내부 부서 간 협조 요청으로 보여 부서장 명의를 권해요."];
    return ["안양도시공사사장", "대외 발송·공사 차원 시행은 사장 명의를 사용해요. 내부 협조라면 부서장으로 바꿔 주세요."];
  }
  return ["", a.table ? "표가 있는 요지는 160% 줄 간격을 사용해요." : "글 중심 요지는 200% 줄 간격을 사용해요."];
}
function resolvedForm() {
  const t = currentTemplate();
  const fields = { ...answers };
  const [suggestion] = recommend(t, fields);
  if (t.id === "result") fields.style ||= suggestion;
  if (t.id === "gongmun") fields.sender ||= suggestion;
  const kind = t.id === "result" ? (fields.style === "B형" ? "report_b" : "report") : t.id;
  if (kind !== "report_b") delete fields.subtitle;
  return { kind, fields };
}
function questions() {
  const { kind } = resolvedForm();
  return currentTemplate().fields.filter(f => f.id !== "subtitle" || kind === "report_b");
}
function hintFor(id, form) {
  const b = form.kind === "report_b";
  return ({
    subject: "문서 첫 줄과 표지에 쓰일 제목이에요.",
    style: recommend(currentTemplate(), answers)[1],
    sender: recommend(currentTemplate(), answers)[1],
    intro: b ? "남색 제목 아래 요약 상자에 들어가요." : "제목 아래 목적 칸에 들어가요.",
    label: "기본은 ‘개  요’예요. 현황이나 추진계획으로 바꿀 수 있어요.",
    approval: "직위만 / 로 구분해 최대 4칸에 넣어요.",
    cooperation: "직위만 / 로 구분해 최대 " + (form.kind === "gongmun" ? 3 : 6) + "칸에 넣어요.",
    photo: b ? "‘필요’를 입력하면 2×2 사진대지를 넣어요." : form.kind === "yoji" ? "두 칸의 설명은 / 로 구분해 주세요." : "사진대지 아래에 설명을 넣어요.",
    attachments: "문서명과 부수를 한 줄에 하나씩 적어 주세요. 부수를 생략하면 1부로 표시해요.",
    table: "비교할 항목과 값을 적어 주세요. 생성된 표는 초안에서 수정할 수 있어요.",
  })[id] || "";
}
function showStep(index) {
  const t = currentTemplate();
  if (!t) return updateControls();
  step = index;
  const fields = questions();
  const f = fields[step];
  const form = resolvedForm();
  const box = $("ai-fields");
  box.replaceChildren();
  $("ai-kind").hidden = step !== -1;
  $("ai-back").hidden = $("ai-reset").hidden = step < 0;
  text($("ai-back"), revising ? "수정 취소" : "이전");
  $("ai-next").hidden = step === fields.length;
  $("ai-preview").hidden = step !== fields.length;
  text($("ai-step"), step < 0 ? "문서 선택" : step === fields.length ? "최종 확인" : t.title + " · " + (step+1) + " / " + fields.length);
  text($("form-guide"), "");
  if (step < 0) {
    text($("ai-question"), "어떤 문서로 만들까요?");
    text($("form-guide"), "요지는 한 장 요약, 결과서는 표지와 본문, 공문서는 시행문으로 만들어요.");
  } else if (f) {
    text($("ai-question"), f.question);
    text($("form-guide"), hintFor(f.id, form));
    const choices = {style:["자동", "A형", "B형"], disclosure:["미정", "공개", "부분공개", "비공개"]}[f.id];
    const input = document.createElement(choices ? "select" : f.kind === "text" ? "textarea" : "input");
    if (choices) {
      for (const [i, name] of choices.entries()) {
        const label = !i && f.id === "style" ? "자동 · " + recommend(t, answers)[0] : name;
        input.add(new Option(label, i ? name : ""));
      }
    } else {
      input.maxLength = f.max;
      if (f.kind === "text") input.rows = 5;
      if (f.id === "sender") input.placeholder = form.fields.sender;
    }
    input.id = "ai-answer";
    input.dataset.field = f.id;
    input.value = answers[f.id] || "";
    input.setAttribute("aria-required", String(f.required));
    input.setAttribute("aria-describedby","ai-question form-guide");
    input.spellcheck = false;
    const label = make("label", "", f.label + (f.required ? " · 필수" : " · 선택"));
    label.htmlFor = input.id;
    box.append(label, input);
    input.focus();
    text($("ai-next"), revising ? "수정 완료" : step === fields.length - 1 ? "답변 확인" : "다음");
  } else {
    text($("ai-question"), "이렇게 쓰겠습니다");
    const auto = recommend(t, answers);
    const override = (answers.style || answers.sender) && (answers.style || answers.sender) !== auto[0];
    text($("form-guide"), layoutNames[form.kind] + " · " + (override ? "직접 지정한 값을 사용해요." : auto[1]));
    for (const [i, field] of fields.entries()) {
      const row = make("button", "answer-row");
      row.type = "button";
      row.append(make("strong","",field.label),make("span","",form.fields[field.id] || "미입력"),make("small","","수정"));
      row.onclick = () => {
        revising = true;
        showStep(i);
      };
      box.append(row);
    }
    $("ai-preview").focus({preventScroll:true});
  }
  if (step < 0) text($("ai-next"), "시작");
  $("ai").scrollTop = 0;
  updateControls();
}
function resetQuestions() {
  answers = {};
  revising = false;
  showStep(-1);
}
$("ai-template").onchange = resetQuestions;
$("ai-reset").onclick = async () => {
  if (await ask("다시 시작할까요?", "지금까지 입력한 양식 답변을 비웁니다. 편집 중인 문서와 받은 초안은 유지해요.", "다시 시작"))
    resetQuestions();
};
$("ai-back").onclick = () => {
  if (revising) {
    revising = false;
    return showStep(questions().length);
  }
  const input = $("ai-answer");
  if (input) answers[input.dataset.field] = input.value.trim();
  showStep(step - 1);
};
$("ai-form").onsubmit = async (e) => {
  e.preventDefault();
  if (preparing || aiWaiting || preview || !aiReady()) return;
  if (step < 0) return showStep(0);
  const f = questions()[step];
  if (f) {
    const input = $("ai-answer");
    const value = input.value.trim();
    let error = "";
    if (f.required && !value) error = "필수 답변을 입력해 주세요.";
    if (f.id === "approval" && value.split(/[,/]/).length > 4) error = "결재선은 최대 4칸이에요.";
    if (f.id === "cooperation" && value.split(/[,/]/).length > (currentTemplate().id === "gongmun" ? 3 : 6))
      error = "협조 직위 수를 줄여 주세요.";
    if (/\b[\w.+-]+@[\w.-]+\.[a-z]{2,}|(?:01[016789]|0\d{1,2})[-. ]?\d{3,4}[-. ]?\d{4}/i.test(value))
      error = "전화번호와 이메일은 지우고 편집기에서 직접 채워 주세요.";
    if (error) {
      input.setCustomValidity(error);
      input.reportValidity();
      input.oninput = () => input.setCustomValidity("");
      return;
    }
    const previous = resolvedForm().kind;
    answers[f.id] = value;
    if (revising) {
      revising = false;
      const next = questions();
      // An edited answer may introduce the B-only subtitle question.
      const subtitle = next.findIndex(field => field.id === "subtitle");
      return showStep(previous !== "report_b" && subtitle >= 0 ? subtitle : next.length);
    }
    return showStep(step + 1);
  }
  const form = resolvedForm();
  const gen = aiGen;
  if ($("md-text").value.trim() && !(await ask("마크다운 초안을 바꿀까요?",
    "응답을 받으면 이전 마크다운 입력을 대체해요. 편집 중인 문서는 그대로 유지해요.", "계속"))) return;
  if (gen === aiGen) await requestPreview({templateId: currentTemplate().id, fields: form.fields}, "template", $("ai-preview"), form);
};
function setDraftForm(form) {
  draftForm = form;
  $("md-layout").hidden = !form;
  $("md-auc").checked = !!form;
  text($("md-layout-name"), form ? layoutNames[form.kind] + " 원본 서식 적용" : "");
  const tip = form?.kind === "gongmun"
    ? "수신·경유·항목 번호·붙임·끝 표시·발신명의는 자동으로 들어가요. 본문에 중복된 부분은 지워 주세요."
    : "표지와 머리글은 답변으로 채워요. 이름·연락처 등은 편집기에서 직접 적어 주세요.";
  text($("md-local"), form ? "첫 줄은 # 제목으로 유지해 주세요. " + tip : "");
}

async function requestPreview(args, purpose, opener, form = null) {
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
    openConfirm(r, purpose, opener, form);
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

function openConfirm(r, purpose, opener, form) {
  const secs = Number.isFinite(r.expiresInSec) && r.expiresInSec > 0 ? r.expiresInSec : 120;
  preview = { id: r.previewId, purpose, opener, form, expiresAt: Date.now() + secs * 1000 };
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
  const { id, purpose, form } = preview;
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
      showChanges(proposal.text, result.replacement);
    } else {
      setDraftForm(form);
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
  $("ai-next").disabled = $("ai-preview").disabled = blocked || !aiReady() || !currentTemplate();
  $("cover-ai").disabled = blocked || !aiReady();
  $("ai-key-note").hidden = aiReady();
  $("md-save").disabled = blocked || !checked?.ok || checked.text !== $("md-text").value;
  $("save-file").disabled = blocked;
  $("apply").disabled = blocked || !proposal || proposal.text === proposal.command.replacement;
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
const writingMotion = $("writing-motion");
writingMotion.checked = !matchMedia("(prefers-reduced-motion: reduce)").matches;
try {
  const saved = localStorage.getItem("writing-motion");
  if (saved !== null) writingMotion.checked = saved === "true";
} catch { /* Per-window preference when storage is disabled. */ }
writingMotion.onchange = () => {
  try { localStorage.setItem("writing-motion", String(writingMotion.checked)); } catch {}
};

// Install the mask while the new frame is still hidden. Never block opening
// a valid document if Studio cannot provide the optional animation.
function prepareWriting(frame) {
  return new Promise(resolve => {
    const {port1, port2} = new MessageChannel();
    const finish = () => {
      clearTimeout(timer);
      port1.close();
      resolve();
    };
    const timer = setTimeout(finish, 500);
    port1.onmessage = finish;
    frame.contentWindow.postMessage("andomi-writing", "http://studio.localhost", [port2]);
  });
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
  if (kind === "markdown" && writingMotion.checked) {
    try { await prepareWriting(next.querySelector("iframe")); } catch { /* Optional effect. */ }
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
  const form = markdown !== null && $("md-auc").checked ? draftForm : null;
  const gen = aiGen;
  const data = await invoke("docs_create", { markdown, form });
  if (form && gen !== aiGen) return;
  await load(data, markdown === null ? "new" : "markdown");
  if (form) resetQuestions();
  $("md").close();
}
$("auc-import").onclick = operation(async () => {
  $("ai").close();
  if (!(await discard())) return;
  const gen = aiGen;
  const data = await invoke("docs_auc_import");
  if (gen !== aiGen) return;
  await load(data, "markdown");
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
  $("compare").showModal();
  for (const box of [before, after]) {
    box.scrollTop = 0;
    const first = box.firstElementChild;
    if (first) box.scrollTop = first.getBoundingClientRect().top - box.getBoundingClientRect().top - 36;
  }
}
$("apply").onclick = operation(async () => {
  try {
    const command = proposal.command;
    const gen = aiGen;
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
  setDraftForm(null);
  resetQuestions();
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
