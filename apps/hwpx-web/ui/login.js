import {text} from "./host.js";

// Both key verification and an OIDC callback end on the same server page.
// Tell the original tab to fetch its session, even when focus never changes.
if (document.documentElement.hasAttribute("data-login-done")) {
  if ("BroadcastChannel" in window) {
    const channel = new BroadcastChannel("hwpx.login");
    channel.postMessage("done");
    channel.close();
  }
} else {
  setupLogin();
}

function setupLogin() {
  const form = document.querySelector("form");
  const input = document.querySelector("#api-key");
  const submit = form.querySelector("button");
  const gpt = document.querySelector("[data-oai-siwc-button]");
  const status = document.querySelector('[role="status"]');
  const query = new URLSearchParams(location.search);
  const tab = query.get("tab") === "1";

  input.value = "";
  input.disabled = submit.disabled = false;
  gpt.hidden = document.documentElement.dataset.loginReady !== "true";
  gpt.onclick = () => location.assign(tab ? "./auth/login?tab=1" : "./auth/login");
  if (!gpt.hidden && query.has("login")) status.textContent = "로그인하지 못했어요. 다시 시도하세요.";
  window.addEventListener("pagehide", () => { input.value = ""; });

  const errors = {
    invalid_input: "공백 없이 20~512자의 API 키를 입력하세요.",
    invalid_key: "키가 유효하지 않아요. OpenAI API 키를 확인하세요.",
    key_no_access: text.errors.key_no_access,
    rate_limit: "키 확인 요청이 많아요. 잠시 후 다시 시도하세요.",
    openai_limit: "OpenAI API 요청 한도에 도달했어요.",
    openai_quota: "OpenAI API 잔액이나 사용 한도를 확인하세요.",
    connection: "OpenAI에 연결하지 못했어요. 잠시 후 다시 시도하세요.",
    ai_timeout: "키 확인 시간이 초과됐어요. 다시 시도하세요.",
    ai_unavailable: "OpenAI가 일시적으로 응답하지 않아요.",
    busy: "접속자가 많아요. 잠시 후 다시 시도하세요.",
  };
  form.onsubmit = async event => {
    event.preventDefault();
    if (submit.disabled) return;
    const controls = [input, submit, gpt];
    const body = JSON.stringify({provider:"openai", key:input.value.trim()});
    input.value = "";
    for (const control of controls) control.disabled = true;
    status.textContent = "키를 확인하고 있어요…";
    try {
      const response = await fetch("./auth/key", {
        method:"POST", headers:{"Content-Type":"application/json"}, body, redirect:"error",
      });
      const result = await response.json();
      if (response.status === 200 && result.ok === true) {
        location.replace(tab ? "./?login=done" : "./");
        return;
      }
      status.textContent = Object.hasOwn(errors, result.error) ? errors[result.error] : "키를 확인하지 못했어요.";
    } catch {
      status.textContent = errors.connection;
    }
    for (const control of controls) control.disabled = false;
    input.focus();
  };
}
