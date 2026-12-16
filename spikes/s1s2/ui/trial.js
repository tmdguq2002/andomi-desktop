"use strict";

const $ = id => document.getElementById(id);
const tabs = [...document.querySelectorAll("nav button")];
const dialog = document.querySelector("dialog");
const bytes = value => new TextEncoder().encode(value).length;
const invoke = (name, args) => window.__TAURI__.core.invoke(name, args);
const errors = {
  invalid_input: "입력값을 확인하세요. 이 시험판에서는 일회 일정만 지원합니다.",
  invalid_envelope: "암호가 다르거나 파일을 열 수 없습니다.",
  locked: "잠금 상태입니다. 개인 암호를 입력하세요.",
  busy: "다른 작업을 처리 중입니다. 잠시 후 다시 시도하세요.",
  already_exists: "기존 데이터를 덮어쓸 수 없습니다. 저장 위치와 저장소 상태를 확인하세요.",
  cancelled: "파일 선택을 취소했습니다.",
  storage_error: "저장소나 파일에 접근할 수 없습니다. 위치와 권한을 확인하세요.",
  invalid_key: "사용할 수 있는 개인 API 키를 등록하세요.",
  authentication: "EXAONE 인증에 실패했습니다. 발급받은 키를 확인하세요.",
  rate_limit: "EXAONE 사용 한도에 도달했습니다. 나중에 다시 시도하세요.",
  connection: "EXAONE에 연결할 수 없습니다. 네트워크를 확인하세요.",
  invalid_response: "예상한 연결 확인 응답을 받지 못했습니다."
};
let state = "unknown";
let keyStatus = "unknown";
let page = "agenda";
let importing = false;
let busy = false;
let confirmAction;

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

function render() {
  const unlocked = state === "unlocked";
  const create = state === "empty";
  const blocked = importing && $("items").childElementCount > 0;
  for (const tab of tabs) {
    const id = tab.getAttribute("aria-controls");
    tab.setAttribute("aria-pressed", String(page === id));
    $(id).hidden = page !== id || (id !== "ai" && !unlocked);
  }
  $("retry").hidden = page === "ai" ? keyStatus !== "unknown" : state !== "unknown";
  $("lock").hidden = !unlocked;
  $("access").hidden = page === "ai" || unlocked || state === "unknown";
  $("access-heading").textContent = create ? "이 PC에 일정 저장소 만들기" : "내 일정이 잠겨 있어요";
  $("access-note").textContent = create
    ? "Windows 계정 하나당 저장소 하나를 만듭니다. 긴 개인 암호를 정해 주세요. 암호는 복구할 수 없습니다. 백업을 불러오려면 먼저 빈 저장소를 만드세요."
    : "이 PC에서 정한 개인 암호로 잠금을 해제하세요. EXAONE 키는 필요하지 않습니다.";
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
  $("badge").textContent = {none:"미등록", session:"키 등록됨", unknown:"확인 필요"}[keyStatus];
  $("save").textContent = keyStatus === "session" ? "키 교체" : "키 등록";
  for (const el of document.querySelectorAll("main > :not(dialog) button, input, #retry")) el.disabled = busy;
  $("test").disabled = busy || keyStatus !== "session";
  $("delete").disabled = busy || keyStatus === "none";
}

function applyStatus(data) {
  if (!data || !["empty","locked","unlocked"].includes(data.state) || !Array.isArray(data.items)) {
    clearAgenda();
    throw "storage_error";
  }
  clearAgenda();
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

async function run(action, progress = "처리 중…") {
  if (busy) return;
  busy = true;
  notice(progress);
  render();
  try {
    notice(await action());
  } catch (error) {
    if (error === "locked") {
      clearAgenda();
      state = "locked";
      keyStatus = "unknown";
    }
    const known = typeof error === "string" && Object.hasOwn(errors, error);
    notice(known ? errors[error] : "요청을 처리할 수 없습니다. 이 창을 닫고 다시 열어 주세요.", true);
  } finally {
    busy = false;
    render();
  }
}

function keyRequest(command, args) {
  keyStatus = "unknown";
  return invoke("exaone_key_" + command, args).then(status => {
    if (status !== "none" && status !== "session") throw "storage_error";
    keyStatus = status;
  });
}

function load() {
  run(async () => {
    if (page === "ai") await keyRequest("status");
    else applyStatus(await invoke("trial_status"));
  });
}

function ask(heading, explanation, label, callback) {
  $("question").textContent = heading;
  $("explain").textContent = explanation;
  $("accept").textContent = label;
  confirmAction = callback;
  dialog.showModal();
}
$("cancel").onclick = () => dialog.close();
dialog.onclose = () => { confirmAction = undefined; clearInputs(); };
$("accept").onclick = () => {
  const action = confirmAction;
  dialog.close();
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

for (const tab of tabs) tab.onclick = () => {
  clearInputs();
  page = tab.getAttribute("aria-controls");
  importing = false;
  load();
};
$("retry").onclick = load;

$("open").onclick = () => run(async () => {
  const create = state === "empty";
  await withPassword(create ? "trial_create" : "trial_unlock", "password", create ? "confirmation" : null);
  return create ? "일정 저장소를 만들었습니다." : "잠금을 해제했습니다.";
});
$("lock").onclick = () => run(async () => {
  clearAgenda();
  keyStatus = "unknown";
  page = "agenda";
  render();
  applyStatus(await invoke("trial_lock"));
  return "일정을 잠그고 이번 창에 등록한 키를 지웠습니다.";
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
  return "키를 등록했습니다. 아직 연결을 확인하지 않았습니다.";
});
$("delete").onclick = () => {
  clearInputs();
  ask("이 창에서 키를 지울까요?", "EXAONE에서 발급받은 키 자체는 유지됩니다.", "키 삭제", () => run(async () => {
    await keyRequest("delete");
    return "등록한 키를 지웠습니다.";
  }));
};
$("test").onclick = () => {
  clearInputs();
  ask("LG EXAONE에 한 번 전송할까요?", "등록된 키로 인증하고 다음 문장만 보냅니다. “연결 확인용입니다. 안녕하세요 라고만 답하세요.”", "전송 및 확인", () => run(async () => {
    if (await invoke("exaone_test", {confirmed:true}) !== "ok") throw "invalid_response";
    return "EXAONE 연결에 성공했습니다.";
  }, "EXAONE 응답을 기다리는 중…"));
};
window.addEventListener("pagehide", clearAgenda);
load();
