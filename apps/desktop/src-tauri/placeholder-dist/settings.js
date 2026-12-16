"use strict";

const input = document.querySelector("#key");
const save = document.querySelector("#save");
const remove = document.querySelector("#remove");
const statusBadge = document.querySelector("#status");
const feedback = document.querySelector("#feedback");
let state = "unknown";
let busy = false;

function show(message, error = false) {
  feedback.classList.toggle("error", error);
  feedback.textContent = message;
}

function render() {
  statusBadge.textContent = {none: "미등록", session: "이번 실행에 등록됨", unknown: "상태 확인 불가"}[state];
  statusBadge.classList.toggle("active", state === "session");
  input.disabled = busy;
  save.disabled = busy;
  save.textContent = state === "session" ? "키 교체" : "키 등록";
  remove.disabled = busy || state === "none";
}

async function update(action) {
  if (busy) return;
  busy = true;
  const key = action === "save" ? input.value.trim() : "";
  input.value = "";
  show("");
  render();
  try {
    if (action === "save" && (!/^[!-~]{1,1024}$/.test(key) || key === "PENDING_USER_INPUT")) {
      throw "invalid_key";
    }
    const result = await window.__TAURI__.core.invoke(
      "exaone_key_" + action, action === "save" ? {key} : {}
    );
    if (result !== "none" && result !== "session") throw "storage_error";
    state = result;
    if (action === "delete") show("이 실행에서 키를 삭제했습니다.");
    if (action === "save") show("이번 실행에만 키를 등록했습니다.");
  } catch (error) {
    if (error === "invalid_key") {
      show("입력한 키의 형식을 확인하고 다시 입력하세요.", true);
    } else {
      state = "unknown";
      show("키 상태를 확인할 수 없습니다. PC를 넘기기 전에 앱을 종료하세요.", true);
    }
  } finally {
    busy = false;
    render();
  }
}

save.addEventListener("click", () => update("save"));
const dialog = document.querySelector("dialog");
remove.addEventListener("click", () => {
  input.value = "";
  dialog.showModal();
});
document.querySelector("#cancel").addEventListener("click", () => dialog.close());
document.querySelector("#confirm").addEventListener("click", () => {
  dialog.close();
  update("delete");
});
input.addEventListener("keydown", event => {
  if (event.key === "Enter" && !event.isComposing) update("save");
  if (event.key === "Escape") input.value = "";
});
window.addEventListener("pagehide", () => { input.value = ""; });
update("status");
