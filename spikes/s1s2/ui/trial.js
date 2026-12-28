"use strict";

const $ = id => document.getElementById(id);
const tabs = [...document.querySelectorAll("nav button[aria-controls]")];
const dialog = document.querySelector("dialog");
const bytes = value => new TextEncoder().encode(value).length;
const invoke = (name, args) => window.__TAURI__.core.invoke(name, args);
const errors = {
  update_network: "GitHub 릴리스를 확인할 수 없습니다.",
  update_signature: "업데이트 서명 또는 버전을 확인하지 못해 설치를 중단했습니다.",
  update_key: "이 빌드에는 업데이트 공개 키가 없습니다.",
  update_editor: "작업을 저장하고 편집기를 닫은 뒤 다시 시도하세요.",
  invalid_input: "입력한 값과 길이를 확인하세요.",
  invalid_envelope: "암호가 다르거나 파일을 열 수 없습니다.",
  locked: "잠금 상태입니다. 개인 암호를 입력하세요.",
  busy: "다른 작업을 처리 중입니다. 잠시 후 다시 시도하세요.",
  already_exists: "기존 데이터를 덮어쓸 수 없습니다. 저장 위치와 저장소 상태를 확인하세요.",
  cancelled: "작업을 취소했습니다.",
  storage_error: "저장소나 파일에 접근할 수 없습니다. 위치와 권한을 확인하세요.",
  gpt_storage: "ChatGPT 연결 정보를 읽을 수 없습니다. 설정에서 ChatGPT로 다시 로그인하거나 이 PC의 ChatGPT 연결을 해제하세요.",
  gpt_login: "ChatGPT 인증을 확인할 수 없습니다. 같은 계정으로 다시 로그인하세요.",
  gpt_plan: "이 계정이나 워크스페이스에서 ChatGPT 요금제를 사용할 수 없습니다. 요금제와 사용 권한을 확인하세요.",
  gpt_busy: "ChatGPT 요청이 잠시 많습니다. 잠시 후 다시 시도하세요.",
  gpt_limit: "ChatGPT 사용 한도에 도달했습니다. ChatGPT 설정에서 사용량과 앱별 한도를 확인하세요.",
  gpt_timeout: "로그인 대기 시간이 초과됐습니다. 브라우저 탭을 닫고 다시 시도하세요.",
  gpt_revoke: "이 PC에서 토큰을 삭제했지만 서버 해제를 확인하지 못했습니다. ChatGPT 설정에서 안도미 권한을 해제하세요.",
  login_cancelled: "로그인을 취소했습니다. 브라우저 탭을 닫아 주세요.",
  invalid_key: "안도미 설정에서 AI 연결을 확인하세요.",
  authentication: "AI 인증에 실패했습니다. 발급받은 키를 확인하세요.",
  provider_mismatch: "전송 대상이 바뀌어 요청을 중단했습니다. 현재 AI 연결을 확인하고 다시 보내세요.",
  gpt_switch: "ChatGPT 로그인은 됐지만 연결 정보 저장을 확인하지 못했습니다. AI 연결을 확인하고 다시 연결하세요.",
  exaone_day_limit: "EXAONE 하루 호출 한도에 도달했습니다. 한도가 초기화된 뒤 다시 시도하세요.",
  exaone_limit: "EXAONE 호출 한도에 도달했습니다. 이용량을 확인한 뒤 다시 시도하세요.",
  openai_quota: "OpenAI API 잔액이나 사용 한도를 확인하세요. ChatGPT 구독과 별도입니다.",
  openai_limit: "OpenAI API 호출 한도에 도달했습니다. ChatGPT 구독과 별도입니다.",
  gemini_limit: "Gemini API 호출 한도에 도달했습니다.",
  claude_limit: "Claude API 호출 한도에 도달했습니다.",
  rate_limit: "AI 서버가 혼잡합니다. 잠시 후 다시 시도하세요.",
  schedule_unclear: "일정으로 이해하지 못했어요. 예: 18일 13시 주간회의",
  connection: "AI 서버에 접속하지 못했습니다. 인터넷, 프록시, 보안 프로그램 설정을 확인하세요.",
  ai_timeout: "AI 응답을 기다리다 시간이 지났습니다. 잠시 후 다시 시도하세요.",
  stream_interrupted: "답변을 받는 도중 연결이 끊겼습니다. 다시 요청하세요.",
  ai_unavailable: "AI 서버가 혼잡하거나 일시적으로 응답할 수 없습니다. 잠시 후 다시 시도하세요.",
  ai_rejected: "AI 서비스가 요청을 거절했습니다. 입력 내용과 앱 버전을 확인하세요.",
  ai_redirect: "다른 주소로 연결되어 요청을 중단했습니다. 인터넷 로그인이나 프록시 설정을 확인하세요.",
  proxy_auth: "프록시 로그인이 필요합니다. 네트워크 관리자에게 문의하세요.",
  gpt_unsupported: "현재 ChatGPT 연결에서 지원하지 않는 요청입니다. 앱 업데이트를 확인하세요.",
  gpt_no_models: "이 계정에서 사용할 수 있는 ChatGPT 모델이 없습니다. 계정과 워크스페이스를 확인하세요.",
  token_limit: "답변 전에 토큰 한도에 도달했습니다. 글을 줄여 다시 시도하세요.",
  empty_reply: "AI가 빈 답변을 보냈습니다. 다시 시도하세요.",
  invalid_response: "지원하는 모델의 텍스트 답변을 받지 못했습니다. 응답 형식이나 크기를 확인하세요.",
  credential_error: "Windows 자격 증명 관리자에서 연결 정보를 저장하거나 확인하지 못했습니다. 잠시 후 다시 시도하세요.",
  verify_json: "키 확인 중 정상 JSON 응답을 받지 못했습니다. 네트워크 필터나 서비스 상태를 확인하세요.",
  unverified: "지금 키를 확인할 수 없습니다. 인터넷 연결을 확인하고 다시 시도하세요. 키는 저장하지 않았습니다.",
  key_format: "발급받은 EXAONE 키를 입력하세요.",
  key_rejected: "AI 서비스가 이 키를 인증하지 않았습니다. 발급받은 키를 다시 확인하세요. 키는 저장하지 않았습니다.",
  consent_required: "일정 전송 동의가 필요합니다. 다시 보내면 동의 창이 열립니다.",
  draft_input: "제목, 날짜, 시작 시각을 확인하세요. 종료 시각은 시작보다 늦어야 합니다.",
  draft_empty: "먼저 [내 일정]에서 일정 저장소를 만들어 주세요.",
  draft_locked: "일정이 잠겨 있어요. 개인 암호를 입력하고 [등록]을 다시 누르세요."
};
// Any failure of "키 삭제" may leave the key in Credential Manager.
const deleteFailed = "연결 정보가 이 PC에 남아 있을 수 있어요. 다시 해제해 주세요.";
let loggingIn = false;
let checking = false;
const legacy = {openai:"OpenAI", gemini:"Gemini", claude:"Claude"};
let state = "unknown";
let activeProvider = "exaone";
const providerName = () => !activeProvider ? "ChatGPT 연결 확인 필요" : activeProvider === "chatgpt" ? "ChatGPT 로그인" : legacy[activeProvider] ? legacy[activeProvider] + " (기존 API 키)" :
  $("provider").querySelector('[value="' + activeProvider + '"]').textContent;
let gptSaved = false;
$("provider").onchange = async () => {
  $("diagnosis").replaceChildren();
  $("key").value = "";
  const provider = $("provider").value;
  const api = provider === "exaone";
  for (const el of document.querySelectorAll('.guide, label[for="key"], #key')) el.hidden = !api;
  if (provider === "chatgpt") {
    checking = true;
    $("connect-help").textContent = "기본 브라우저에서 안도미를 허용하세요. 요청 내용은 OpenAI로 전송되며 ChatGPT 요금제 사용량에 포함됩니다. 인증 정보는 이 PC에 암호화해 저장합니다.";
    gptSaved = false;
    render();
    const connected = await invoke("chatgpt_connected").catch(error => error === "gpt_storage" ? "damaged" : false);
    if (provider !== $("provider").value) return;
    if (connected === "damaged") $("connect-help").textContent = errors.gpt_storage;
    gptSaved = Boolean(connected);
    checking = false;
    render();
    return;
  }
  checking = false;
  $("connect-help").textContent = "API 키를 확인한 뒤 이 Windows 계정의 자격 증명 관리자에 저장합니다. 이용 요금이 발생할 수 있어요.";
  render();
};
let keyStatus = "unknown";
let page = "home";
let importing = false;
let busy = false;
let calendarChanged = false;
let confirmAction;
let lastCompact;
let placementVersion = 0;
// Schedule consent: true once stored, otherwise asked before the first send.
let consent;
const panel = document.querySelector("main");

function orient({side,offset}) {
  if (!["left","right","top","bottom"].includes(side) || !Number.isFinite(offset)) return;
  document.body.dataset.side = side;
  document.body.style.setProperty("--offset", offset + "px");
}

function sizePanel(compact) {
  if (compact === lastCompact) return;
  lastCompact = compact;
  document.body.classList.toggle("compact", compact);
  const request = ++placementVersion;
  panel.classList.remove("appear");
  invoke("trial_bubble", {compact}).then(result => {
    if (request !== placementVersion) return;
    orient(result);
    panel.classList.add("appear");
  }).catch(() => { lastCompact = undefined; });
}

function closePanel() {
  if (dialog.open) return dismiss();
  clearProposal();
  clearAgenda();
  invoke("trial_close").catch(() => {
    forget();
    render();
    notice("닫지 못했습니다. 트레이에서 안도미를 종료하세요.", true);
  });
}
$("close").onclick = closePanel;
document.addEventListener("keydown", e => {
  if (e.key === "Escape" && !e.isComposing && !dialog.open) {
    e.preventDefault();
    closePanel();
  }
});

function notice(text = "", error = false) {
  $("feedback").textContent = text;
  $("feedback").classList.toggle("error", error);
}

function clearInputs() {
  for (const input of document.querySelectorAll("input:not(#draft input)")) input.value = "";
}

function clearAgenda() {
  clearInputs();
  $("items").replaceChildren();
  $("count").textContent = "";
  state = "unknown";
}

function clearProposal() {
  closeDraft();
  $("preview").textContent = "";
  $("safe").checked = false;
}

// Locking or closing only drops the schedule and proposal; the key stays saved
// in Windows Credential Manager, so keyStatus is left untouched here.
function forget() {
  clearAgenda();
  clearProposal();
  page = "home";
}

function render() {
  $("content").setAttribute("aria-busy", String(busy));
  $("feedback").classList.toggle("working", busy);
  const registered = keyStatus === "saved";
  const unlocked = state === "unlocked";
  const create = state === "empty";
  const blocked = importing && $("items").childElementCount > 0;
  const schedule = registered && (page === "agenda" || page === "transfer");
  const compact = registered && page === "home";
  sizePanel(compact);
  const pose = registered ? {proposal:"soccer",agenda:"soccer",transfer:"helmet",ai:"goggles"}[page] : "celebrate";
  const src = "sprites/app-" + (pose || "celebrate") + "@2x.png";
  if ($("pose").getAttribute("src") !== src) $("pose").src = src;
  $("caution").textContent = registered ? "자리를 비울 땐 잠가 주세요." : "시험용 자료만 사용하세요.";
  $("heading").textContent = registered
    ? {home:"무엇을 도와드릴까요?",proposal:"일정 확인",agenda:"내 일정",transfer:"백업 및 복원",ai:"설정"}[page]
    : "안녕하세요, 안도미예요!";
  $("home").hidden = !registered || page !== "home";
  $("menu").hidden = !registered || page === "home";
  $("lock").hidden = !registered;
  $("proposal").hidden = !registered || page !== "proposal";
  $("agenda").hidden = !schedule || !unlocked || page !== "agenda";
  $("transfer").hidden = !schedule || !unlocked || page !== "transfer";
  $("ai").hidden = registered && page !== "ai";
  $("settings-reminder").hidden = !registered;
  const target = $(page === "agenda" ? "agenda-reminder" : "settings-reminder");
  if ($("reminder-options").parentNode !== target) target.prepend($("reminder-options"));
  $("retry").hidden = keyStatus !== "unknown" && !(schedule && state === "unknown");
  $("access").hidden = !schedule || unlocked || state === "unknown";
  $("access-heading").textContent = create ? "이 PC에 일정 저장소 만들기" : "내 일정이 잠겨 있어요";
  $("access-note").textContent = create
    ? "Windows 계정 하나당 저장소 하나를 만듭니다. 긴 개인 암호를 정해 주세요. 암호는 복구할 수 없습니다. 백업을 불러오려면 먼저 빈 저장소를 만드세요."
    : "이 PC에서 정한 개인 암호로 잠금을 해제하세요.";
  $("confirm-group").hidden = !create;
  $("open").textContent = create ? "저장소 만들기" : "잠금 해제";
  $("import-mode").setAttribute("aria-pressed", String(importing));
  $("export-mode").setAttribute("aria-pressed", String(!importing));
  $("backup-inputs").hidden = blocked;
  $("repeat-group").hidden = importing;
  $("transfer-note").textContent = blocked
    ? "일정이 있어 복원할 수 없습니다. 다른 시험 PC의 빈 저장소에서 불러오세요."
    : importing ? "파일을 만들 때 정한 백업 암호를 입력하세요. 현재의 빈 저장소에 일정을 복원합니다."
    : "개인 암호와 다른 긴 백업 암호를 정하세요. 잊어버리면 이 파일을 열 수 없습니다.";
  $("transfer-file").textContent = importing ? "복원 안내 보기" : "새 백업 파일 저장";
  $("badge").textContent = {retired:"재연결 필요", none:"미등록", saved:"전송 대상 · " + providerName(), unknown:"확인 필요"}[keyStatus];
  $("key-note").textContent = registered
    ? "새 연결은 기존 연결을 교체합니다. 연결을 해제하면 일정도 잠깁니다. 별도로 저장된 API 키가 있으면 다시 동의한 뒤 그 키를 사용합니다."
    : keyStatus === "retired" ? "Claude·Gemini 계정 로그인 지원이 종료됐어요. ChatGPT 또는 EXAONE을 새로 연결해 주세요."
    : "AI를 연결하면 내 일정과 공문서 도우미를 사용할 수 있어요.";
  const gpt = $("provider").value === "chatgpt";
  $("save").textContent = gpt ? "ChatGPT로 계속" : "키 확인 및 저장";
  $("provider-progress").hidden = !checking || busy;
  $("provider").setAttribute("aria-busy", String(checking));
  $("login-cancel").hidden = !loggingIn;
  $("logout").textContent = gpt ? "ChatGPT 연결 해제" : "로그아웃";
  $("logout").hidden = !gpt || !gptSaved || activeProvider === "chatgpt" || loggingIn;
  $("save").hidden = loggingIn;
  $("diagnose").hidden = !gpt || loggingIn;
  $("test").hidden = $("delete").hidden = !registered || !activeProvider;
  if (registered && !activeProvider) {
    $("badge").textContent = "ChatGPT 연결 확인 필요";
    $("key-note").textContent = errors.gpt_storage;
  }
  for (const el of document.querySelectorAll("#menu, #lock, #content :is(button,input,textarea,select)")) el.disabled = busy;
  $("login-cancel").disabled = !loggingIn;
  $("save").disabled = busy;
  if (!$("draft").hidden) {
    $("draft-start").disabled = $("draft-end").disabled = busy || $("draft-allday").checked;
  }
}

function applyStatus(data, preserveDraft = false) {
  if (!data || !["empty","locked","unlocked"].includes(data.state) || !Array.isArray(data.items)) {
    clearAgenda();
    throw "storage_error";
  }
  if (preserveDraft && data.state === "unlocked") $("items").replaceChildren();
  else clearAgenda();
  state = data.state;
  if (state !== "unlocked") return;
  const list = document.createDocumentFragment();
  const today = new Intl.DateTimeFormat("sv-SE", {timeZone: "Asia/Seoul"}).format(new Date());
  const upcoming = data.items.slice().sort((a, b) => a.startAt.localeCompare(b.startAt))
    .filter(item => item.startAt.slice(0, 10) >= today);
  const shown = upcoming.slice(0, SHOWN);
  const rest = data.items.length - shown.length;
  $("more").hidden = rest === 0;
  $("more").textContent = `나머지 ${rest}개(지난 일정 포함)는 바탕화면 달력에서 볼 수 있어요.`;
  for (const item of shown) {
    const li = document.createElement("li");
    const time = document.createElement("time");
    time.dateTime = item.startAt;
    time.textContent = item.startAt.slice(0,16).replace("T", " ");
    const title = document.createElement("span");
    title.textContent = item.title;
    if (item.completed) title.style.textDecoration = "line-through";
    const toggle = document.createElement("button");
    toggle.textContent = item.completed ? "복원" : "완료";
    toggle.onclick = () => run(async () => {
      applyStatus(await invoke("schedule_complete", {id:item.id, completed:!item.completed}), true);
      return item.completed ? "일정을 복원했어요." : "완료했어요.";
    });
    li.append(time, title, toggle);
    list.append(li);
  }
  $("items").append(list);
  $("count").textContent = String(data.items.length);
  $("empty").hidden = data.items.length !== 0;
  if (data.items.length && !shown.length) {
    $("empty").hidden = false;
    $("empty").textContent = "다가오는 일정이 없습니다.";
  } else $("empty").textContent = "아직 등록한 일정이 없습니다.";
}
// The bubble shows only the next few entries; the calendar shows them all.
const SHOWN = 2;

async function run(action, progress = "처리 중…", failure) {
  if (busy) return;
  busy = true;
  // Supersede an in-flight silent reload and redo it once this command ends.
  if (refreshing) calendarChanged = true;
  refreshing = false;
  refreshVersion++;
  notice(progress);
  render();
  try {
    notice(await action());
  } catch (error) {
    if (error === "locked") forget();
    if (error === "credential_error") {
      // The saved key could not be written or read: show "확인 필요" and
      // the "상태 다시 확인" button until exaone_key_status answers again.
      forget();
      keyStatus = "unknown";
    }
    const known = typeof error === "string" && Object.hasOwn(errors, error);
    notice(failure ?? (known ? errors[error] : "요청을 처리할 수 없습니다. 이 창을 닫고 다시 열어 주세요."), true);
  } finally {
    busy = false;
    render();
    if (calendarChanged) refreshCalendarItems();
  }
}

// A calendar save can race a password, backup or schedule operation.
// Defer the reload until the current command finishes, keeping any draft.
// The reload is silent: it neither replaces the last result message nor
// disables inputs, and a user command started meanwhile supersedes it.
let refreshTimer;
let refreshVersion = 0;
let refreshing = false;
async function refreshCalendarItems() {
  clearTimeout(refreshTimer);
  calendarChanged = busy;
  if (busy || state !== "unlocked" || !["agenda","transfer"].includes(page)) return;
  const version = ++refreshVersion;
  const current = () => version === refreshVersion && !busy && state === "unlocked"
    && ["agenda","transfer"].includes(page);
  refreshing = true;
  try {
    const data = await invoke("trial_status");
    if (version === refreshVersion) refreshing = false;
    if (!current()) return;
    applyStatus(data, true);
    render();
  } catch (error) {
    if (version === refreshVersion) refreshing = false;
    if (!current()) return;
    if (error === "busy") {
      refreshTimer = setTimeout(refreshCalendarItems, 350);
      return;
    }
    if (error === "locked") forget();
    render();
    notice(Object.hasOwn(errors, error) ? errors[error] : "일정을 다시 불러오지 못했습니다.", true);
  }
}

async function applyKeyStatus(status) {
  if (!["none", "saved", "retired"].includes(status)) throw "storage_error";
  const next = status === "saved" ? await invoke("ai_provider").catch(error => {
    if (error === "gpt_storage") return null;
    throw error;
  }) : "exaone";
  if (activeProvider !== next) consent = undefined;
  activeProvider = next;
  $("provider").value = legacy[activeProvider] ? "exaone" : activeProvider ?? "chatgpt";
  $("provider").onchange();
  keyStatus = status;
}

async function keyRequest(command, args) {
  const status = await invoke("exaone_key_" + command, args);
  if (command === "save") consent = undefined;
  await applyKeyStatus(status);
}

function load() {
  run(async () => {
    await keyRequest("status");
    if (keyStatus !== "saved") return forget();
    if (page === "agenda" || page === "transfer") applyStatus(await invoke("trial_status"));
    if (page === "agenda") await loadRemind();
  }, "연결 상태 확인 중…");
}

function ask(heading, explanation, label, callback, message, needConsent = !!message) {
  $("question").textContent = heading;
  $("explain").textContent = explanation;
  $("accept").textContent = label;
  $("safe").checked = false;
  $("preview").textContent = message || "";
  $("preview").hidden = !message;
  $("consent").hidden = !needConsent;
  $("accept").disabled = needConsent;
  confirmAction = callback;
  dialog.showModal();
}
$("safe").onchange = () => { $("accept").disabled = !$("safe").checked; };
function dismiss() {
  confirmAction = undefined;
  $("preview").textContent = "";
  $("safe").checked = false;
  clearInputs();
  dialog.close();
}
$("cancel").onclick = dismiss;
dialog.oncancel = e => { e.preventDefault(); dismiss(); };
$("accept").onclick = () => {
  if (!confirmAction || (!$("consent").hidden && !$("safe").checked)) return;
  const action = confirmAction;
  confirmAction = undefined;
  dialog.close();
  $("preview").textContent = "";
  $("safe").checked = false;
  action();
};

async function withPassword(command, field, repeat, extra = {}) {
  const password = $(field).value;
  const confirmation = repeat ? $(repeat).value : undefined;
  clearInputs();
  if (!password.trim() || bytes(password) > 1024) throw "invalid_input";
  if (repeat && password !== confirmation) throw "mismatch";
  applyStatus(await invoke(command, {password, ...extra, ...(repeat ? {confirmation} : {})}));
}
errors.mismatch = "암호가 일치하지 않습니다. 두 칸에 같은 암호를 입력하세요.";

function go(next) {
  if (busy || dialog.open || keyStatus !== "saved") return;
  clearAgenda();
  closeDraft();
  page = next;
  importing = false;
  notice();
  render();
  $("content").scrollTop = 0;
  $("heading").focus({preventScroll:true});
  if (page === "transfer" || page === "agenda") load();
  if (page === "ai") refreshReminder(true);
}
for (const tab of tabs) tab.onclick = () => go(tab.getAttribute("aria-controls"));
$("docs").onclick = () => run(async () => {
  if (await invoke("docs_show") !== "ok") throw "hwp_failed";
}, "공문서 도우미를 열고 있어요…");
errors.hwp_failed = "공문서 도우미를 열 수 없어요. 잠시 후 다시 시도하세요.";
$("menu").onclick = () => go("home");
$("retry").onclick = load;

for (const id of ["password", "confirmation", "backup", "repeat", "draft-password", "key"]) {
  $(id).addEventListener("keydown", e => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (e.isComposing || e.keyCode === 229 || e.repeat || busy || dialog.open) return;
    if (id === "password" && state === "empty") return $("confirmation").focus();
    if (id === "backup" && !importing) return $("repeat").focus();
    const button = {backup:"transfer-file", repeat:"transfer-file", "draft-password":"draft-save", key:"save"};
    $(button[id] || "open").click();
  });
}

$("open").onclick = () => run(async () => {
  const create = state === "empty";
  await withPassword(create ? "trial_create" : "trial_unlock", "password", create ? "confirmation" : null);
  return create ? "일정 저장소를 만들었습니다." : "잠금을 해제했습니다.";
});
$("lock").onclick = () => run(async () => {
  forget();
  render();
  await invoke("trial_lock");
  forget();
  return "일정을 잠갔습니다. AI 연결은 유지됩니다.";
});

$("calendar").onclick = () => run(async () => {
  if (await invoke("calendar_show") !== "ok") throw "storage_error";
  return "날짜를 누르면 달력에 바로 저장할 수 있어요.";
});

$("add").onclick = () => run(async () => {
  const title = $("title").value.trim();
  const start = $("start").value;
  // Inputs are disabled during IPC, so check date bounds explicitly.
  if (!title || bytes(title) > 512 || !/^\d{4}-\d\d-\d\dT\d\d:\d\d$/.test(start)
      || start < $("start").min || start > $("start").max) throw "invalid_input";
  applyStatus(await invoke("trial_add", {title, startAt: start + ":00+09:00"}));
  return "일정을 저장했습니다.";
});

for (const mode of ["import","export"]) $(mode + "-mode").onclick = () => {
  importing = mode === "import";
  clearInputs();
  notice();
  render();
};
$("transfer-file").onclick = () => {
  if (!importing) return run(async () => {
    await withPassword("trial_export", "backup", "repeat");
    return "새 백업 파일을 저장했습니다.";
  });
  ask("빈 저장소에 복원할까요?", "선택한 백업의 일정을 이 PC에 저장합니다. 원본 백업은 유지됩니다.", "파일 선택 후 복원", () => run(async () => {
    await withPassword("trial_import", "backup", null, {confirmed:true});
    page = "agenda";
    return "일정을 복원했습니다.";
  }));
};
$("update").onclick = () => run(async () => {
  const result = await invoke("update_check");
  if (!result.latest) return "공개된 정식 릴리스가 없어요.";
  if (!result.newer) return "최신 버전입니다. (" + result.current + ")";
  ask("안도미 " + result.latest + " 설치", "현재 " + result.current + "입니다. 문서를 저장하고 편집기를 닫아 주세요. 서명 확인 후 설치 프로그램을 열고 앱을 종료합니다.", "다운로드 및 설치",
    () => run(() => invoke("update_install", {version:result.latest}), "다운로드 및 서명 확인 중…"));
  return "";
}, "GitHub에서 확인 중…");
$("login-cancel").onclick = () => invoke("account_cancel").catch(() => notice("취소 요청에 실패했습니다.", true));
$("logout").onclick = () => disconnectGPT(false);
$("save").onclick = () => run(async () => {
  const provider = $("provider").value;
  if (provider === "chatgpt") {
    loggingIn = true;
    render();
    notice("기본 브라우저에서 로그인을 마쳐 주세요. 최대 5분간 기다립니다.");
    try {
      await invoke("account_action", {provider, action:"login"});
    } catch (error) {
      if (error === "gpt_switch") {
        consent = undefined;
        await keyRequest("status");
      }
      throw error;
    } finally {
      loggingIn = false;
      render();
    }
    notice("로그인 상태를 확인하고 있어요…");
    consent = undefined;
    await applyKeyStatus("saved");
    if (activeProvider !== "chatgpt") throw "gpt_switch";
    clearProposal();
    page = "home";
    return providerName() + " 계정에 연결했어요.";
  }
  const key = $("key").value.trim();
  clearInputs();
  if (!/^[!-~]{1,1024}$/.test(key) || key === "PENDING_USER_INPUT") throw "key_format";
  try {
    await keyRequest("save", {key, provider:$("provider").value});
  } catch (error) {
    // Could not reach provider: keep the masked key so "다시 시도" is one click.
    if (["unverified","exaone_limit","exaone_day_limit","rate_limit","verify_json","ai_timeout","connection","ai_unavailable","stream_interrupted","proxy_auth","ai_redirect"].includes(error)) $("key").value = key;
    throw error === "invalid_key" ? "key_rejected" : error;
  }
  clearProposal();
  if (activeProvider === "chatgpt") {
    return "EXAONE 키를 저장했습니다. 로그인 중에는 ChatGPT로 전송합니다. 키를 사용하려면 ChatGPT 연결을 해제하세요.";
  }
  page = "home";
  return "키를 확인하고 이 PC에 저장했어요 · 다음 실행부터 자동으로 불러옵니다.";
}, "AI 연결을 확인하고 있어요…");
function disconnectGPT(linked) {
  ask("ChatGPT 연결을 해제할까요?", "이 PC의 안도미에서 ChatGPT 인증 정보를 삭제합니다." + (linked ? " 일정도 잠깁니다. 별도로 저장된 API 키가 있으면 다시 동의한 뒤 그 키를 사용합니다." : ""), "연결 해제", () => run(async () => {
    if (linked) {
      await keyRequest("delete", {provider:"chatgpt"});
      forget();
    }
    try {
      await invoke("account_action", {provider:"chatgpt", action:"logout"});
    } finally {
      consent = undefined;
      await keyRequest("status");
    }
    return "ChatGPT 연결을 해제했습니다." + (keyStatus === "saved" ? " 현재 전송 대상은 " + providerName() + "입니다." : "");
  }, "ChatGPT 연결 해제 중…"));
}
$("delete").onclick = () => {
  if (activeProvider === "chatgpt") return disconnectGPT(true);
  clearInputs();
  ask("AI 연결을 해제할까요?", "이 PC의 안도미 연결 정보를 삭제하고 일정을 잠급니다. 계정 로그아웃은 별도 버튼을 사용하세요.", "연결 해제", () => run(async () => {
    await keyRequest("delete");
    forget();
    return "연결을 해제하고 일정을 잠갔습니다.";
  }, undefined, deleteFailed));
};
$("diagnose").onclick = () => {
  ask("ChatGPT 연결을 진단할까요?", "인증을 갱신하고 모델 목록을 확인한 뒤 “연결 확인용입니다. 안녕하세요 라고만 답하세요.”를 보냅니다. 요금제 사용량에 포함됩니다.", "진단 시작", () => run(async () => {
    const report = $("diagnosis");
    report.replaceChildren();
    const results = await invoke("chatgpt_diagnose", {confirmed:true});
    const steps = ["토큰 갱신", "모델 목록", "짧은 응답"];
    for (const [index, code] of results.entries()) {
      const line = document.createElement("div");
      const reason = Object.hasOwn(errors, code) ? errors[code] : errors.invalid_response;
      line.textContent = steps[index] + " · " + (code === "ok" ? "성공" : code === "skipped" ? "건너뜀" : reason);
      report.append(line);
    }
    return results.every(code => code === "ok") ? "ChatGPT 연결에 성공했습니다." : "연결 진단 결과를 확인하세요.";
  }, "ChatGPT 연결을 진단하고 있어요…"));
};
$("test").onclick = () => {
  clearInputs();
  ask(providerName() + "에 연결 확인 요청을 보낼까요?", "다음 문장만 보냅니다. “연결 확인용입니다. 안녕하세요 라고만 답하세요.”", "전송 및 확인", () => run(async () => {
    if (await invoke("exaone_test", {confirmed:true}) !== "ok") throw "invalid_response";
    return "AI 연결에 성공했습니다.";
  }, "AI 응답을 기다리는 중…"));
};
$("guide").onclick = () => run(async () => {
  clearInputs();
  $("address").hidden = true;
  try {
    await invoke("exaone_open_guide");
  } catch (error) {
    // Only when the default browser could not be opened, show the fixed
    // address as selectable text. The WebView itself never navigates.
    $("address").hidden = false;
    throw error;
  }
  return "기본 브라우저에서 EXAONE 안내 페이지를 열었어요. 발급받은 키를 아래에 붙여 넣으세요.";
});

async function withConsent(message, next) {
  if (!activeProvider) {
    await keyRequest("status");
    if (!activeProvider) return notice(errors.gpt_storage, true);
  }
  if (consent !== true) {
    busy = true;
    render();
    notice("AI 동의 확인 중…");
    let stored = false;
    try { stored = await invoke("ai_consent_status", {provider:activeProvider}) === true; } catch { stored = false; }
    busy = false;
    render();
    notice();
    if (!stored) return askConsent(message, next);
    consent = true;
  }
  ask("일정을 " + providerName() + "에 보낼까요?", "아래 문장에서 일정을 추출합니다.", "보내기", () => next(message), message, false);
}

function askConsent(message, next) {
  ask("AI 사용 전에 한 번만 확인해 주세요",
    "일정과 공문서 AI 대화, 요청한 제목·문단은 " + providerName() + "에 전송됩니다. 동의는 이 PC에 저장되어 공문서 요청은 다음부터 바로 전송됩니다.",
    "동의하고 보내기", async () => {
      await run(async () => {
        if (await invoke("ai_consent_save", {agreed: true, provider:activeProvider}) !== true) throw "storage_error";
        consent = true;
      });
      if (consent === true) next(message);
    }, message, true);
}

function quickSchedule() {
  if (busy || dialog.open) return;
  const message = $("quick").value.trim();
  if (!message || [...message].length > 200) return;
  withConsent(message, text => run(async () => {
    let draft;
    try {
      draft = await invoke("exaone_schedule", {message: text, provider:activeProvider});
    } catch (error) {
      if (error === "consent_required") consent = undefined;
      throw error;
    }
    if (!draft || typeof draft !== "object") throw "invalid_response";
    $("quick").value = "";
    clearAgenda();
    page = "proposal";
    openDraft(draft);
    return "일정 내용을 확인하고 [등록]을 누르세요.";
  }, "AI 서비스가 일정을 읽고 있습니다…"));
}
$("quick-go").onclick = quickSchedule;
$("quick").addEventListener("keydown", e => {
  if (e.key !== "Enter" || e.isComposing || e.keyCode === 229) return;
  e.preventDefault();
  if (!e.repeat) quickSchedule();
});

// Schedule proposal from quick entry. Nothing is saved until [등록].
const str = v => typeof v === "string" ? v : "";
function openDraft(d) {
  $("draft-title").value = str(d.title).slice(0, 100);
  $("draft-date").value = /^\d{4}-\d\d-\d\d$/.test(str(d.date)) ? d.date : "";
  $("draft-allday").checked = d.allDay === true;
  $("draft-start").value = /^\d\d:\d\d$/.test(str(d.start)) ? d.start : "";
  $("draft-end").value = /^\d\d:\d\d$/.test(str(d.end)) ? d.end : "";
  $("draft-password").value = "";
  $("draft-unlock").hidden = state !== "locked";
  $("draft").hidden = false;
  render();
  $("draft-title").focus();
  // Ask for the password up front when the schedule store is locked.
  invoke("trial_status").then(view => {
    if (view && !$("draft").hidden) $("draft-unlock").hidden = view.state !== "locked";
  }).catch(() => {});
}
function closeDraft() {
  $("draft").reset();
  $("draft").hidden = true;
  $("draft-password").value = "";
}
$("draft-allday").onchange = render;
$("draft-cancel").onclick = () => {
  go("agenda");
};
$("draft").onsubmit = e => {
  e.preventDefault();
  const title = $("draft-title").value.trim();
  const date = $("draft-date").value;
  const allDay = $("draft-allday").checked;
  const start = allDay ? "00:00" : $("draft-start").value;
  const end = allDay ? "" : $("draft-end").value;
  const full = title + (allDay ? " (종일)" : end ? ` (~${end})` : "");
  run(async () => {
    if (!title || [...title].length > 100 || bytes(full) > 512 || !/^\d{4}-\d\d-\d\d$/.test(date)
        || !/^\d\d:\d\d$/.test(start) || (end && end <= start)) throw "draft_input";
    let view = await invoke("trial_status");
    if (view.state === "empty") throw "draft_empty";
    if (view.state === "locked") {
      const password = $("draft-password").value;
      $("draft-password").value = "";
      $("draft-unlock").hidden = false;
      if (!password) throw "draft_locked";
      if (bytes(password) > 1024) throw "invalid_input";
      view = await invoke("trial_unlock", {password});
    }
    // The same command and store as [내 일정] > 추가; the calendar refreshes.
    view = await invoke("trial_add", {title: full, startAt: date + "T" + start + ":00+09:00"});
    closeDraft();
    page = "agenda";
    applyStatus(view);
    return "일정을 등록했어요. 바탕화면 달력에도 바로 보여요.";
  }, "일정 등록 중…");
};

const remindLabel = m => m === 0 ? "시작 시각에" : m === 60 ? "1시간 전에" : m + "분 전에";
const koreaTime = new Intl.DateTimeFormat("ko-KR", {
  timeZone:"Asia/Seoul", month:"numeric", day:"numeric", hour:"2-digit", minute:"2-digit",
  second:"2-digit", hourCycle:"h23"
});
async function refreshReminder(syncChoice = false) {
  if (page !== "ai" || keyStatus !== "saved") return;
  try {
    const {minutes,count,next,checked,failure} = await invoke("reminder_status");
    if (page !== "ai") return;
    if (syncChoice) $("remind").value = minutes == null ? "" : String(minutes);
    const time = t => t == null ? "없음" : koreaTime.format(t*1000);
    $("reminder-status").textContent = [
      minutes == null ? "알리지 않음" : remindLabel(minutes), "대기 " + count + "건",
      "다음 " + time(next), "마지막 검사 " + time(checked), "마지막 실패 " + (failure || "없음")
    ].join(" · ");
  } catch {
    $("reminder-status").textContent = "알림 상태를 읽지 못했어요.";
  }
}
setInterval(refreshReminder, 5000);
$("reminder-test").onclick = () => run(async () => {
  await invoke("reminder_test");
  return "시험 말풍선과 Windows 알림음을 확인해 주세요.";
}, "알림 시험 중…", "시험 알림을 표시하지 못했어요.").then(() => refreshReminder());

async function loadRemind() {
  const minutes = await invoke("reminder_get");
  $("remind").value = minutes == null ? "" : String(minutes);
  await refreshReminder();
}
$("remind").onchange = () => {
  const value = $("remind").value;
  run(async () => {
    const minutes = await invoke("reminder_set", {minutes: value === "" ? null : Number(value)});
    $("remind").value = minutes == null ? "" : String(minutes);
    return minutes == null ? "일정 알림을 껐어요." : `일정 시작 ${remindLabel(minutes)} 말풍선으로 알려 드릴게요.`;
  }, undefined, "알림 설정을 저장하지 못했습니다.").then(() => loadRemind().catch(() => {}));
};
window.addEventListener("pagehide", forget);
Promise.allSettled([
  window.__TAURI__.event.listen("ai://retry", ({payload: ms}) => {
    if (busy) notice(ms ? Math.ceil(ms / 1000) + "초 후 자동으로 다시 시도합니다…" : "다시 요청하는 중…");
  }, {target: {kind: "WebviewWindow", label: "trial"}}),
  window.__TAURI__.event.listen("calendar://changed", refreshCalendarItems,
    {target: {kind: "WebviewWindow", label: "trial"}}),
  window.__TAURI__.event.listen("trial://bubble", e => orient(e.payload)),
  window.__TAURI__.event.listen("trial://home", () => go("home")),
  window.__TAURI__.event.listen("trial://agenda", () => go("agenda"))
]).then(() => { load(); });
