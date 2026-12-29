import {currentFormat, listen, logout, refreshSession, selectFormat, text} from "./host.js";

const $ = id => document.getElementById(id);
const formats = document.querySelectorAll("[data-format]");
let panel, reconnect = false, dirty = false, usesKey = true;

function showFormat() {
  for (const select of formats) select.value = currentFormat();
  $("format-hint").textContent = $("document-format").selectedOptions[0].title;
}
for (const select of formats) {
  select.onchange = () => {
    if (select.value !== currentFormat() && $("ai-form").ariaBusy !== "true"
        && (!panel.hasChat() || confirm("형식을 바꾸면 새 대화를 시작해요. 계속할까요?"))) {
      if ($("ai").open) $("ai-reset").click();
      else panel.resetChat();
      selectFormat(select.value);
    }
    showFormat();
  };
}
function loginLink(label) {
  const action = $(usesKey ? "key-change" : "login");
  action.hidden = false;
  action.textContent = label;
  const link = action.cloneNode(true);
  link.removeAttribute("id");
  $("ai-key-note").append(" ", link);
}
listen("login-required", ({payload}) => {
  reconnect = true;
  $("usage").hidden = true;
  $("plan").textContent = "로그인 확인 필요";
  $("ai-key-note").textContent = text.errors[payload];
  $("ai-key-note").hidden = false;
  loginLink(usesKey ? "키 다시 입력" : "다시 로그인");
});
listen("session", ({payload: session}) => {
  reconnect = false;
  $("account").textContent = session.account.label;
  const ready = session.ai === "ready";
  usesKey = session.provider !== "chatgpt";
  $("key-change").textContent = usesKey ? "키 변경" : "API 키로 전환";
  const plan = usesKey ? (ready ? "" : text.errors.invalid_key) : ready ? "ChatGPT 플랜 사용 중" : session.ai === "not_granted"
    ? "이 계정에서 ChatGPT 플랜 사용이 허용되지 않았어요" : "ChatGPT 연결 승인 대기 중";
  $("plan").textContent = $("ai-key-note").textContent = plan;
  $("ai-availability").hidden = ready;
  $("ai-availability").textContent = plan;
  $("usage").hidden = usesKey || !ready;
  $("login").hidden = true;
  if (session.ai === "key_rejected") loginLink("키 다시 입력");
  if (session.ai === "not_granted") loginLink("다시 연결");
  for (const select of formats) {
    select.replaceChildren(...session.formats.map(({id, name, hint}) => {
      const option = new Option(name, id);
      option.title = hint;
      return option;
    }));
  }
  showFormat();
});
document.addEventListener("click", event => {
  if (event.target.closest('a[href$="tab=1"]')) reconnect = true;
});
function checkLogin() {
  if (reconnect) refreshSession().catch(() => {});
}
window.addEventListener("focus", checkLogin);
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) checkLogin();
});
// A background tab may never lose focus. Only trust the server's session.
if ("BroadcastChannel" in window) {
  const channel = new BroadcastChannel("hwpx.login");
  channel.onmessage = checkLogin;
}

$("logout").onclick = async () => {
  if (await panel.isDirty().catch(() => true) && !confirm("저장하지 않은 변경이 사라져요. 로그아웃할까요?")) return;
  try {
    const result = await logout();
    if (!usesKey && !result.revoked) alert("로그아웃했지만 ChatGPT 연결 권한을 철회하지 못했어요.");
    dirty = false;
    location.replace("./");
  } catch {
    $("feedback").textContent = "로그아웃하지 못했어요. 로그인 상태를 확인하세요.";
  }
};

function save() {
  if (!document.querySelector("dialog:modal")) document.querySelector('[data-action="save"]').click();
}
// Sandboxed frames have distinct cache partitions. Only share the public
// build asset, never a URL or bytes supplied by another frame.
let wasm;
async function shareWasm(port) {
  try {
    wasm ??= fetch("./studio/assets/__RHWP_WASM__", {credentials:"omit", redirect:"error"})
      .then(response => {
        if (!response.ok) throw Error("WASM");
        return response.blob();
      });
    port.postMessage(await wasm);
  } catch {
    wasm = null;
    port.postMessage(null);
  } finally {
    port.close();
  }
}
window.addEventListener("message", event => {
  if (event.data === "hwpx-wasm" && event.origin === "null" && event.ports[0] &&
      [...document.querySelectorAll("#workspace iframe")].some(f => f.contentWindow === event.source)) {
    shareWasm(event.ports[0]);
  }
  if (event.data === "hwpx-save" && event.source && event.source === panel?.currentFrame()) save();
});
document.addEventListener("keydown", event => {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
    event.preventDefault();
    if (!event.repeat) save();
  }
});
// beforeunload is synchronous. Keep the latest state from the isolated editor.
async function trackChanges() {
  if (!document.hidden) dirty = await panel.isDirty().catch(() => true);
  setTimeout(trackChanges, 750);
}
window.addEventListener("beforeunload", event => {
  if (dirty) {
    event.preventDefault();
    event.returnValue = true;
  }
});
try {
  await refreshSession();
  panel = await import("./docpanel.js");
  trackChanges();
} catch {
  document.body.inert = false;
  $("workspace").inert = true;
  document.querySelectorAll("nav button, nav details").forEach(el => el.inert = true);
  $("feedback").textContent = "편집기를 열지 못했어요. 로그인 상태를 확인하고 새로고침하세요.";
}
