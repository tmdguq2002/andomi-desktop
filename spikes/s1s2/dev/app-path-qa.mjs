// The app's real Rust path (docs_helper -> trial_ai/account -> HTTP) against a fake server.
//   node app-path-qa.mjs                 working tree
//   node app-path-qa.mjs --before <rev>  sources of <rev>; checks that the reported screen is reproduced
//   --only <text>                        scenarios whose name contains <text>
// The app sources are compiled unchanged except for the substitutions in app-path/build.rs.
import { AsyncLocalStorage } from "node:async_hooks";
import { execFileSync, spawn } from "node:child_process";
import { createHash, createSign, generateKeyPairSync, randomUUID } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { parseArgs, isDeepStrictEqual } from "node:util";

const { values: opt } = parseArgs({ options: { before: { type: "string" }, only: { type: "string" } } });
const root = fileURLToPath(new URL("../../../", import.meta.url));
const crate = fileURLToPath(new URL("app-path/", import.meta.url));
const tmp = mkdtempSync(join(tmpdir(), "andomi-app-path-"));
process.on("exit", () => rmSync(tmp, { recursive: true, force: true }));
const env = { ...process.env };
if (opt.before) {
  const tar = execFileSync("git", ["archive", opt.before, "spikes/s1s2/src-tauri/src"], {
    cwd: root, maxBuffer: 1 << 26,
  });
  execFileSync("tar", ["-x", "-C", tmp], { input: tar });
  env.APP_SRC = join(tmp, "spikes/s1s2/src-tauri/src");
}
execFileSync("cargo", ["build", "--offline", "--locked", "-q", "--target-dir", join(root, "target")], {
  cwd: crate, env, stdio: "inherit",
});
const bin = join(tmp, "harness");
writeFileSync(bin, readFileSync(join(root, "target/debug/andomi-app-path")), { mode: 0o755 });

const KEY = "test-key-SECRET-736", ACCESS = "test-access-SECRET", REFRESH = "test-refresh-SECRET";
const TEXT = "llm wiki 교육 결과보고", ASK = "어떤 문서로 쓸까요? ① 요지 ② 공문서 ③ 보고서";
const DOC = JSON.stringify({
  type: "gongmun", mode: "external", title: "수영장 안전점검 요청", receiver: "○○부장",
  body: [{ text: "수영장 안전점검을 요청합니다." }], attachments: [], decided: [],
});
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const check = (ok, what) => { if (!ok) throw Error(what); };
const eq = (a, b, what) => check(isDeepStrictEqual(a, b), `${what}: ${JSON.stringify(a)} (기대 ${JSON.stringify(b)})`);

// ---------- fake server (HTTP proxy: the request line keeps the real host) ----------
const json = (status, body, headers = {}) => ({ status, headers: { "content-type": "application/json", ...headers }, body: JSON.stringify(body) });
const exaone = (text) => json(200, { model: "k-exaone", choices: [{ finish_reason: "stop", message: { role: "assistant", content: text } }] });
const openai = (text) => json(200, { choices: [{ finish_reason: "stop", message: { role: "assistant", content: text } }] });
const claude = (text) => json(200, { role: "assistant", stop_reason: "end_turn", content: [{ type: "text", text }] });
const limit = (headers = {}, code = "rate_limit_exceeded") =>
  json(429, { error: { message: "limit", type: "rate_limit_error", code } }, { "x-request-id": "01a2baa2-fb00-7b8f-b0b3-f399e9b3d25a", ...headers });
const sse = (...events) => ({ status: 200, headers: { "content-type": "text/event-stream" }, body: events.map((e) => `data: ${JSON.stringify(e)}\n\n`).join("") });
const delta = (t) => ({ type: "response.output_text.delta", delta: t });
const gpt = (text) => sse({ type: "response.created" }, delta(text.slice(0, 5)), delta(text.slice(5)), { type: "response.completed" });
const models = json(200, { models: [{ slug: "gpt-6.1-terra", visibility: "list", supported_reasoning_levels: ["low"] }] });
const tokens = (n = "") => json(200, { access_token: ACCESS + n, refresh_token: REFRESH + n, expires_in: 3600, scope: "chatgpt.tokens.use.direct" });
const HOSTS = {
  exaone: "api.exaone.ai/v1/chat/completions", openai: "api.openai.com/v1/chat/completions",
  gemini: "generativelanguage.googleapis.com/v1beta/openai/chat/completions", claude: "api.anthropic.com/v1/messages",
  gpt: "api.openai.com/v1/responses", models: "api.openai.com/v1/models", token: "auth.openai.com/api/accounts/oauth/token",
};
// Each scenario has its own server, routes and request list, so they can run side by side.
const store = new AsyncLocalStorage(), cur = () => store.getStore();
async function serve(ctx) {
  const server = http.createServer(async (req, res) => {
    let body = "";
    for await (const c of req) body += c;
    const url = new URL(req.url), key = url.host + url.pathname;
    const name = Object.keys(HOSTS).find((k) => HOSTS[k] === key) ?? key;
    ctx.hits.push({ name, body, auth: req.headers.authorization ?? req.headers["x-api-key"] });
    const list = ctx.routes[name];
    let r = Array.isArray(list) ? (list.length > 1 ? list.shift() : list[0]) : list;
    if (typeof r === "function") r = await r(body);
    r ??= json(500, {});
    res.writeHead(r.status, r.headers).end(r.body);
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  ctx.proxy = "http://127.0.0.1:" + server.address().port;
  return () => { server.close(); server.closeAllConnections(); };
}
const count = (name) => cur().hits.filter((h) => h.name === name).length;
const sent = () => [...new Set(cur().hits.map((h) => h.name))].filter((n) => Object.hasOwn(HOSTS, n) && !["models", "token"].includes(n));

// ---------- app process ----------
const NAME = "kr.or.auc.andomi.spike-s1s2";
class App {
  constructor({ cred, token, consent = true, dpapi } = {}) {
    this.dir = mkdtempSync(join(tmp, "pc-"));
    this.data = join(this.dir, NAME);
    this.credFile = join(this.dir, "credentials", NAME + "_exaone-api-key");
    mkdirSync(this.data); mkdirSync(join(this.dir, "credentials"));
    if (cred != null) writeFileSync(this.credFile, cred);
    if (token) this.token = { host: "urn:uuid:h", client: "client-1", subject: "user-1", tokens: { access_token: ACCESS, refresh_token: REFRESH, scope: "chatgpt.tokens.use.direct", expires_in: 3600, expires_at: Math.floor(Date.now() / 1000) + (token === "expired" ? -10 : 3600), id_token: "" } };
    if (dpapi) writeFileSync(join(this.data, "chatgpt.dpapi"), dpapi);
    writeFileSync(join(this.data, "settings.json"), JSON.stringify({ aiConsent: consent, remindMinutes: 10 }));
    this.start();
  }
  set token(v) { writeFileSync(join(this.data, "chatgpt.dpapi"), Buffer.from(JSON.stringify(v)).map((b) => b ^ 0x5a)); }
  get token() { return JSON.parse(readFileSync(join(this.data, "chatgpt.dpapi")).map((b) => b ^ 0x5a).toString()); }
  get cred() { return existsSync(this.credFile) ? readFileSync(this.credFile, "utf8") : null; }
  get log() { const f = join(this.data, "ai.log"); return existsSync(f) ? readFileSync(f, "utf8") : ""; }
  start() {
    this.events = []; this.wait = new Map(); this.seq = 0;
    this.child = spawn(bin, [], { env: { PATH: process.env.PATH, HOME: this.dir, LOCALAPPDATA: this.dir, http_proxy: cur().proxy }, stdio: ["pipe", "pipe", "ignore"] });
    createInterface({ input: this.child.stdout }).on("line", (l) => {
      const m = JSON.parse(l);
      if (m.id) { this.wait.get(m.id)(m); this.wait.delete(m.id); }
      else if (m.open) this.browser?.(m.open);
      else this.events.push({ ...m, at: Date.now() });
    });
    this.child.once("exit", () => { for (const f of this.wait.values()) f({ err: "app_exited" }); });
  }
  stop() { this.child.kill(); }
  call(cmd, args = {}, win = cmd.startsWith("docs_") ? "docpanel" : "trial") {
    const id = ++this.seq;
    this.child.stdin.write(JSON.stringify({ id, win, cmd, args }) + "\n");
    return new Promise((r) => this.wait.set(id, r));
  }
  // What docpanel.js does for one message (requestAI -> consentForAI -> advance).
  async chat(text = TEXT, state = null) {
    const c = await this.call("docs_ai_consent", { agreed: false });
    if (c.err) return c;
    if (!c.ok.agreed) await this.call("docs_ai_consent", { agreed: true });
    return { ...(await this.call("docs_chat", { id: randomUUID(), state, text })), shown: c.ok.destination, asked: !c.ok.agreed };
  }
  retries() { return this.events.filter((e) => e.event === "ai://retry" && e.payload > 0).map((e) => e.payload); }
}

// ---------- scenarios ----------
const both = [], fixed = [], repro = [];
const add = (list) => (name, setup, routing, run) => list.push({ name, setup, routing, run });
const always = add(both), after = add(fixed), before = add(repro);
const GPT = { models, gpt: gpt(ASK), token: tokens("-2") };
const ALL = { ...GPT, exaone: exaone(ASK), openai: openai(ASK), gemini: openai(ASK), claude: claude(ASK) };
const SLOT = { exaone: KEY, openai: `"openai" ${KEY}`, gemini: `"gemini" ${KEY}`, claude: `"claude" ${KEY}`, chatgpt: `"chatgpt" andomi-account-v1` };

// Reproduction on the old sources: the reported screen and the user's ai.log.
before("재현 1 · ChatGPT 로그인 + EXAONE 키, EXAONE 429 → rate_limit", { cred: SLOT.exaone, token: true }, { ...ALL, exaone: limit() }, async (a) => {
  for (let i = 0; i < 4; i++) eq((await a.chat()).err, "rate_limit", "화면 오류");
  eq(sent(), ["exaone"], "전송 대상"); eq(count("exaone"), 4, "요청 수");
  const stages = a.log.trim().split("\n").map((l) => l.replace(/^\d+ /, "").replace(/ms=\d+/, "ms=N"));
  const once = ["stage=key_headers ms=N", "status=429 code=rate_limit_exceeded request_id=01a2baa2-fb00-7b8f-b0b3-f399e9b3d25a", "stage=chat_ai ms=N"];
  eq(stages, [...once, ...once, ...once, ...once], "사용자 ai.log와 같은 모양");
  eq((await a.call("chatgpt_connected")).ok, true, "설정에서는 ChatGPT 연결됨");
});
before("재현 2 · EXAONE이 1초 뒤 오라고 해도 바로 실패", { cred: SLOT.exaone }, { exaone: [limit({ "retry-after": "1" }), exaone(ASK)] }, async (a) => {
  eq((await a.chat()).err, "rate_limit", "화면 오류"); eq(count("exaone"), 1, "요청 수");
});
before("재현 3 · 로그인 성공 뒤 연결 칸 저장 실패 → EXAONE으로 전송", { cred: SLOT.exaone }, { ...ALL, exaone: limit() }, async (a) => {
  await login(a, true); eq((await a.chat()).err, "rate_limit", "화면 오류"); eq(sent().includes("exaone"), true, "EXAONE 전송");
});

after("ChatGPT 로그인 + EXAONE 키(429) → ChatGPT로 가고 질문이 나옴", { cred: SLOT.exaone, token: true }, { ...ALL, exaone: limit() }, async (a) => {
  const r = await a.chat(); eq(r.ok?.reply, ASK, "질문"); eq(sent(), ["gpt"], "전송 대상"); check(r.shown.includes("ChatGPT"), "표시 대상");
  eq((await a.call("docs_status")).ok.provider, "chatgpt", "창 표시");
});
after("EXAONE만, 429(retry-after 1) 뒤 200 → 자동 재시도로 질문", { cred: SLOT.exaone }, { exaone: [limit({ "retry-after": "1" }), exaone(ASK)] }, async (a) => {
  eq((await a.chat()).ok?.reply, ASK, "질문"); eq(count("exaone"), 2, "요청 수"); eq(a.retries().length, 1, "진행 표시");
});
after("EXAONE 429 계속 → 3회 뒤 exaone_limit, 연타해도 추가 요청 없음", { cred: SLOT.exaone }, { exaone: limit() }, async (a) => {
  const t = Date.now(); eq((await a.chat()).err, "exaone_limit", "화면 오류"); eq(count("exaone"), 3, "요청 수");
  eq(a.retries(), [2000, 4000], "대기 표시"); check(Date.now() - t < 9000, "총 대기");
  for (let i = 0; i < 4; i++) eq((await a.chat()).err, "exaone_limit", "연타"); eq(count("exaone"), 3, "연타 뒤 요청 수");
  cur().routes.exaone = exaone(ASK); await sleep(15500); eq((await a.chat()).ok?.reply, ASK, "15초 뒤 다시 보내기");
});
after("EXAONE 하루 한도 → 재시도 없이 exaone_day_limit", { cred: SLOT.exaone }, { exaone: limit({ "x-day-rate-limit-remaining": "0", "retry-after": "1" }) }, async (a) => {
  eq((await a.chat()).err, "exaone_day_limit", "화면 오류"); eq(count("exaone"), 1, "요청 수");
});
after("429 retry-after 60 → 기다리지 않고 한도 안내", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "60" }) }, async (a) => {
  eq((await a.chat()).err, "exaone_limit", "화면 오류"); eq(count("exaone"), 1, "요청 수");
});
after("retry-after-ms와 HTTP 날짜", { cred: SLOT.exaone }, { exaone: [limit({ "retry-after-ms": "2500", "retry-after": "9" }), limit({ "retry-after": new Date(Date.now() + 9000).toUTCString() }), exaone(ASK)] }, async (a) => {
  eq((await a.chat()).ok?.reply, ASK, "질문"); const w = a.retries(); eq(w[0], 2500, "ms 우선"); check(w[1] >= 4000 && w[1] <= 9000, "날짜 " + w[1]);
});
after("재시도 대기 중 취소 → 바로 끝나고 더 보내지 않음", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "8" }) }, async (a) => {
  const p = a.chat(); while (!a.retries().length) await sleep(20);
  const t = Date.now(); await a.call("docs_ai_cancel"); eq((await p).err, "cancelled", "결과"); check(Date.now() - t < 1000, "취소 시간");
  await sleep(300); eq(count("exaone"), 1, "요청 수"); cur().routes.exaone = exaone(ASK); eq((await a.chat()).ok?.reply, ASK, "취소 뒤 새 요청");
});
after("OpenAI 키 잔액 부족 → openai_quota, 재시도 없음", { cred: SLOT.openai }, { openai: limit({}, "insufficient_quota") }, async (a) => {
  eq((await a.chat()).err, "openai_quota", "화면 오류"); eq(count("openai"), 1, "요청 수");
});
after("ChatGPT 스트림 안의 rate_limit_exceeded → gpt_limit", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: sse({ type: "error", code: "rate_limit_exceeded" }) }, async (a) => {
  eq((await a.chat()).err, "gpt_limit", "화면 오류");
});
after("ChatGPT 429(일시) 뒤 200 → 자동 재시도", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: [limit({ "retry-after": "1" }), gpt(ASK)] }, async (a) => {
  eq((await a.chat()).ok?.reply, ASK, "질문"); eq(count("gpt"), 2, "요청 수"); eq(a.retries().length, 1, "진행 표시");
});
after("로그인 성공 뒤 연결 칸 저장 실패 → 알리고, 키로 보내지 않음", { cred: SLOT.exaone }, ALL, async (a) => {
  eq((await login(a, true)).err, "gpt_switch", "로그인 결과"); await a.chat(); eq(count("exaone"), 0, "EXAONE 요청 수");
});
after("EXAONE 사용 중 동의 → ChatGPT로 대상이 바뀌면 동의를 다시 받음", { cred: SLOT.exaone, token: true, consent: true }, ALL, async (a) => {
  const r = await a.chat(); check(r.asked, "EXAONE에 대한 이전 동의로 " + sent() + "에 전송됨");
});
always("읽을 수 없는 chatgpt.dpapi + EXAONE 키 → EXAONE을 계속 쓸 수 있음", { cred: SLOT.exaone, dpapi: "broken" }, ALL, async (a) => {
  const r = await a.chat(), p = await a.call("ai_provider"), out = await a.call("account_action", { provider: "chatgpt", action: "logout" });
  check(r.ok, `문서 ${r.err}, 설정 ${p.err}, ChatGPT 연결 해제 ${out.err}`);
});
after("로그아웃 → 남은 EXAONE 키로 바뀌고 동의를 다시 받음", { cred: SLOT.exaone, token: true }, { ...ALL, "auth.openai.com/.well-known/openid-configuration": json(200, { issuer: "http://auth.openai.com", revocation_endpoint: "http://auth.openai.com/revoke" }), "auth.openai.com/revoke": json(200, {}) }, async (a) => {
  await a.call("exaone_key_delete", { provider: "chatgpt" }); eq((await a.call("account_action", { provider: "chatgpt", action: "logout" })).ok, null, "로그아웃");
  eq((await a.call("ai_provider")).ok, "exaone", "대상"); const r = await a.chat(); eq([r.asked, r.ok?.reply, sent().includes("gpt")], [true, ASK, false], "동의·전송");
});
after("ai.log에 제공자·단계·상태·request id·한도 헤더", { cred: SLOT.exaone }, { exaone: limit({ "x-minute-rate-limit": "60", "x-minute-rate-limit-remaining": "0", "x-day-rate-limit-remaining": "0" }) }, async (a) => {
  await a.chat(); check(/provider=exaone stage=chat status=429 request_id=01a2baa2-\S+ .*day_remaining=0 .*minute_remaining=0 minute_limit=60/.test(a.log), a.log);
});

// Every credential slot value, with and without a ChatGPT session.
const slots = { ...SLOT, "없음": null, google: `"google" andomi-account-v1`, claudecode: `"claudecode" andomi-account-v1`, codex: `"codex" andomi-account-v1`, "깨진 값": "a b" };
for (const [slot, cred] of Object.entries(slots)) for (const token of [false, true])
  after(`저장소 · 연결 칸 ${slot} · ChatGPT 토큰 ${token ? "있음" : "없음"}`, { cred, token }, ALL, async (a) => {
    const known = Object.hasOwn(SLOT, slot), target = known && token ? "gpt" : slot;
    const r = await a.chat(), p = await a.call("ai_provider");
    if (!known) return eq([r.err, sent()], ["invalid_key", []], "보내지 않음");
    if (slot === "chatgpt" && !token) return eq([r.err, sent()], ["gpt_login", []], "로그인 요청");
    eq([r.ok?.reply, sent()], [ASK, [target]], "전송 대상"); eq(p.ok, target === "gpt" ? "chatgpt" : target, "표시와 전송 일치");
  });

always("ChatGPT · 스트림 질문, 모델 목록 5분 재사용, 두 번째 턴 기록", { cred: SLOT.chatgpt, token: true }, GPT, async (a) => {
  const one = await a.chat(); eq(one.ok?.reply, ASK, "질문"); check(a.events.some((e) => e.event === "docs://chat"), "스트림 이벤트");
  eq((await a.chat("③ 보고서로 해 줘", one.ok.state)).ok?.reply, ASK, "두 번째 턴"); eq([count("models"), count("gpt")], [1, 2], "요청 수");
  const h = cur().hits.filter((x) => x.name === "gpt").at(-1); eq(h.auth, "Bearer " + ACCESS, "인증"); const b = JSON.parse(h.body);
  eq([b.model, b.store, b.input.map((m) => m.role)], ["gpt-6.1-terra", false, ["user", "assistant", "user"]], "요청 본문");
});
always("ChatGPT · 응답 중 창 상태는 연결됨", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: async () => (await sleep(800), gpt(ASK)) }, async (a) => {
  const p = a.chat(); while (!count("gpt")) await sleep(20); eq((await a.call("docs_status")).ok.ai, "saved", "상태"); eq((await p).ok?.reply, ASK, "질문");
});
always("ChatGPT · 토큰 만료 → 갱신해 저장하고 전송", { cred: SLOT.chatgpt, token: "expired" }, GPT, async (a) => {
  eq((await a.chat()).ok?.reply, ASK, "질문"); eq([count("token"), a.token.tokens.access_token, cur().hits.at(-1).auth], [1, ACCESS + "-2", "Bearer " + ACCESS + "-2"], "갱신");
});
always("ChatGPT · 갱신 거절(invalid_grant 400) → 다시 로그인", { cred: SLOT.chatgpt, token: "expired" }, { ...GPT, token: json(400, { error: "invalid_grant" }) }, async (a) => {
  eq((await a.chat()).err, "gpt_login", "화면 오류"); eq(count("gpt"), 0, "요청 수");
});
always("ChatGPT · 응답 401 → 다시 로그인", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: json(401, {}) }, async (a) => eq((await a.chat()).err, "gpt_login", "화면 오류"));
always("ChatGPT · 모델 목록 비어 있음", { cred: SLOT.chatgpt, token: true }, { ...GPT, models: json(200, { models: [] }) }, async (a) => eq((await a.chat()).err, "gpt_no_models", "화면 오류"));
always("ChatGPT · 요금제 한도 429 → gpt_limit, 1회만", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: limit({}, "subscription_sharing_usage_limit_exceeded") }, async (a) => {
  eq((await a.chat()).err, "gpt_limit", "화면 오류"); eq(count("gpt"), 1, "요청 수");
});
always("ChatGPT · 추론 옵션 400 → 옵션 없이 다시", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: [json(400, { error: { code: "unsupported_parameter" } }), gpt(ASK)] }, async (a) => {
  eq((await a.chat()).ok?.reply, ASK, "질문"); eq("reasoning" in JSON.parse(cur().hits.at(-1).body), false, "옵션 제거");
});
always("ChatGPT · 503 → 서버 혼잡", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: json(503, {}) }, async (a) => eq((await a.chat()).err, "ai_unavailable", "화면 오류"));
always("ChatGPT · 도중 끊김", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: sse(delta("어떤")) }, async (a) => eq((await a.chat()).err, "stream_interrupted", "화면 오류"));
always("EXAONE · 401 → 키 확인", { cred: SLOT.exaone }, { exaone: json(401, { error: { code: "invalid_api_key" } }) }, async (a) => eq((await a.chat()).err, "authentication", "화면 오류"));
always("EXAONE · 키 등록부터 질문까지", { consent: false }, { exaone: [exaone("안녕하세요"), exaone(ASK)] }, async (a) => {
  eq((await a.call("exaone_key_save", { key: KEY, provider: "exaone" })).ok, "saved", "등록"); eq(a.cred, KEY, "저장"); const r = await a.chat(); eq([r.asked, r.ok?.reply], [true, ASK], "동의·질문");
});
for (const [name, setup, reply, host] of [["ChatGPT", { cred: SLOT.chatgpt, token: true }, gpt, "gpt"], ["EXAONE", { cred: SLOT.exaone }, exaone, "exaone"]])
  always(`${name} · 질문 → [[작성]] → 문서(hwpx) 생성`, setup, { ...GPT, [host]: [reply(ASK), reply("[[작성]]"), reply(DOC)] }, async (a) => {
    const one = await a.chat(), two = await a.chat("공문서로 바로 써 줘", one.ok.state); eq(two.ok?.next, "write", "작성 전환");
    const d = await a.call("docs_draft", { id: randomUUID(), state: two.ok.state, text: null }); check(d.ok, "문서 오류 " + d.err);
    check(Buffer.from(d.ok.data, "base64").subarray(0, 2).toString() === "PK", "hwpx"); eq(count(host), 3, "요청 수");
  });
always("로그인 전체 흐름 → 연결 칸이 ChatGPT로 바뀌고 전송", { cred: SLOT.exaone }, ALL, async (a) => {
  eq((await login(a)).err, undefined, "로그인"); eq(a.cred, SLOT.chatgpt, "연결 칸"); eq((await a.chat()).ok?.reply, ASK, "질문"); eq(sent().at(-1), "gpt", "전송 대상"); eq(count("exaone"), 0, "EXAONE 요청 수");
});

always("ChatGPT 로그인 창을 열어 둔 동안에도 EXAONE으로 문서 대화 가능", { cred: SLOT.exaone }, ALL, async (a) => {
  const opened = new Promise((r) => { a.browser = r; });
  a.call("account_action", { provider: "chatgpt", action: "login" }); await opened;
  const r = await a.chat(), s = await a.call("docs_status"); await a.call("account_cancel");
  eq([r.err, r.ok?.reply, s.ok.ai], [undefined, ASK, "saved"], "오류·답·창 상태");
});

// Plays the browser and OpenAI's authorization server.
const rsa = generateKeyPairSync("rsa", { modulusLength: 2048 });
async function login(a, denyWrite = false) {
  let nonce, challenge;
  const b64 = (v) => Buffer.from(typeof v === "string" ? v : JSON.stringify(v)).toString("base64url");
  Object.assign(cur().routes, {
    "auth.openai.com/.well-known/openid-configuration": json(200, { issuer: "http://auth.openai.com", jwks_uri: "http://auth.openai.com/jwks" }),
    "auth.openai.com/jwks": json(200, { keys: [{ ...rsa.publicKey.export({ format: "jwk" }), kid: "k" }] }),
    token: (body) => {
      check(createHash("sha256").update(new URLSearchParams(body).get("code_verifier")).digest("base64url") === challenge, "PKCE");
      const signed = b64({ alg: "RS256", kid: "k" }) + "." + b64({ iss: "http://auth.openai.com", aud: "client-1", nonce, exp: Math.floor(Date.now() / 1000) + 600, sub: "user-1" });
      return json(200, { ...JSON.parse(tokens().body), id_token: signed + "." + createSign("RSA-SHA256").update(signed).sign(rsa.privateKey, "base64url") });
    },
  });
  if (denyWrite) writeFileSync(a.credFile.replace(/\.[^.]*$/, "") + ".deny-write", "");
  a.browser = async (url) => {
    const q = new URL(url).searchParams; nonce = q.get("nonce"); challenge = q.get("code_challenge");
    await fetch(`${q.get("redirect_uri")}?state=${q.get("state")}&client_id=client-1&code=abc`);
  };
  let r = await a.call("account_action", { provider: "chatgpt", action: "login" });
  if (opt.before && !r.err) r = await a.call("exaone_key_save", { key: "", provider: "chatgpt" }); // old trial.js
  return r;
}

async function runOne(s) {
  const ctx = { hits: [], routes: Object.fromEntries(Object.entries(s.routing).map(([k, v]) => [k, Array.isArray(v) ? [...v] : v])) };
  const close = await serve(ctx);
  s.error = await store.run(ctx, async () => {
    const app = new App(s.setup);
    try {
      await Promise.race([s.run(app), sleep(60000).then(() => { throw Error("60초 초과"); })]);
      for (const secret of [KEY, ACCESS, REFRESH, "llm wiki", "client-1"]) check(!app.log.includes(secret), "ai.log에 비밀 또는 내용");
    } catch (e) { return e.message; } finally { app.stop(); }
  });
  close();
}
const list = [...(opt.before ? repro : fixed), ...both].filter((s) => !opt.only || s.name.includes(opt.only));
const queue = [...list];
await Promise.all(Array.from({ length: 6 }, async () => { while (queue.length) await runOne(queue.shift()); }));
for (const s of list) console.log((s.error ? "실패  " : "통과  ") + s.name + (s.error ? "\n      " + s.error : ""));
const fail = list.filter((s) => s.error).length;
console.log(`\n통과 ${list.length - fail} · 실패 ${fail} (${opt.before ? "수정 전 " + opt.before : "작업 폴더"})`);
process.exit(fail ? 1 : 0);
