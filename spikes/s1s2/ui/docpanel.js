import {invoke, listen, studio, text as copy} from "./host.js";
import * as live from "./live-editor.js";
// Document content (conversation, responses, file names) lives
// only in the DOM and in local variables: no web storage, no logging,
// rendered as text. Full paths never reach this page.
const $ = (id) => document.getElementById(id);
const errors = {
  file_changed: "원본이 바뀌었어요. 다른 이름으로 저장해 주세요.",
  stale: "편집 내용이 달라졌어요. 문단을 다시 확인해 주세요.",
  target_unsupported: "서식이 한 가지인 본문 문단 하나에 커서를 놓거나 문단 전체를 선택하세요. ○○가 있으면 먼저 채워 주세요.",
  studio: "편집기를 열지 못했어요. 오프라인 번들과 문서 형식을 확인하세요.",
  too_large: "한 번에 처리하기에 너무 커요. 나눠서 해 주세요.",
  auc_privacy: "이름·전화·이메일은 받지 않아요. 한글에서 직접 채우시면 됩니다.",
  auc_json: "문서를 만들지 못했어요. 편집기는 그대로 두었어요.",
  invalid_file: "열 수 없는 파일이에요. 암호나 배포용 문서인지 확인해 주세요.",
  same_file: "원본과 같은 파일에는 저장할 수 없어요. 다른 이름을 골라 주세요.",
  save_failed: "저장하지 못했어요. 다른 폴더나 이름으로 다시 시도해 주세요.",
  no_file: "먼저 [파일 열기…]로 파일을 골라 주세요.",
  consent_required: "AI 동의가 필요해요. 다시 시도해 주세요.",
  chat_limit: "대화가 길어졌어요. 요청을 줄이거나 새 대화를 시작하세요.",
  invalid_input: "입력한 값과 길이를 확인하세요.",
  cancelled: "보내지 않았어요.",
  busy: "다른 작업을 처리 중이에요. 잠시 후 다시 시도하세요.",
  gpt_login: "ChatGPT 인증을 확인할 수 없습니다. 같은 계정으로 다시 로그인하세요.",
  gpt_plan: "이 계정이나 워크스페이스에서 ChatGPT 요금제를 사용할 수 없습니다. 요금제와 사용 권한을 확인하세요.",
  gpt_busy: "ChatGPT 요청이 잠시 많습니다. 잠시 후 다시 시도하세요.",
  gpt_limit: "ChatGPT 사용 한도에 도달했습니다. ChatGPT 설정에서 사용량과 앱별 한도를 확인하세요.",
  authentication: "AI 서비스 인증에 실패했어요. 발급받은 키를 확인하세요.",
  provider_mismatch: "전송 대상이 바뀌어 요청을 중단했습니다. 현재 AI 연결을 확인하고 다시 보내세요.",
  exaone_day_limit: "EXAONE 하루 호출 한도에 도달했습니다. 한도가 초기화된 뒤 다시 시도하세요.",
  exaone_limit: "EXAONE 호출 한도에 도달했습니다. 이용량을 확인한 뒤 다시 시도하세요.",
  openai_quota: "OpenAI API 잔액이나 사용 한도를 확인하세요. ChatGPT 구독과 별도입니다.",
  openai_limit: "OpenAI API 호출 한도에 도달했습니다. ChatGPT 구독과 별도입니다.",
  gemini_limit: "Gemini API 호출 한도에 도달했습니다.",
  claude_limit: "Claude API 호출 한도에 도달했습니다.",
  rate_limit: "AI 서버가 혼잡합니다. 잠시 후 다시 시도하세요.",
  connection: "AI 서버에 접속하지 못했습니다. 인터넷, 프록시, 보안 프로그램 설정을 확인하세요.",
  ai_timeout: "AI 응답 시간이 초과됐어요. 연결을 확인하고 다시 시도하세요.",
  stream_interrupted: "답변을 받는 도중 연결이 끊겼습니다. 다시 요청하세요.",
  ai_unavailable: "AI 서버가 혼잡하거나 일시적으로 응답할 수 없습니다. 잠시 후 다시 시도하세요.",
  ai_rejected: "AI 서비스가 요청을 거절했습니다. 입력 내용과 앱 버전을 확인하세요.",
  ai_redirect: "다른 주소로 연결되어 요청을 중단했습니다. 인터넷 로그인이나 프록시 설정을 확인하세요.",
  proxy_auth: "프록시 로그인이 필요합니다. 네트워크 관리자에게 문의하세요.",
  gpt_unsupported: "현재 ChatGPT 연결에서 지원하지 않는 요청입니다. 앱 업데이트를 확인하세요.",
  gpt_no_models: "이 계정에서 사용할 수 있는 ChatGPT 모델이 없습니다. 계정과 워크스페이스를 확인하세요.",
  token_limit: "답변 전에 토큰 한도에 도달했습니다. 글을 줄여 다시 시도하세요.",
  empty_reply: "AI가 빈 답변을 보냈습니다. 다시 시도하세요.",
  invalid_response: "AI 응답 형식이 예상과 다르거나 크기 한도를 넘었어요.",
  ...copy.errors,
};
const GENERIC = "요청을 처리할 수 없어요. 잠시 후 다시 시도해 주세요.";
let status = { ai: "none", rules: "default", file: null };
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
const aiReady = () => status.ai === "saved";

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
  $("ask-original").hidden = true;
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
$("ask-original").onclick = () => settleAsk("original");
$("ask-no").onclick = () => settleAsk(false);
$("ask-yes").onclick = () => settleAsk(true);
$("ask").addEventListener("cancel", (e) => {
  e.preventDefault();
  settleAsk(false);
});

function numbers(value) {
  return value.replace(/(\d),(?=\d{3}\b)/g, "$1")
    .replace(/(오전|오후)?\s*(\d{1,2})시(?:\s*(\d{1,2})분)?/g, (_, period, h, m) =>
      " " + (period ? h % 12 + (period === "오후" ? 12 : 0) : Number(h)) + ":" + (m || "0").padStart(2, "0"))
    .replace(/\b0(\d):/g, "$1:")
    .replace(/(\d+(?:\.\d+)?)\s*(천|만|억)\s*원/g, (_, n, unit) =>
      String(Math.round(n * ({천:1000, 만:10000, 억:100000000})[unit])))
    .replace(/\d+\s*차/g, "")
    .match(/\d+(?:[.:]\d+)*/g)?.filter(n => n !== String(new Date().getFullYear())) || [];
}
let flow = null, lastDocument = null, generatedEditor = null;
let summarized = false, chatStream;
let draft = null;
const turn = $("turn");
const placeholder = $("chat-input").placeholder;
let question, restoreAnswer;
function collapse() {
  if (!question) return;
  const {box,entry} = question;
  turn.parentElement.after($("ai-form"));
  $("ai-form").querySelector(".actions").prepend($("ai-reset"),$("ai").querySelector("[data-cancel]"));
  $("ai-form").querySelector(".letter").remove();
  text($("chat-send"),"보내기");
  box.replaceWith(entry);
  question = null;
}
export function hasChat() {
  return !!(flow || log.childElementCount || $("chat-input").value);
}
export function resetChat() {
  live.dispose();
  restoreAnswer = null;
  collapse();
  flow = null;
  summarized = false;
  turn.replaceChildren();
  turn.hidden = true;
  $("chat-input").placeholder = placeholder;
  lastDocument = generatedEditor = null;
  $("chat-input").value = "";
  $("chat-log").replaceChildren();
}
const log = $("chat-log");
let followLatest = true;
log.addEventListener("scroll", () => {
  followLatest = log.scrollHeight - log.clientHeight - log.scrollTop <= 1;
});
new ResizeObserver(() => {
  if (followLatest && log.clientHeight) log.scrollTop = log.scrollHeight;
}).observe(log);
function bubble(content, cls = "") {
  followLatest = true;
  const entry = make("p", cls, content);
  log.append(entry);
  log.scrollTop = log.scrollHeight;
  return entry;
}
$("ai-reset").onclick = () => {
  resetChat();
  if (!$("ai").matches(":modal")) {
    $("ai").close();
    $("ai").showModal();
  }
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
  if (input) send(input,true);
};
function maskLikelyNames(input) {
  const candidate = /((?:(?:담당자|참석자?)(?:는|은|가|이)?[ \t]*[:：]?|[,·\/])[ \t]*(?:[가-힣]{1,12}(?:팀|부|과|실|센터)[ \t]+)?)([김이박최정강조윤장임한오서신권황안송전고문손양명남심노하곽성차주우구민유류홍배백허지진][가-힣]{2})(?=이야|입니다|님|씨|을|를|$|[^가-힣])/g;
  let lastEnd = -1;
  return input.replace(candidate, (match, prefix, name, offset) => {
    // A separator continues only the preceding name, optionally followed by a grade.
    if (/^[,·\/]/.test(prefix) && (lastEnd < 0 ||
        !/^[ \t]*(?:[(（][^()（）\r\n]*[)）][ \t]*)?$/.test(input.slice(lastEnd, offset)))) return match;
    if (/^(이름은|이름을|이름이|이메일|연락처|정보는|정보를|안내문|작성자|정리해|공무원|전직원|요청서|확인해|신청서|명단을|명단은|명단에)$|(?:팀|부|과|실|센터|부서)$/.test(name)) return match;
    lastEnd = offset + match.length;
    return prefix + "○○";
  });
}
async function send(input, typed = false) {
  if (busy || aiWaiting || !aiReady()) return;
  if (typeof input === "string") {
    const masked = maskLikelyNames(input);
    if (masked !== input) {
      const gen = aiGen;
      const choice = ask("사람 이름이 포함된 것 같아요", `○○로 바꿔 보낼 내용을 확인해 주세요.\n\n${masked}`, "○○로 바꿔 보내기");
      $("ask-original").hidden = false;
      const answer = await choice;
      if (!answer || gen !== aiGen) return;
      if (answer === true) input = masked;
    }
  }
  const original = $("chat-input").value;
  if (typed) $("chat-input").value = "";
  requestAI({input,typed,original});
}
function focusAnswer() {
  const input = $("chat-input");
  const list = question?.box.querySelector("[role=listbox]");
  (input.value || !list ? input : list).focus();
}
function cardFor(entry,card) {
  const box = make("section","question");
  const number = "질문 " + (card?.number ?? 1);
  const title = card?.topic ? card.topic+" ("+number+")" : number;
  const options = card?.options;
  const choices = Array.isArray(options) && options.length >= 2 && options.length <= 4 &&
    options.every(o => typeof o?.label === "string" && o.label.trim()) ? options : [];
  entry.replaceWith(box);
  box.append(make("header","",title),entry);
  question = {box,entry,card};
  if (choices.length) {
    const list = make("div");
    list.setAttribute("role","listbox");
    list.setAttribute("aria-label",title);
    list.tabIndex = 0;
    let selected = 0;
    function select(i) {
      selected = i;
      for (const row of list.children) row.setAttribute("aria-selected",String(row === list.children[i]));
      list.setAttribute("aria-activedescendant",list.children[i].id);
    }
    choices.forEach(({label,hint},i) => {
      const row = make("div");
      row.id = "answer-"+i;
      row.setAttribute("role","option");
      row.append(make("span","letter","ABCD"[i]),make("span","",label));
      if (hint) row.append(make("small","",hint));
      row.onclick = () => send(label);
      list.append(row);
    });
    list.onkeydown = e => {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      const index = ["KeyA","KeyB","KeyC","KeyD"].indexOf(e.code);
      if (e.code === "KeyE") $("chat-input").focus();
      else if (e.key === "Enter") {
        if (!e.repeat && !e.isComposing) send(choices[selected].label);
      } else if (e.key === "ArrowDown") select((selected+1)%choices.length);
      else if (e.key === "ArrowUp") select((selected+choices.length-1)%choices.length);
      else if (index >= 0 && index < choices.length) select(index);
      else return;
      e.preventDefault();
      if (e.code !== "KeyE" && list.isConnected) list.children[selected].scrollIntoView({block:"nearest"});
    };
    select(0);
    box.append(list);
  }
  const form = $("ai-form");
  turn.after($("ai-reset"),form.querySelector("[data-cancel]"));
  form.prepend(make("label","letter","E"));
  form.firstChild.htmlFor = "chat-input";
  text($("chat-send"),"↑").setAttribute("aria-label","보내기");
  box.append(form);
  log.scrollTop = log.scrollHeight;
}
function showTurn({next,card},entry) {
  turn.replaceChildren();
  turn.hidden = false;
  function button(label, input, cls) {
    const b = make("button",cls,label);
    b.type = "button";
    b.onclick = () => send(input);
    turn.append(b);
  }
  if (next === "confirm") {
    $("chat-input").placeholder = "바꿀 내용을 입력하세요";
    button("이대로 만들기",null,"primary");
  } else {
    $("chat-input").placeholder = "답을 입력하세요. 모르면 '모름'";
    cardFor(entry,card);
    button("바로 만들기","더 묻지 말고 지금까지 내용으로 바로 만들어 줘","fast");
  }
}
function renderReply(entry, reply) {
  entry.replaceChildren();
  for (const [i,part] of reply.split(/\*\*([^*\n]+)\*\*/g).entries()) {
    entry.append(i % 2 ? make("strong","",part) : document.createTextNode(part));
  }
  if (followLatest) log.scrollTop = log.scrollHeight;
}
function onChat({payload:e}) {
  const stream = chatStream;
  if (!stream || e.id !== stream.id || e.seq <= stream.seq || e.kind !== "text") return;
  stream.seq = e.seq;
  stream.reply += e.text;
  clearInterval(stream.timer);
  text($("ai-progress"),"답변 중…");
  renderReply(stream.entry,stream.reply);
}
function endStream() {
  if (!chatStream) return;
  clearInterval(chatStream.timer);
  chatStream.entry.remove();
  chatStream.user.remove();
  chatStream = null;
}
function deliver(notes) {
  const supplied = new Set(flow.messages.filter(m => m.role === "user").flatMap(m => numbers(m.text)));
  const extra = new Set();
  function visit(value) {
    if (typeof value === "string") {
      for (const n of numbers(value)) if (!supplied.has(n)) extra.add(n);
    } else if (value && typeof value === "object") {
      for (const child of Object.values(value)) visit(child);
    }
  }
  visit(lastDocument);
  const lists = [["제가 정한 부분",notes.decided],["한글에서 채울 칸",notes.fill]];
  if (!summarized) lists.reverse();
  lists.push(["확인할 값",[...extra]]);
  bubble(lists.filter(([,values]) => values.length).map(([title,values]) =>
    title + "\n• " + values.join("\n• ")).join("\n\n") || "문서를 만들었어요.");
}

const stages = {thinking:"확인한 내용으로 쓰는 중…", writing:"본문을 쓰는 중…", rendering:"한글 문서로 만드는 중…"};
function progress() {
  text($("ai-progress"),draft.stage + " " + Math.floor((performance.now()-draft.started)/1000) + "초");
}
function onDraft({payload:e}) {
  if (!draft || !draft.id || e.id !== draft.id || e.seq <= draft.seq) return;
  draft.seq = e.seq;
  if (e.kind === "stage") draft.stage = stages[e.stage];
  if (e.kind === "rev") live.revision(e.rev);
  if (e.stage === "rendering") live.revision(null);
  if (e.kind === "restart") live.revision(0);
  progress();
}
async function advance({input},gen) {
  const revise = !!lastDocument;
  live.prepare({invoke,decode,revise,original:editor && {editor,surface},motion:motionEnabled});
  let state = flow;
  if (!revise && input !== null) {
    const id = crypto.randomUUID();
    const started = performance.now();
    const reading = () => text($("ai-progress"),"읽는 중… " + Math.floor((performance.now()-started)/1000) + "초");
    reading();
    chatStream = {id,seq:-1,user:bubble(input,"user"),entry:bubble("","reply"),reply:"",timer:setInterval(reading,1000)};
    const result = await invoke("docs_chat",{id,state,text:input});
    if (gen !== aiGen) return;
    state = result.state;
    if (result.next !== "write") {
      const {entry,timer} = chatStream;
      clearInterval(timer);
      chatStream = null;
      renderReply(entry,result.reply);
      if (result.notice === "privacy") bubble("이름·전화·이메일은 적지 마세요. 한글에서 직접 채우시면 됩니다.");
      summarized ||= result.reply.includes("이렇게 쓰겠습니다");
      flow = state;
      showTurn(result,entry);
      return;
    }
    endStream();
  }
  const unchanged = generatedEditor && generatedEditor === editor && !(await editor.getDocumentState()).dirty;
  if (gen !== aiGen) return;
  if (!unchanged && !(await discard())) return;
  if (gen !== aiGen) return;
  const id = crypto.randomUUID();
  draft = {id,seq:-1,started:performance.now(),stage:stages.thinking,timer:setInterval(progress,1000)};
  progress();
  if ($("ai").matches(":modal")) {
    $("ai").close();
    $("ai").show();
  }
  turn.hidden = true;
  live.begin(id);
  updateControls();
  const done = await invoke("docs_draft",{id,state,text:revise ? input : null});
  if (gen !== aiGen) return;
  draft.id = null;
  draft.stage = "편집기에 문서를 여는 중…";
  progress();
  $("ai-abort").disabled = true;
  const ready = await live.finish(done.data,done.start);
  if (gen !== aiGen) {
    ready?.editor.destroy();
    ready?.surface.remove();
    return;
  }
  await load(done.data,"generated",null,gen,done.start,ready);
  if (gen !== aiGen) return;
  flow = done.state;
  lastDocument = done.document;
  generatedEditor = editor;
  turn.replaceChildren();
  bubble(input ?? "이대로 만들기","user");
  $("chat-input").placeholder = "수정할 내용을 입력하세요";

  deliver(done.notes);
  notify(copy.draftOpened?.() ?? "AI 작성본을 열었어요. 이름·연락처·문서번호와 날짜를 확인하세요.");
  autoCheck(studio.binary ? decode(done.data) : done.data, "ai");
}


function finishAI() {
  endStream();
  if (draft) {
    clearInterval(draft.timer);
    draft = null;
    live.dispose();
    if (!lastDocument) {
      $("ai").close();
      $("ai").showModal();
      turn.hidden = !turn.childElementCount;
    }
  }
  aiWaiting = false;
  text($("ai-retry"), "");
  $("ai-progress").hidden = false;
  $("ai-pending").hidden = true;
  $("ai-abort").disabled = false;
  updateControls();
}
$("ai-abort").onclick = () => {
  aiGen++;
  proposal = null;
  finishAI();
  restoreAnswer?.();
  restoreAnswer = null;
  const note = "대기를 중단했어요. 이미 보낸 요청은 취소할 수 없어요.";
  if ($("ai").open) bubble(note);
  else notify(note);
  invoke("docs_ai_cancel").catch(() => {});
};
$("ai").oncancel = e => {
  if (aiWaiting) {
    e.preventDefault();
    $("ai-abort").click();
  }
};

async function consentForAI(gen) {
  const consent = await invoke("docs_ai_consent", {agreed:false});
  if (gen !== aiGen) return;
  if (consent.provider) {
    status.provider = consent.provider;
    status.recovery = consent.recovery;
    updateControls();
  }
  if (!consent.agreed) {
    const recovery = consent.recovery;
    const ok = await ask(recovery ? "ChatGPT 연결을 해제하고 저장된 API 키를 사용할까요?" : "AI 전송 대상 확인",
      copy.consent(consent.destination, recovery),
      recovery ? "연결 해제 및 전송 동의" : "동의하고 계속", true);
    if (!ok || gen !== aiGen) return;
    if (!(await invoke("docs_ai_consent", {agreed:true})).agreed) throw "consent_required";
    status.recovery = false;
    updateControls();
  }
  return gen === aiGen;
}

const cooldowns = new Map();
let refreshRetry;
const limited = code => ["ai_unavailable","rate_limit","gpt_limit","gpt_busy","exaone_limit","openai_limit","gemini_limit","claude_limit"].includes(code);
const retryable = code => limited(code) || ["connection","stream_interrupted","ai_timeout"].includes(code);

function retryButton(code, action) {
  const retry = make("button", "", "다시 시도");
  retry.type = "button";
  retry.onclick = action;
  if (limited(code)) {
    let timer;
    const update = () => {
      clearTimeout(timer);
      const seconds = Math.ceil(((cooldowns.get(code) ?? 0) - performance.now()) / 1000);
      retry.disabled = seconds > 0;
      text(retry, seconds > 0 ? "다시 시도 (" + seconds + "초)" : "다시 시도");
      if (seconds > 0) timer = setTimeout(update, 1000);
    };
    refreshRetry = () => { if (retry.isConnected) update(); };
    update();
  }
  return retry;
}

async function requestAI(args, batch = null) {
  if (aiWaiting || !aiReady()) return;
  const gen = ++aiGen;
  const chat = Object.hasOwn(args,"input");
  const previous = flow;
  const saved = chat && question;
  if (chat) restoreAnswer = () => {
    if (flow !== previous) return;
    if (saved) showTurn({next:"ask",card:saved.card},saved.entry);
    if (!$("chat-input").value) $("chat-input").value = args.original;
  };
  if (saved) {
    collapse();
    turn.hidden = true;
    $("chat-input").value = "";
  }
  if (chat) log.querySelector(".error")?.remove();
  const panel = chat ? $("ai") : document.querySelector("footer");
  aiWaiting = true;
  panel.append($("ai-pending"));
  text($("ai-progress"), chat ? "다음 단계를 준비하는 중…" : "문단 다듬는 중…");
  $("ai-pending").hidden = false;
  $("ai-pending").scrollIntoView({block:"nearest"});
  updateControls();
  notify("");
  try {
    if (!(await consentForAI(gen))) return;
    if (batch) return await collectChanges(batch, gen);
    if (chat) return await advance(args,gen);
    const result = await invoke("docs_ai_send", args);
    if (gen !== aiGen) return;
    if (!proposal || !result.replacement) throw "invalid_response";
    proposal.command.replacement = result.replacement;
    $("review").hidden = true;
    text($("apply"), "바꾸기");
    showChanges(proposal.text, result.replacement);
  } catch (e) {
    if (gen !== aiGen) return;
    if (chat) {
      const code = codeOf(e);
      endStream();
      const phone = code === "auc_privacy" && /(?:^|\D)01[016789][-. ]?\d{3,4}[-. ]?\d{4}(?!\d)/.test(args.input);
      const note = bubble(phone
        ? "전화번호처럼 보이는 숫자가 있어요. 사업코드라면 ○○로 바꿔 보내고 한글에서 직접 채워 주세요."
        : message(code), "error");
      if (retryable(code) || (draft && !["exaone_day_limit","openai_quota"].includes(code))) {
        const retry = retryButton(code, () => send(args.input,args.typed && $("chat-input").value === args.input));
        note.append(" ", retry);
        retry.scrollIntoView({block:"nearest"});
      }
    } else {
      notify(message(codeOf(e)), true);
      if (retryable(codeOf(e))) {
        const retry = retryButton(codeOf(e), () => requestAI(args, batch));
        $("feedback").append(" ", retry);
      }
    }
  } finally {
    if (gen === aiGen) {
      finishAI();
      if (chat) {
        restoreAnswer?.();
        restoreAnswer = null;
      }
      if (chat && $("ai").open) {
        focusAnswer();
      }
    }
  }
}

let editor, surface, file, proposal, receipt, savedState;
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
  if (!previous) {
    $("ai").close();
    checkPanel.hidden = false;
  }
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
  document.querySelectorAll("[data-action],[data-doc],[data-format]").forEach((b) => {
    b.disabled = blocked || (b.hasAttribute("data-doc") && !editor);
  });
  $("undo").disabled = blocked || !receipt;
  $("chat-send").disabled = blocked || !aiReady();
  $("ai-reset").disabled = blocked;
  for (const el of document.querySelectorAll("#ai [data-cancel]")) el.disabled = blocked;
  for (const id of ["ai-form", "workspace"]) $(id).setAttribute("aria-busy", String(aiWaiting));
  const provider = {chatgpt:"ChatGPT 로그인",exaone:"LG EXAONE 키",openai:"OpenAI API 키",gemini:"Gemini API 키",claude:"Claude API 키"}[status.provider];
  text($("ai-provider"), status.recovery ? "ChatGPT 연결 확인 필요" : provider ? "전송 대상 · " + provider : "");
  $("ai-key-note").hidden = aiReady();
  $("save-file").disabled = blocked;
  $("apply").disabled = blocked || !proposal || (proposal.changes ? !proposal.changes.some(c => c.include) : proposal.text === proposal.command.replacement);
  $("filename").textContent = editor ? (modified ? "● " : "") + (file?.name || "새 문서.hwpx") : "";
  $("workspace").inert = blocked && !draft;
  if (surface) surface.inert = blocked;
  for (const b of turn.querySelectorAll("button")) b.disabled = blocked || !aiReady();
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
export function currentFrame() {
  return surface?.querySelector("iframe")?.contentWindow;
}
export async function isDirty() {
  if (modified || !editor) return modified;
  const state = await editor.getDocumentState();
  // Studio can retain dirty after notifySaved. Only suppress the warning
  // for the exact revision exported by this editor.
  if (savedState && state.documentEpoch === savedState.documentEpoch &&
      state.changeSeq === savedState.changeSeq && state.documentSha256 === savedState.documentSha256) return false;
  return state.dirty;
}
async function discard() {
  if (!editor) return true;
  let dirty = true;
  try {
    dirty = await isDirty();
  } catch {
    /* fail closed */
  }
  return !dirty || ask("저장하지 않은 변경이 있어요", "계속하면 변경한 내용이 사라져요.", "저장하지 않고 계속");
}
function encode(bytes) {
  if (studio.binary) return bytes;
  const parts = [];
  for (let i = 0; i < bytes.length; i += 24576)
    parts.push(btoa(String.fromCharCode(...bytes.subarray(i, i + 24576))));
  return parts.join("");
}
function decode(data) {
  if (data instanceof Uint8Array) return data.slice();
  return Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
}
const writingMotion = $("chat-motion");
// The OS preference sets the default. An explicit choice wins.
const motionEnabled = () => writingMotion.checked;
writingMotion.checked = !matchMedia("(prefers-reduced-motion: reduce)").matches;
try {
  const saved = localStorage.getItem(copy.motionKey);
  if (saved !== null) writingMotion.checked = saved === "true";
  else $("motion-note").hidden = writingMotion.checked;
} catch { /* Per-window preference when storage is disabled. */ }
writingMotion.onchange = () => {
  $("motion-note").hidden = true;
  try { localStorage.setItem(copy.motionKey, String(writingMotion.checked)); } catch {}
};

// Install the mask while the new frame is still hidden. Never block opening
// a valid document if Studio cannot provide the optional animation.
function prepareView(frame, message, timeout) {
  return new Promise(resolve => {
    const {port1, port2} = new MessageChannel();
    const finish = () => {
      clearTimeout(timer);
      port1.close();
      resolve();
    };
    const timer = setTimeout(finish, timeout);
    port1.onmessage = finish;
    try { frame.contentWindow.postMessage(message, studio.target, [port2]); }
    catch { finish(); }
  });
}

// Single Studio for ordinary files and fallback after a failed live session.
function stageStudio(chat) {
  const next = make("div", "surface staging");
  if (chat) next.classList.add("with-chat");
  next.inert = true;
  $("workspace").append(next);
  const started = performance.now();
  const ready = import("./studio-host.js")
    .then(({connectStudio}) => next.isConnected ? connectStudio(next) : null)
    .then(candidate => {
      if (chat && candidate) console.info("stage=studio_ready ms=" + Math.round(performance.now() - started));
      return candidate;
    })
    .catch(() => null);
  return {next, ready};
}

// Keep the original editor and its Rust write target until loading succeeds.
async function load(data, kind, source = null, generation = null, start = null, prepared = null) {
  const started = performance.now();
  const staged = prepared ? null : stageStudio(generation !== null);
  const next = prepared?.surface ?? staged.next;
  const candidate = prepared?.editor ?? await staged.ready;
  try {
    if (!candidate || (generation !== null && generation !== aiGen)) throw "studio";
    next.inert = generation !== null;
    if (!prepared) await candidate.loadFile(decode(data), source?.name || "새 문서.hwpx", { skipUnsavedGuard: true });
    if (generation !== null && generation !== aiGen) throw "cancelled";
    await invoke("docs_file_close", { acceptOpen: !!source });
  } catch {
    candidate?.destroy();
    next.remove();
    throw "studio";
  }
  if (!prepared) {
    const frame = next.querySelector("iframe");
    // Settle the native zoom before positioning the caret or measuring ink.
    await prepareView(frame, "andomi-fit-width", 1500);
    if (start) {
      try {
        await candidate.focusTarget({kind:"body_paragraph", ...start, charOffset:0, length:0});
      } catch { /* Keep the document usable if navigation fails. */ }
    }
    const motion = motionEnabled();
    if (kind === "generated" && (start || motion)) {
      const message = start ? (motion ? "andomi-writing-body" : "andomi-show-body") : "andomi-writing";
      await prepareView(frame, message, start ? 6000 : 1000);
    }
  }
  if (generation !== null && generation !== aiGen) {
    candidate.destroy();
    next.remove();
    // The backend has already detached the old write target.
    file = null;
    updateControls();
    return;
  }
  if (!prepared && generation !== null) live.dispose();
  clearReport();
  editor?.destroy();
  surface?.remove();
  if (generation === null) {
    $("ai").close();
    resetChat();
  }
  surface = next;
  editor = candidate;
  savedState = null;
  next.classList.remove("staging");
  if (!prepared && generation !== null) console.info("stage=studio ms=" + Math.round(performance.now() - started));
  $("home").hidden = true;
  file = source && { name: source.name, format: source.format };
  modified = kind === "generated";
  receipt = proposal = null;
  notify("문서를 열었어요.");
}
async function create() {
  if (!(await discard())) return;
  await load(await invoke("docs_create"), "new");
}
async function openFile() {
  if (!(await discard())) return;
  const source = await invoke("docs_file_open");
  await load(source.data, "open", source);
}
async function save(saveAs) {
  const snapshot = studio.binary ? await editor.getDocumentState() : null;
  const format = saveAs ? $("format").value : file?.format || "hwpx";
  const data = encode(await (format === "hwp" ? editor.exportHwp() : editor.exportHwpx()));
  file = await invoke("docs_file_save", { data, format, saveAs: saveAs || !file, ...(studio.binary ? {name:file?.name} : {}) });
  $("saveAs").close();
  await editor.notifySaved(file.name);
  savedState = snapshot;
  modified = false;
  notify(copy.saved);
  if (copy.autoCheckOnSave) autoCheck(data, "save");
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
    if (!copy.checkOnlyAfterAI) return autoCheck(data);
    return;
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
      frame?.contentWindow?.postMessage("andomi-before-apply", studio.target, [port2]);
    });
    port1.close();
    if (gen !== aiGen) return;
    receipt = await editor.applyTextCommand(command);
    frame?.contentWindow?.postMessage("andomi-applied", studio.target);
    modified = true;
    notify("문단을 바꿨어요. AI 메뉴에서 되돌릴 수 있어요.");
    if (copy.checkOnlyAfterAI) await refreshCheck(gen);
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
    if (copy.checkOnlyAfterAI) clearReport();
    else await refreshCheck(gen);
  } catch {
    throw "stale";
  } finally {
    receipt = null;
  }
}
const close = operation(async () => {
  if (await discard()) { live.dispose(); await invoke("docs_close"); }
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
  ai: () => {
    if (!$("ai").open) {
      if (lastDocument) {
        checkPanel.hidden = true;
        return resizeForChat(true);
      } else $("ai").showModal();
    }
    focusAnswer();
  },
  polish: operation(polish),
  polishAll: operation(polishAll),
  undo: operation(undo),
};
for (const dialog of document.querySelectorAll("dialog")) {
  dialog.addEventListener("close", () => {
    const note = dialog.querySelector(".dialog-error");
    if (note) text(note, "");
  });
}
async function resizeForChat(open) {
  const current = surface;
  const frame = current?.querySelector("iframe");
  const dialog = $("ai");
  const documentAtClick = lastDocument;
  const resize = frame && current.classList.contains("with-chat") !== open;
  // Studio recenters on iframe resize, so capture the position first.
  if (resize) await prepareView(frame, "andomi-remember-view", 300);
  if (surface !== current || dialog.open) return;
  if (open && lastDocument !== documentAtClick) return;
  // Reserve space and show the question in the same layout update.
  if (resize) current.classList.toggle("with-chat", open);
  if (open) {
    dialog.show();
    $("chat-input").focus();
  }
  if (!resize) return;
  await new Promise(requestAnimationFrame);
  if (surface === current) await prepareView(frame, "andomi-refit-width", 1500);
}
$("ai").addEventListener("close", () => {
  if (!$("ai").open) { live.dispose(); resizeForChat(false); }
});
function hideMenus() {
  for (const d of document.querySelectorAll("details")) d.open = false;
}
document.addEventListener("click", (event) => {
  const button = event.target.closest("button");
  if (!event.target.closest("summary")) hideMenus();
  if (button?.hasAttribute("data-cancel")) button.closest("dialog").close();
  if (button?.dataset.action) actions[button.dataset.action]();
});
window.addEventListener("pagehide",live.dispose);
window.addEventListener("blur", hideMenus);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") hideMenus();
});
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
  text($("before"), "");
  text($("after"), "");
  $("ai-pending").hidden = true;
  notify("전송 내용과 AI 응답을 지웠어요.");
}
async function start() {
  document.body.inert = true;
  await listen("ai://cooldown", ({payload: [code, ms]}) => {
    cooldowns.set(code, performance.now() + ms);
    refreshRetry?.();
  });
  await listen("ai://retry", ({payload: ms}) => {
    if (!aiWaiting) return;
    $("ai-progress").hidden = ms > 0;
    text($("ai-retry"), ms ? Math.ceil(ms / 1000) + "초 후 자동 재시도…" : "");
  });
  await listen("docs://cleared", clearAll);
  await listen("docs://chat",onChat);
  await listen("docs://draft",onDraft);
  await listen("docs://close", nativeClose);
  await listen("docs://status", (e) => {
    status = e.payload;
    updateControls();
  });
  const [current, rules] = await Promise.all([
    invoke("docs_status"),
    invoke("docs_rules"),
  ]);
  status = current;
  text($("rules-note"), rules.warning ? "규칙 파일을 읽지 못해 기본 서식을 사용해요." : rules.name);
  updateControls();
  document.body.inert = false;
}
start().catch(() => {
  notify("편집기 연결에 실패했어요. 창을 다시 열어 주세요.", true);
  invoke("docs_close").catch(() => {});
});
