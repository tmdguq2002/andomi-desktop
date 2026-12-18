"use strict";

const $ = id => document.getElementById(id);
const tabs = [...document.querySelectorAll("nav button[aria-controls]")];
const dialog = document.querySelector("dialog");
const bytes = value => new TextEncoder().encode(value).length;
const invoke = (name, args) => window.__TAURI__.core.invoke(name, args);
const errors = {
  invalid_input: "입력한 값과 길이를 확인하세요.",
  invalid_envelope: "암호가 다르거나 파일을 열 수 없습니다.",
  locked: "잠금 상태입니다. 개인 암호를 입력하세요.",
  busy: "다른 작업을 처리 중입니다. 잠시 후 다시 시도하세요.",
  already_exists: "기존 데이터를 덮어쓸 수 없습니다. 저장 위치와 저장소 상태를 확인하세요.",
  cancelled: "작업을 취소했습니다.",
  storage_error: "저장소나 파일에 접근할 수 없습니다. 위치와 권한을 확인하세요.",
  invalid_key: "사용할 수 있는 개인 API 키를 등록하세요.",
  authentication: "EXAONE 인증에 실패했습니다. 발급받은 키를 확인하세요.",
  rate_limit: "EXAONE 사용 한도에 도달했습니다. 나중에 다시 시도하세요.",
  connection: "EXAONE에 연결할 수 없습니다. 네트워크를 확인하세요.",
  invalid_response: "EXAONE 응답을 확인할 수 없습니다.",
  credential_error: "Windows 자격 증명 관리자를 사용할 수 없어 키를 저장하거나 확인하지 못했습니다. 잠시 후 다시 시도하세요."
};
// Any failure of "키 삭제" may leave the key in Credential Manager.
const deleteFailed = "키를 삭제하지 못했습니다. 키가 이 PC에 남아 있을 수 있으니 잠시 후 다시 시도하세요.";
let state = "unknown";
let keyStatus = "unknown";
let page = "home";
let importing = false;
let busy = false;
let calendarChanged = false;
let confirmAction;
let lastCompact;
let placementVersion = 0;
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
  clearChat();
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
  for (const input of document.querySelectorAll("input")) input.value = "";
}

function clearAgenda() {
  clearInputs();
  $("items").replaceChildren();
  $("count").textContent = "";
  state = "unknown";
}

function clearChat() {
  $("messages").replaceChildren();
  $("message").value = "";
  $("length").textContent = "0 / 2,000";
  $("preview").textContent = "";
  $("safe").checked = false;
}

// Locking or closing only drops the schedule and chat; the key stays saved
// in Windows Credential Manager, so keyStatus is left untouched here.
function forget() {
  clearAgenda();
  clearChat();
  page = "home";
}

function render() {
  const registered = keyStatus === "saved";
  const unlocked = state === "unlocked";
  const create = state === "empty";
  const blocked = importing && $("items").childElementCount > 0;
  const schedule = registered && (page === "agenda" || page === "transfer");
  const compact = registered && page === "home";
  sizePanel(compact);
  const pose = registered ? {chat:"celebrate",agenda:"soccer",transfer:"helmet",ai:"goggles"}[page] : "celebrate";
  const src = "sprites/app-" + (pose || "celebrate") + "@2x.png";
  if ($("pose").getAttribute("src") !== src) $("pose").src = src;
  $("caution").textContent = registered ? "자리를 비울 땐 잠가 주세요." : "시험용 자료만 사용하세요.";
  $("heading").textContent = registered
    ? {home:"무엇을 도와드릴까요?",chat:"AI 대화",agenda:"내 일정",transfer:"백업 및 복원",ai:"설정"}[page]
    : "안녕하세요, 안도미예요!";
  $("home").hidden = !registered || page !== "home";
  $("docs-local").hidden = registered;
  $("menu").hidden = !registered || page === "home";
  $("lock").hidden = !registered;
  $("chat").hidden = !registered || page !== "chat";
  $("agenda").hidden = !schedule || !unlocked || page !== "agenda";
  $("transfer").hidden = !schedule || !unlocked || page !== "transfer";
  $("ai").hidden = registered && page !== "ai";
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
  $("badge").textContent = {none:"미등록", saved:"이 PC에 저장됨", unknown:"확인 필요"}[keyStatus];
  $("key-note").textContent = registered
    ? "키가 이 PC에 저장되어 있어요. 교체하거나 삭제할 수 있고, 삭제하면 일정도 잠깁니다. PC를 넘기기 전에 꼭 삭제하세요."
    : "AI 대화와 내 일정을 쓰려면 개인 키를 등록하세요. 키는 이 Windows 계정의 자격 증명 관리자에 저장되어 다음 실행 때 자동으로 불러옵니다. 등록할 때는 형식만 검사합니다.";
  $("save").textContent = registered ? "키 교체" : "저장하고 시작하기";
  $("test").hidden = $("delete").hidden = !registered;
  for (const el of document.querySelectorAll("#menu, #lock, #content :is(button,input,textarea)")) el.disabled = busy;
  $("send").disabled = busy || !$("message").value.trim() || [...$("message").value].length > 2000;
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
  for (const item of data.items.slice().sort((a, b) => a.startAt.localeCompare(b.startAt))) {
    const li = document.createElement("li");
    const time = document.createElement("time");
    time.dateTime = item.startAt;
    time.textContent = item.startAt.slice(0,16).replace("T", " ");
    const title = document.createElement("span");
    title.textContent = item.title;
    li.append(time, title);
    list.append(li);
  }
  $("items").append(list);
  $("count").textContent = String(data.items.length);
  $("empty").hidden = data.items.length !== 0;
}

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

function keyRequest(command, args) {
  return invoke("exaone_key_" + command, args).then(status => {
    if (status !== "none" && status !== "saved") throw "storage_error";
    keyStatus = status;
  });
}

function load() {
  run(async () => {
    await keyRequest("status");
    if (keyStatus !== "saved") return forget();
    if (page === "agenda" || page === "transfer") applyStatus(await invoke("trial_status"));
  });
}

function ask(heading, explanation, label, callback, message) {
  $("question").textContent = heading;
  $("explain").textContent = explanation;
  $("accept").textContent = label;
  $("safe").checked = false;
  $("preview").textContent = message || "";
  $("preview").hidden = $("consent").hidden = !message;
  $("accept").disabled = !!message;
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
  $("message").value = "";
  $("length").textContent = "0 / 2,000";
  page = next;
  importing = false;
  notice();
  render();
  $("content").scrollTop = 0;
  $("heading").focus({preventScroll:true});
  if (page === "transfer" || page === "agenda") load();
}
for (const tab of tabs) tab.onclick = () => go(tab.getAttribute("aria-controls"));
$("docs-local").onclick = $("docs").onclick = () => run(async () => {
  if (await invoke("docs_show") !== "ok") throw "hwp_failed";
}, "공문서 도우미를 열고 있어요…");
errors.hwp_failed = "공문서 도우미를 열 수 없어요. 잠시 후 다시 시도하세요.";
$("menu").onclick = () => go("home");
$("retry").onclick = load;

$("open").onclick = () => run(async () => {
  const create = state === "empty";
  await withPassword(create ? "trial_create" : "trial_unlock", "password", create ? "confirmation" : null);
  return create ? "일정 저장소를 만들었습니다." : "잠금을 해제했습니다.";
});
$("lock").onclick = () => run(async () => {
  forget();
  render();
  await invoke("trial_lock");
  return "일정을 잠그고 대화를 지웠습니다. 저장된 키는 유지됩니다.";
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
$("save").onclick = () => run(async () => {
  const key = $("key").value.trim();
  clearInputs();
  if (!/^[!-~]{1,1024}$/.test(key) || key === "PENDING_USER_INPUT") throw "invalid_key";
  await keyRequest("save", {key});
  clearChat();
  page = "home";
  return "키를 이 PC에 저장했어요 · 다음 실행부터 자동으로 불러옵니다. 설정에서 연결을 확인하세요.";
});
$("delete").onclick = () => {
  clearInputs();
  ask("이 PC에 저장된 키를 삭제할까요?", "Windows 자격 증명 관리자에서 키를 지우고 일정을 잠급니다. EXAONE에서 발급받은 키 자체는 폐기되지 않습니다.", "키 삭제", () => run(async () => {
    await keyRequest("delete");
    forget();
    return "저장된 키와 대화를 지우고 일정을 잠갔습니다.";
  }, undefined, deleteFailed));
};
$("test").onclick = () => {
  clearInputs();
  ask("LG EXAONE에 한 번 전송할까요?", "등록된 키로 인증하고 다음 문장만 보냅니다. “연결 확인용입니다. 안녕하세요 라고만 답하세요.”", "전송 및 확인", () => run(async () => {
    if (await invoke("exaone_test", {confirmed:true}) !== "ok") throw "invalid_response";
    return "EXAONE 연결에 성공했습니다.";
  }, "EXAONE 응답을 기다리는 중…"));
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

function bubble(text, mine) {
  const box = document.createElement("div");
  box.className = mine ? "mine" : "reply";
  const author = document.createElement("strong");
  author.textContent = mine ? "나" : "EXAONE";
  box.append(author, document.createTextNode(text));
  const messages = $("messages");
  messages.append(box);
  while (messages.childElementCount > 40) messages.firstElementChild.remove();
  messages.scrollTop = messages.scrollHeight;
}
$("message").oninput = () => {
  $("length").textContent = [...$("message").value].length.toLocaleString("ko-KR") + " / 2,000";
  render();
};
$("send").onclick = () => {
  const message = $("message").value.trim();
  if (!message || [...message].length > 2000) return;
  ask("LG EXAONE에 질문을 보낼까요?", "등록한 키로 인증하고 아래 질문 하나만 전송합니다.", "전송", () => run(async () => {
    const reply = await invoke("exaone_chat", {message, confirmed:true});
    if (typeof reply !== "string" || !reply.trim()) throw "invalid_response";
    bubble(message, true);
    bubble(reply, false);
    $("message").value = "";
    $("length").textContent = "0 / 2,000";
  }, "EXAONE 답변을 기다리고 있습니다…"), message);
};
window.addEventListener("pagehide", forget);
Promise.allSettled([
  window.__TAURI__.event.listen("calendar://changed", refreshCalendarItems,
    {target: {kind: "WebviewWindow", label: "trial"}}),
  window.__TAURI__.event.listen("trial://bubble", e => orient(e.payload)),
  window.__TAURI__.event.listen("trial://home", () => go("home"))
]).then(load);
