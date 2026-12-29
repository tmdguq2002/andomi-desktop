export const studio = {
  url: "./studio/index.html?chrome=embed&renderer=canvas2d",
  target: "*",
  sandbox: "allow-scripts",
  allow: "focus-without-user-activation *",
  binary: true,
};

export const text = {
  motionKey: "hwpx.writing-motion",
  saved: "다운로드를 시작했어요.",
  draftOpened: () => currentFormat() === "general"
    ? "AI 작성본을 열었어요. 내용과 날짜를 확인하세요."
    : "AI 작성본을 열었어요. 이름·연락처·문서번호와 날짜를 확인하세요.",
  autoCheckOnSave: false,
  checkOnlyAfterAI: true,
  consent(destination) {
    return "입력한 대화와 문서 내용(AI 작성본, 다듬을 문단)이 OpenAI로 전송돼요.\n" +
      "회사의 외부 AI 사용 규정을 따라 주세요. 이름·전화·이메일은 넣지 마세요.\n\n" +
      "전송 대상 · " + destination + "\n동의는 현재 로그인 동안만 유지됩니다.";
  },
  errors: {
    signed_out: "로그인이 만료됐어요. 문서를 그대로 두고 새 탭에서 다시 로그인하세요.",
    session_changed: "로그인 정보가 바뀌었어요. 계정을 확인해 주세요.",
    forbidden: "요청을 확인할 수 없어요. 다시 로그인해 주세요.",
    login_not_ready: "로그인할 수 없어요. API 키로 시작하세요.",
    ai_not_ready: "ChatGPT 연결 승인 대기 중",
    doc_timeout: "문서 처리 시간이 초과됐어요.",
    gpt_login: "ChatGPT에 다시 로그인해 주세요.",
    invalid_key: "OpenAI가 키를 거절했어요. API 키를 다시 입력하세요.",
    key_no_access: "이 키로는 지정된 모델을 쓸 수 없어요. 모델 접근 권한을 확인하세요.",
    content_loss: "일부 요소를 보존할 수 없어 저장하지 않았어요.",
  },
};

const events = new EventTarget();
export function listen(name, fn) {
  const handler = e => fn({payload: e.detail});
  events.addEventListener(name, handler);
  return () => events.removeEventListener(name, handler);
}
function emit(name, detail) {
  events.dispatchEvent(new CustomEvent(name, {detail}));
}

let session, pending, active;
let format = "general";
try { format = localStorage.getItem("hwpx.format") || format; } catch {}
export function selectFormat(id) {
  if (!session.formats.some(item => item.id === id)) return;
  format = id;
  try { localStorage.setItem("hwpx.format", id); } catch {}
}
export const currentFormat = () => format;
const status = () => ({ai: session.ai === "ready" ? "saved" : "none", provider: session.provider});

function fail(code) {
  if (session && code === "invalid_key" && session.provider !== "chatgpt") {
    session.ai = "key_rejected";
    emit("docs://status", status());
    emit("session", session);
  }
  if (session && code === "consent_required") session.consented = false;
  if (["signed_out", "session_changed", "gpt_login", "forbidden"].includes(code)) {
    emit("docs://status", {ai: "none"});
    emit("login-required", code);
  }
  throw code;
}

async function request(path, body, signal) {
  const headers = {};
  if (path !== "api/session") headers["X-Hwpx-Csrf"] = session.csrf;
  if (body instanceof Uint8Array) {
    if (body.length > 20 * 1024 ** 2) throw "too_large";
    headers["Content-Type"] = "application/octet-stream";
  } else if (body != null) {
    headers["Content-Type"] = "application/json";
    body = JSON.stringify(body);
  }
  const response = await fetch("./" + path, {
    method: body === undefined ? "GET" : "POST", body, headers, signal, redirect: "error",
  }).catch(() => { throw signal?.aborted ? "cancelled" : "connection"; });
  if (!response.ok) {
    const error = await response.json().catch(() => ({}));
    fail(error.error || (response.status === 413 ? "too_large" : "connection"));
  }
  return response;
}

export function refreshSession() {
  if (!pending) pending = request("api/session").then(r => r.json()).then(next => {
    if (!["openai", "chatgpt"].includes(next.provider)) throw "provider_mismatch";
    if (session && session.account.key !== next.account.key) {
      active?.abort();
      emit("docs://cleared");
    }
    session = next;
    if (!session.formats.some(item => item.id === format)) format = "general";
    emit("docs://status", status());
    emit("session", session);
    return session;
  }).finally(() => { pending = null; });
  return pending;
}
export async function logout() {
  return (await request("auth/logout", null)).json();
}

function openFile() {
  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".hwp,.hwpx";
    input.oncancel = () => reject("cancelled");
    input.onchange = async () => {
      const file = input.files[0];
      if (!file) return reject("cancelled");
      if (file.size > 50 * 1024 ** 2) return reject("too_large");
      try {
        const data = new Uint8Array(await file.arrayBuffer());
        const starts = signature => signature.every((byte, i) => data[i] === byte);
        const format = starts([80,75,3,4]) ? "hwpx" :
          starts([208,207,17,224,161,177,26,225]) ? "hwp" : null;
        if (!format) return reject("invalid_file");
        resolve({name: file.name, format, data});
      } catch { reject("invalid_file"); }
    };
    input.click();
  });
}
function saveFile({data, format, name}) {
  if (data.length > 50 * 1024 ** 2) throw "too_large";
  const base = name?.split(/[\\/]/).pop().replace(/\.hwpx?$/i, "")
    .replace(/[\x00-\x1f\x7f-\x9f<>:"|?*\u202a-\u202e\u2066-\u2069]/g, "").trim();
  const link = document.createElement("a");
  link.download = (base || "새 문서") + "." + format;
  link.href = URL.createObjectURL(new Blob([data], {type:"application/octet-stream"}));
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
  return {name: link.download, format};
}

const channels = {chat:"docs://chat", draft:"docs://draft", retry:"ai://retry", cooldown:"ai://cooldown"};
async function stream(path, body) {
  if (active) throw "busy";
  const controller = active = new AbortController();
  let reader;
  try {
    const response = await request("api/ai/" + path, body, controller.signal);
    reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
    let buffer = "", event = "", data = [];
    while (true) {
      const {value, done} = await reader.read();
      if (done) throw "stream_interrupted";
      buffer += value;
      const lines = buffer.split(/\r?\n/);
      buffer = lines.pop();
      for (const line of lines) {
        if (line.startsWith("event:")) event = line.slice(6).trim();
        if (line.startsWith("data:")) data.push(line.slice(5).trimStart());
        if (line !== "") continue;
        if (data.length) {
          const payload = JSON.parse(data.join("\n"));
          if (event === "result") return payload;
          if (event === "error") fail(payload.error);
          if (Object.hasOwn(channels, event)) emit(channels[event], payload);
        }
        event = "";
        data = [];
      }
    }
  } catch (error) {
    if (controller.signal.aborted) throw "cancelled";
    throw typeof error === "string" ? error : "stream_interrupted";
  } finally {
    reader?.cancel().catch(() => {});
    active = null;
  }
}

export async function invoke(name, args = {}) {
  if (!session) await refreshSession();
  const {id, state, text, data, section, paragraph, after} = args;
  switch (name) {
    case "docs_status": return status();
    case "docs_rules": return {name: "점검·다듬기 시 문서를 서버로 보내며 보관하지 않아요."};
    case "docs_file_open": return openFile();
    case "docs_file_save": return saveFile(args);
    case "docs_close":
    case "docs_file_close": return;
    case "docs_create":
    case "docs_live_warm": {
      const path = name === "docs_create" ? "blank" : "warm?format=" + format;
      return new Uint8Array(await (await request("api/doc/" + path)).arrayBuffer());
    }
    case "docs_check": return (await request("api/doc/check", data)).json();
    case "docs_paragraph":
      return (await request("api/doc/paragraph?" + new URLSearchParams({section, paragraph}), data)).json();
    case "docs_polish_targets": return (await request("api/doc/polish-targets", data)).json();
    case "docs_ai_consent": {
      const current = session;
      // The panel uses false to query consent. Posting false would revoke it.
      if (!args.agreed) return {
        agreed: current.consented, provider: current.provider, recovery: false,
        destination: current.destination,
      };
      const result = await (await request("api/ai/consent", {agreed:true})).json();
      if (result.provider !== current.provider || result.destination !== current.destination)
        throw "provider_mismatch";
      current.consented = result.agreed;
      return result;
    }
    case "docs_chat": return stream("chat", {id, format, state, text});
    case "docs_draft": return stream("draft", {id, format, state, text});
    case "docs_draft_view":
      return (await request("api/ai/drafts/" + encodeURIComponent(id) + "/view?after=" + Number(after))).json();
    case "docs_ai_send":
      return stream("polish", {template_id:"polish", fields:args.fields, selection:args.selection});
    case "docs_ai_cancel":
      active?.abort();
      return (await request("api/ai/cancel", null)).json();
    default: throw "invalid_input";
  }
}
