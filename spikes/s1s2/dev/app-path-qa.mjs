// The app's real Rust path (docs_helper -> trial_ai/account -> HTTP) against a fake server.
//   node app-path-qa.mjs                 working tree
//   node app-path-qa.mjs --before <rev>  sources of <rev>; checks that the reported screen is reproduced
//   --only <text>                        scenarios whose name contains <text>
// The "화면" scenarios drive the real docpanel.html / trial.html in Chromium against the same
// Rust process. They need PUPPETEER=<puppeteer-core.js> CHROME=<chrome> (and NO_SANDBOX=1 here).
// The app sources are compiled unchanged except for the substitutions in app-path/build.rs.
import { AsyncLocalStorage } from "node:async_hooks";
import { execFileSync, spawn } from "node:child_process";
import { createHash, createSign, generateKeyPairSync, randomUUID } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath, pathToFileURL } from "node:url";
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
      else { this.events.push({ ...m, at: Date.now() }); this.onEvent?.(m); }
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
after("ChatGPT 스트림 안의 rate_limit_exceeded → gpt_busy", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: sse({ type: "error", code: "rate_limit_exceeded" }) }, async (a) => {
  eq((await a.chat()).err, "gpt_busy", "화면 오류");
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
// `hold` runs while the browser is open, before the user finishes signing in.
async function login(a, denyWrite = false, hold = async () => {}) {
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
    await hold();
    await fetch(`${q.get("redirect_uri")}?state=${q.get("state")}&client_id=client-1&code=abc`);
  };
  let r = await a.call("account_action", { provider: "chatgpt", action: "login" });
  if (opt.before && !r.err) r = await a.call("exaone_key_save", { key: "", provider: "chatgpt" }); // old trial.js
  return r;
}

// ---------- R31 QA2: consent, damaged login, waiting login, Medium/Low paths ----------
const gate = () => { let open; const p = new Promise((r) => { open = r; }); return { p, open }; };
const file = (a) => join(a.data, "chatgpt.dpapi");
const prefs = (a) => JSON.parse(readFileSync(join(a.data, "settings.json"), "utf8"));
const REVOKE = { "auth.openai.com/.well-known/openid-configuration": json(200, { issuer: "http://auth.openai.com", revocation_endpoint: "http://auth.openai.com/revoke" }), "auth.openai.com/revoke": json(200, {}) };
const PLAN = `{"intent":"schedule","title":"회의","date":"${new Date().getFullYear() + 1}-06-01","start":null,"end":null,"allDay":true}`;
const slow = (g, reply) => async () => { await g.p; return reply; };
const raw = (a) => a.call("docs_chat", { id: randomUUID(), state: null, text: TEXT });
const logout = (a) => a.call("account_action", { provider: "chatgpt", action: "logout" });
const GOOD = { host: "urn:uuid:h", client: "client-1", subject: "user-1", tokens: { access_token: ACCESS, refresh_token: REFRESH, scope: "chatgpt.tokens.use.direct", expires_in: 3600, expires_at: Math.floor(Date.now() / 1000) + 3600, id_token: "" } };

for (const [what, slot, token] of [["EXAONE", SLOT.exaone, false], ["ChatGPT", SLOT.chatgpt, true]])
  after(`동의 · 제공자 기록이 없는 옛 동의 + ${what} → 다시 묻지 않음`, { cred: slot, token }, ALL, async (a) => {
    const r = await a.chat(); eq([r.asked, r.ok?.reply], [false, ASK], "동의·답");
  });
after("동의 · 바뀐 대상에 동의하면 앱을 다시 켜도 묻지 않고, 원래 대상으로 돌아오면 다시 물음", { cred: SLOT.exaone, token: true }, { ...ALL, ...REVOKE }, async (a) => {
  eq((await a.chat()).asked, true, "ChatGPT 첫 동의"); eq(prefs(a).aiConsentProvider, "chatgpt", "저장된 제공자");
  a.stop(); await sleep(200); a.start(); eq((await a.chat()).asked, false, "다시 켠 뒤");
  eq((await logout(a)).err, undefined, "로그아웃"); const r = await a.chat(); eq([r.asked, r.ok?.reply], [true, ASK], "EXAONE 재동의");
});
after("동의 · 확인 창을 보는 동안 대상이 바뀌면 그 동의를 거절", { cred: SLOT.exaone, consent: false }, ALL, async (a) => {
  await a.call("docs_ai_consent", { agreed: false }); a.token = GOOD;
  eq((await a.call("docs_ai_consent", { agreed: true })).err, "provider_mismatch", "동의"); eq((await raw(a)).err !== undefined, true, "전송 거절");
  eq([prefs(a).aiConsent, sent()], [false, []], "저장·전송");
});
after("동의 · 동의한 뒤 보내기 직전에 대상이 바뀌면 전송하지 않음", { cred: SLOT.exaone }, ALL, async (a) => {
  eq((await a.call("docs_ai_consent", { agreed: false })).ok.agreed, true, "EXAONE 동의"); a.token = GOOD;
  eq((await raw(a)).err, "provider_mismatch", "결과"); eq(sent(), [], "전송");
});
after("동의 · 일정 창도 제공자별로 확인하고, 문서 창 동의와 공유", { cred: SLOT.exaone, token: true }, { ...ALL, gpt: gpt(PLAN) }, async (a) => {
  eq((await a.call("ai_consent_status", { provider: "chatgpt" })).ok, false, "옛 EXAONE 동의");
  eq((await a.call("exaone_schedule", { message: "회의", provider: "chatgpt" })).err, "consent_required", "동의 전");
  eq((await a.call("exaone_schedule", { message: "회의", provider: "exaone" })).err, "provider_mismatch", "이전 대상"); eq(sent(), [], "전송");
  eq((await a.call("ai_consent_save", { provider: "chatgpt", agreed: true })).ok, true, "동의");
  eq((await a.call("exaone_schedule", { message: "회의", provider: "chatgpt" })).ok?.title, "회의", "일정"); eq((await a.call("docs_ai_consent", { agreed: false })).ok.agreed, true, "문서 창");
});
after("동의 · 다른 키를 등록하면 다시 물음", { cred: SLOT.exaone }, ALL, async (a) => {
  eq((await a.call("exaone_key_save", { key: KEY + "x", provider: "exaone" })).ok, "saved", "등록"); eq((await a.chat()).asked, true, "동의");
});

for (const [what, dpapi] of [["내용 손상", "broken"], ["0바이트", ""]])
  after(`손상 · ${what} → 해제에 동의하면 파일을 지우고 EXAONE으로 전송`, { cred: SLOT.exaone, dpapi }, ALL, async (a) => {
    writeFileSync(file(a), dpapi);
    eq((await a.call("docs_status")).ok.recovery, true, "창 상태"); const c = (await a.call("docs_ai_consent", { agreed: false })).ok;
    eq([c.agreed, c.recovery, c.provider], [false, true, "exaone"], "복구 안내"); eq((await raw(a)).err, "consent_required", "동의 전"); eq([existsSync(file(a)), sent()], [true, []], "동의 전 파일·전송");
    const r = await a.chat(); eq([r.ok?.reply, sent(), existsSync(file(a))], [ASK, ["exaone"], false], "답·전송·파일"); eq((await a.call("docs_status")).ok.recovery, false, "복구 뒤 상태");
  });
after("손상 · 안내를 보는 동안 다시 로그인했으면 새 토큰을 지우지 않음", { cred: SLOT.exaone, dpapi: "broken" }, ALL, async (a) => {
  await a.call("docs_ai_consent", { agreed: false }); a.token = GOOD;
  eq((await a.call("docs_ai_consent", { agreed: true })).err, "provider_mismatch", "결과"); eq(a.token.tokens.access_token, ACCESS, "토큰");
});
after("손상 · 로그인을 취소하면 파일 그대로, 다시 로그인하면 복구", { cred: SLOT.exaone, dpapi: "broken" }, ALL, async (a) => {
  const g = gate(), p = login(a, false, async () => { g.open(); await new Promise(() => {}); }); await g.p;
  await a.call("account_cancel"); eq((await p).err, "login_cancelled", "취소"); eq(readFileSync(file(a), "utf8"), "broken", "파일");
  eq((await login(a)).err, undefined, "로그인"); const r = await a.chat(); eq([r.asked, r.ok?.reply, sent()], [true, ASK, ["gpt"]], "동의·답·전송");
});
after("손상 · 연결 칸이 ChatGPT뿐일 때 안내하고 연결 해제로 복구", { cred: SLOT.chatgpt, dpapi: "broken" }, ALL, async (a) => {
  eq((await a.chat()).err, "gpt_storage", "문서"); eq((await a.call("chatgpt_connected")).err, "gpt_storage", "설정"); eq((await logout(a)).err, undefined, "해제"); eq(existsSync(file(a)), false, "파일");
  eq((await login(a)).err, undefined, "로그인"); eq((await a.chat()).ok?.reply, ASK, "답");
});
after("손상 · 일정 창은 아무 데도 보내지 않고, 새 EXAONE 키 등록은 가능", { cred: SLOT.exaone, dpapi: "broken" }, ALL, async (a) => {
  eq((await a.call("ai_provider")).err, "gpt_storage", "대상"); eq((await a.call("exaone_schedule", { message: "회의", provider: "exaone" })).err, "gpt_storage", "일정"); eq(sent(), [], "전송");
  eq((await a.call("exaone_key_save", { key: KEY + "x", provider: "exaone" })).ok, "saved", "등록"); eq((await a.chat()).ok?.reply, ASK, "답");
});

after("로그인 대기 · EXAONE으로 문서·일정·키 등록, 취소 뒤에도 그대로", { cred: SLOT.exaone }, { ...ALL, exaone: exaone(PLAN) }, async (a) => {
  const g = gate(), p = login(a, false, async () => { g.open(); await new Promise(() => {}); }); await g.p;
  eq((await a.call("ai_provider")).ok, "exaone", "대상"); eq((await a.call("exaone_schedule", { message: "회의", provider: "exaone" })).ok?.title, "회의", "일정");
  cur().routes.exaone = exaone(ASK); eq((await a.chat()).ok?.reply, ASK, "문서"); eq((await a.call("exaone_test")).ok, "ok", "연결 확인");
  eq((await a.call("account_action", { provider: "chatgpt", action: "login" })).err, "busy", "두 번째 로그인");
  await a.call("account_cancel"); eq((await p).err, "login_cancelled", "취소"); const r = await a.chat(); eq([r.asked, r.ok?.reply], [false, ASK], "취소 뒤"); eq(sent(), ["exaone"], "전송");
});
after("로그인 대기 · EXAONE 답변 중 로그인이 끝나면 그 답은 취소되고 새 대상에 다시 동의", { cred: SLOT.exaone }, ALL, async (a) => {
  const reply = gate(), opened = gate(), finish = gate(); cur().routes.exaone = slow(reply, exaone(ASK));
  const p = login(a, false, async () => { opened.open(); await finish.p; }); await opened.p;
  const chat = a.chat(); while (!count("exaone")) await sleep(20);
  finish.open(); eq((await p).err, undefined, "로그인"); reply.open(); check(["cancelled", "provider_mismatch"].includes((await chat).err), "이전 답변이 취소되지 않음"); eq(count("gpt"), 0, "동의 전 전송");
  const r = await a.chat(); eq([r.asked, r.ok?.reply], [true, ASK], "새 대상");
});
after("로그인 대기 · 해제 요청이 늦어도 EXAONE 키로 돌아가 쓸 수 있음", { cred: SLOT.exaone, token: true }, { ...ALL, ...REVOKE, "auth.openai.com/revoke": json(500, {}) }, async (a) => {
  eq((await logout(a)).err, "gpt_revoke", "해제"); eq((await a.call("ai_provider")).ok, "exaone", "대상"); const r = await a.chat(); eq([r.asked, r.ok?.reply], [true, ASK], "동의·답");
});

after("L1 · 한도에 걸린 뒤 다른 EXAONE 키를 등록하면 바로 쓸 수 있음", { cred: SLOT.exaone }, { ...ALL, exaone: limit({ "retry-after": "60" }) }, async (a) => {
  eq((await a.chat()).err, "exaone_limit", "이전 키"); cur().routes.exaone = exaone(ASK);
  eq((await a.call("exaone_key_save", { key: KEY + "x", provider: "exaone" })).ok, "saved", "등록"); eq((await a.chat()).err, undefined, "새 키로 보낸 결과");
});
after("L1 · EXAONE 한도 뒤 ChatGPT로 로그인하면 바로 쓸 수 있음", { cred: SLOT.exaone }, { ...ALL, exaone: limit({ "retry-after": "60" }) }, async (a) => {
  eq((await a.chat()).err, "exaone_limit", "EXAONE"); await login(a); eq((await a.chat()).ok?.reply, ASK, "ChatGPT");
});
after("L2 · ChatGPT의 일시적인 429와 요금제 한도를 다른 오류로 구분", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: limit({ "retry-after": "60" }) }, async (a) => {
  check((await a.chat()).err !== "gpt_limit", "일시 429도 gpt_limit(\"사용 한도 도달\")");
});

// ---------- real pages in Chromium, bridged to the same Rust process ----------
const UI = fileURLToPath(new URL("../ui/", import.meta.url));
let chrome;
const browser = () => (chrome ??= import(pathToFileURL(process.env.PUPPETEER).href).then(({ default: p }) => p.launch({
  executablePath: process.env.CHROME,
  args: [...(process.env.NO_SANDBOX ? ["--no-sandbox"] : []), "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows"],
})));
async function open(a, win) {
  const page = await (await (await browser()).createBrowserContext()).newPage();
  page.setDefaultTimeout(8000);
  const csp = JSON.parse(readFileSync(UI + "../src-tauri/tauri.conf.json", "utf8")).app.security.csp;
  await page.setRequestInterception(true);
  page.on("request", (r) => {
    const { origin, pathname } = new URL(r.url()), path = UI + pathname.slice(1);
    if (origin !== "http://tauri.localhost" || !existsSync(path)) return r.respond({ status: 404 });
    const type = { html: "text/html", js: "text/javascript", css: "text/css", png: "image/png" }[pathname.split(".").pop()];
    r.respond({ body: readFileSync(path), contentType: type, headers: { "Content-Security-Policy": csp } });
  });
  await page.exposeFunction("__call", (cmd, args) => a.call(cmd, args, win));
  await page.evaluateOnNewDocument(() => {
    const on = {};
    window.__emit = (event, payload) => (on[event] ?? []).forEach((f) => f({ event, payload }));
    // The schedule store and bubble are outside the harness.
    const local = { trial_status: { state: "unlocked", items: [] }, trial_bubble: { side: "top", offset: 100 }, reminder_get: 10, reminder_status: { minutes: 10, count: 0, next: null, checked: 1, failure: null }, docs_close: "ok" };
    window.__TAURI__ = {
      core: { async invoke(cmd, args = {}) {
        if (Object.hasOwn(local, cmd)) return local[cmd];
        const r = await window.__call(cmd, args);
        if ("err" in r) throw r.err;
        return r.ok;
      } },
      event: { async listen(name, f) { (on[name] ??= []).push(f); return () => {}; } },
    };
  });
  a.onEvent = (m) => { if (m.to === win) page.evaluate((e, p) => window.__emit(e, p), m.event, m.payload).catch(() => {}); };
  await page.goto(`http://tauri.localhost/${win}.html`);
  const t = {
    page, text: (s) => page.$eval(s, (e) => e.textContent), has: (s, re, timeout) => page.waitForFunction((s, r) => new RegExp(r).test(document.querySelector(s)?.textContent ?? ""), { timeout: timeout ?? 8000, polling: 50 }, s, re.source).catch(async () => { throw Error(`${s}에 ${re} 없음: ${(await t.text(s).catch(() => "(없음)")).slice(0, 200)}`); }),
    click: (s) => page.waitForSelector(s + ":enabled", { visible: true }).then(() => page.$eval(s, (e) => e.click())),
    idle: () => sleep(200).then(() => page.waitForSelector('#content[aria-busy="false"]')), // trial.js
    // docpanel.js
    async say(text = TEXT) { await page.$eval("#chat-input", (e, v) => { e.value = v; }, text); await t.click("#chat-send"); },
    async agree() { await page.$eval("#ai-safe", (e) => e.click()); await t.click("#ask-yes"); },
    retry: () => page.$eval("#chat-log .error button", (b) => ({ off: b.disabled, text: b.textContent })),
  };
  if (win === "docpanel") { await page.waitForFunction(() => !document.body.inert && document.querySelector("#rules-note").textContent); await page.$eval('#home [data-action="ai"]', (e) => e.click()); await page.waitForSelector("#ai[open]"); }
  else await page.waitForFunction(() => document.querySelector("#content").getAttribute("aria-busy") === "false" && !/확인 필요/.test(document.querySelector("#badge").textContent) || /ChatGPT 연결 확인/.test(document.querySelector("#badge").textContent));
  return t;
}
const settings = async (t) => { if (await t.page.$eval("#ai", (e) => e.hidden)) { await t.page.$eval('[aria-controls="ai"]', (e) => e.click()); } await t.page.waitForSelector("#ai:not([hidden])"); };
const screen = process.env.PUPPETEER && process.env.CHROME ? after : () => {};

screen("화면 · H1 전송 대상이 ChatGPT로 바뀌면 OpenAI를 밝혀 다시 묻고, 취소하면 보내지 않음", { cred: SLOT.exaone, token: true }, ALL, async (a) => {
  const t = await open(a, "docpanel"); eq(await t.text("#ai-provider"), "전송 대상 · ChatGPT 로그인", "표시"); await t.say();
  await t.has("#ask-title", /AI 전송 대상 확인/); await t.has("#ask-text", /OpenAI|ChatGPT/); await t.click("#ask-no"); await sleep(300); eq(sent(), [], "취소 뒤 전송");
  await t.say(); await t.page.waitForSelector("#ask[open]"); await t.agree(); await t.has("#chat-log", /어떤 문서로 쓸까요/); eq(sent(), ["gpt"], "전송");
});
screen("화면 · H2 손상 안내 → 취소하면 파일 유지, 동의하면 EXAONE으로 대화", { cred: SLOT.exaone, dpapi: "broken" }, ALL, async (a) => {
  const t = await open(a, "docpanel"); eq(await t.text("#ai-provider"), "ChatGPT 연결 확인 필요", "표시"); await t.say();
  await t.has("#ask-text", /손상된 ChatGPT 연결 파일을 삭제/); await t.click("#ask-no"); await sleep(300); eq([existsSync(file(a)), sent()], [true, []], "취소 뒤");
  await t.say(); await t.page.waitForSelector("#ask[open]"); await t.agree(); await t.has("#chat-log", /어떤 문서로 쓸까요/);
  eq([existsSync(file(a)), sent(), await t.text("#ai-provider")], [false, ["exaone"], "전송 대상 · LG EXAONE 키"], "동의 뒤");
});
screen("화면 · H2 설정 창에서 손상을 알리고 [연결 해제]로 EXAONE 복구", { cred: SLOT.exaone, dpapi: "broken" }, ALL, async (a) => {
  const t = await open(a, "trial"); await settings(t); await t.has("#badge", /ChatGPT 연결 확인 필요/); await t.has("#key-note", /연결 정보를 읽을 수 없습니다/);
  await t.click("#logout"); await t.page.waitForSelector("dialog[open]"); await t.click("#accept"); await t.has("#badge", /전송 대상 · .*EXAONE/); await t.has("#feedback", /해제했습니다/); eq(existsSync(file(a)), false, "파일");
});
screen("화면 · H3 로그인 대기 중 문서 창에서 EXAONE 대화", { cred: SLOT.exaone }, ALL, async (a) => {
  const g = gate(), p = login(a, false, async () => { g.open(); await new Promise(() => {}); }); await g.p;
  const t = await open(a, "docpanel"); eq([await t.text("#ai-provider"), await t.page.$eval("#ai-key-note", (e) => e.hidden)], ["전송 대상 · LG EXAONE 키", true], "표시");
  await t.say(); await t.has("#chat-log", /어떤 문서로 쓸까요/); await a.call("account_cancel"); await p;
});
screen("화면 · 설정에서 로그인하면 연결 칸이 ChatGPT로 바뀌고, 해제하면 미등록", { cred: SLOT.exaone }, ALL, async (a) => {
  const t = await open(a, "trial"); await settings(t); await t.has("#badge", /EXAONE/);
  const call = a.call, ctx = cur(); // The fake browser finishes the sign-in that the page starts.
  a.call = (cmd, args, win) => { if (cmd !== "account_action") return call.call(a, cmd, args, win); a.call = call; return store.run(ctx, () => login(a)); };
  await t.page.select("#provider", "chatgpt"); await t.idle(); await t.click("#save"); await t.has("#feedback", /연결했어요/); await t.has("#badge", /전송 대상 · ChatGPT 로그인/); eq(a.cred, SLOT.chatgpt, "연결 칸");
  Object.assign(cur().routes, REVOKE); await settings(t); await t.idle(); await t.click("#delete"); await t.page.waitForSelector("dialog[open]"); await t.click("#accept"); await t.has("#feedback", /해제했습니다/); await t.idle(); eq([await t.text("#badge"), a.cred], ["미등록", null], "해제 뒤");
});
screen("화면 · 토큰과 EXAONE 키가 함께 있을 때 해제하면 EXAONE으로 바뀐다고 알림", { cred: SLOT.exaone, token: true }, { ...ALL, ...REVOKE }, async (a) => {
  const t = await open(a, "trial"); await settings(t); await t.has("#badge", /전송 대상 · ChatGPT 로그인/); await t.idle(); await t.click("#delete"); await t.page.waitForSelector("dialog[open]"); await t.click("#accept");
  await t.has("#feedback", /현재 전송 대상은 .*EXAONE/); await t.idle(); await t.has("#badge", /전송 대상 · .*EXAONE/); eq(a.cred, SLOT.exaone, "키");
});
screen("화면 · 일정 창도 바뀐 대상에 동의를 받고 전송", { cred: SLOT.exaone, token: true }, { ...ALL, gpt: gpt(PLAN) }, async (a) => {
  const t = await open(a, "trial"); await t.page.$eval('[aria-controls="agenda"]', (e) => e.click()); await t.page.waitForSelector("#quick:enabled", { visible: true });
  await t.page.type("#quick", "회의"); await t.click("#quick-go"); await t.page.waitForSelector("dialog[open]"); await t.has("dialog[open]", /ChatGPT 로그인에 전송됩니다/); eq(sent(), [], "동의 전");
  await t.page.$eval("#safe", (e) => e.click()); await t.click("#accept"); await t.page.waitForSelector("#draft-title", { visible: true }); eq(sent(), ["gpt"], "전송");
});
screen("화면 · M1 자동 재시도 안내가 보이고 답이 오면 사라짐", { cred: SLOT.exaone }, { exaone: [limit({ "retry-after": "1" }), exaone(ASK)] }, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); await t.has("#ai-retry", /2초 후 자동 재시도/); await t.has("#chat-log", /어떤 문서로 쓸까요/); await sleep(200); eq(await t.text("#ai-retry"), "", "안내 지움");
});
screen("화면 · M1 [다시 시도]는 서버가 알린 16초 동안 꺼졌다 켜지고, 누르면 이어짐", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "16" }) }, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); await t.page.waitForSelector("#chat-log .error button"); let b = await t.retry(); check(b.off && /1[56]초/.test(b.text), "처음 " + JSON.stringify(b));
  cur().routes.exaone = exaone(ASK); await t.page.waitForSelector("#chat-log .error button:enabled", { timeout: 18000 }); await t.click("#chat-log .error button"); await t.has("#chat-log", /어떤 문서로 쓸까요/); eq(count("exaone"), 2, "요청 수");
});
screen("화면 · M2 서버가 60초 뒤 오라고 하면 15초 뒤에 버튼을 켜지 않음", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "60" }) }, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); await t.page.waitForSelector("#chat-log .error button"); await sleep(16500); const b = await t.retry(); check(b.off, `16.5초 뒤 버튼이 켜짐("${b.text}")`);
});
screen("화면 · M2 차단 중 다시 보내도 남은 시간이 늘지 않음", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "60" }) }, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); await t.page.waitForSelector("#chat-log .error button"); await sleep(8000); await t.say(); await sleep(700);
  await t.page.waitForSelector("#chat-log .error button"); const b = await t.retry(), n = Number(b.text.match(/(\d+)초/)?.[1]); eq(count("exaone"), 1, "요청 수"); check(n >= 48 && n <= 52, `60초 중 8초 뒤 다시 보내니 ${n}초`);
});
for (const [what, setup, routing, words] of [
  ["EXAONE 하루 한도", { cred: SLOT.exaone }, { exaone: limit({ "x-day-rate-limit-remaining": "0" }) }, /하루 호출 한도/],
  ["OpenAI 잔액 부족", { cred: SLOT.openai }, { openai: limit({}, "insufficient_quota") }, /잔액/],
]) screen(`화면 · M2 ${what}에는 15초 뒤 재시도를 권하지 않음`, setup, routing, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); await t.has("#chat-log", words); await sleep(200); const b = await t.retry().catch(() => null); check(!b || !/초\)/.test(b.text), `"${b?.text}" 표시`);
});

// ---------- R32: waiting time, key change, ChatGPT 429 wording ----------
const left = (b) => Number(b.text.match(/(\d+)초/)?.[1] ?? 0);
const near = (n, want, what) => check(n >= want - 2 && n <= want, `${what}: ${n}초 (기대 ${want}초)`);
const failed = async (t, words) => { await t.has("#chat-log .error", words); await sleep(150); return t.retry().catch(() => null); };
for (const [what, headers, want] of [["초 단위 60", { "retry-after": "60" }, 60], ["ms 단위 30500", { "retry-after-ms": "30500", "retry-after": "5" }, 31], ["HTTP 날짜 40초 뒤", null, 41], ["헤더 없음", {}, 15]])
  screen(`대기 · 화면 카운트다운이 서버 값과 같음 (${what})`, { cred: SLOT.exaone }, {}, async (a) => {
    cur().routes.exaone = () => limit(headers ?? { "retry-after": new Date(Date.now() + 40500).toUTCString() });
    const t = await open(a, "docpanel"); await t.say(); await t.page.waitForSelector("#chat-log .error button", { timeout: 15000 }); await sleep(150); near(left(await t.retry()), want, "버튼");
  });
screen("대기 · 문서 창을 다시 열어도 남은 시간부터 셈", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "60" }) }, async (a) => {
  let t = await open(a, "docpanel"); await t.say(); await failed(t, /한도/); await sleep(4000);
  t = await open(a, "docpanel"); await t.say(); near(left(await failed(t, /한도/)), 56, "다시 연 창"); eq(count("exaone"), 1, "요청 수");
});
screen("대기 · 일정 창에서 걸린 한도도 문서 창에 남은 시간으로 보임", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "60" }) }, async (a) => {
  eq((await a.call("exaone_schedule", { message: "회의", provider: "exaone" })).err, "exaone_limit", "일정"); await sleep(3000);
  const t = await open(a, "docpanel"); await t.say(); near(left(await failed(t, /한도/)), 57, "문서 창"); eq(count("exaone"), 1, "요청 수");
});
screen("대기 · 503은 15초", { cred: SLOT.exaone }, { exaone: json(503, {}) }, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); near(left(await failed(t, /혼잡/)), 15, "버튼");
});
for (const [what, setup, routing, words] of [
  ["EXAONE 하루 한도", { cred: SLOT.exaone }, { exaone: [exaone("[[작성]]"), limit({ "x-day-rate-limit-remaining": "0", "retry-after": "60" })] }, /한도가 초기화된 뒤/],
  ["OpenAI 잔액 부족", { cred: SLOT.openai }, { openai: [openai("[[작성]]"), limit({ "retry-after": "60" }, "insufficient_quota")] }, /잔액이나 사용 한도를 확인/],
]) screen(`대기 · 작성 단계의 ${what}에도 버튼 없이 할 일을 안내하고 창을 계속 쓸 수 있음`, setup, routing, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); eq(await failed(t, words), null, "버튼"); eq(await t.page.$eval("#chat-send", (e) => e.disabled), false, "보내기");
});
screen("대기 · 작성 단계의 일시 한도는 카운트다운 뒤 이어서 작성", { cred: SLOT.exaone }, { exaone: [exaone("[[작성]]"), limit({ "retry-after": "16" })] }, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); near(left(await failed(t, /한도/)), 16, "버튼"); cur().routes.exaone = exaone(ASK);
  await t.page.waitForSelector("#chat-log .error button:enabled", { timeout: 18000 }); await t.click("#chat-log .error button"); await t.has("#chat-log", /어떤 문서로 쓸까요/);
});
after("대기 · 성공하면 이전 서버 대기 시간이 다음 오류에 남지 않음", { cred: SLOT.exaone }, { exaone: [limit({ "retry-after": "16" }), exaone(ASK), json(503, {})] }, async (a) => {
  eq((await a.chat()).err, "exaone_limit", "1"); await sleep(16200); eq((await a.chat()).ok?.reply, ASK, "2"); eq((await a.chat()).err, "ai_unavailable", "3");
  const ms = a.events.filter((e) => e.event === "ai://cooldown").at(-1).payload; eq(ms[0], "ai_unavailable", "코드"); check(ms[1] > 14000 && ms[1] <= 15000, "503 대기 " + ms[1]);
});

screen("키 · 60초 차단 중 설정에서 새 키를 등록하면 문서 창에서 바로 대화", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "60" }) }, async (a) => {
  const t = await open(a, "docpanel"); await t.say(); await failed(t, /한도/); cur().routes.exaone = exaone(ASK);
  eq((await a.call("exaone_key_save", { key: KEY + "x", provider: "exaone" })).ok, "saved", "등록"); await sleep(200); eq(await t.page.$("#chat-log .error button"), null, "이전 버튼"); await t.page.$eval('#home [data-action="ai"]', (e) => e.click()); // The key change clears and closes the dialog.
  await t.say(); await t.page.waitForSelector("#ask[open]"); await t.agree(); await t.has("#chat-log", /어떤 문서로 쓸까요/); eq(cur().hits.at(-1).auth, `Bearer ${KEY}x`, "키");
});
after("키 · 지웠다가 다시 등록해도 차단이 남지 않음", { cred: SLOT.exaone }, { exaone: limit({ "retry-after": "60" }) }, async (a) => {
  eq((await a.chat()).err, "exaone_limit", "이전"); cur().routes.exaone = exaone(ASK); await a.call("exaone_key_delete", { provider: null });
  eq((await a.call("exaone_key_save", { key: KEY, provider: "exaone" })).ok, "saved", "등록"); eq((await a.chat()).ok?.reply, ASK, "답");
});
after("키 · 등록에 실패하면 이전 키의 차단은 그대로", { cred: SLOT.exaone }, { exaone: [limit({ "retry-after": "60" }), json(401, {})] }, async (a) => {
  eq((await a.chat()).err, "exaone_limit", "이전"); check((await a.call("exaone_key_save", { key: KEY + "x", provider: "exaone" })).err, "등록이 성공함"); eq(a.cred, KEY, "키");
  eq((await a.chat()).err, "exaone_limit", "차단"); eq(count("exaone"), 2, "요청 수");
});
after("키 · ChatGPT 차단 뒤 다시 로그인하면 풀리고, 해제하면 EXAONE으로 바로", { cred: SLOT.exaone, token: true }, { ...ALL, ...REVOKE, gpt: limit({ "retry-after": "60" }) }, async (a) => {
  eq((await a.chat()).err, "gpt_busy", "ChatGPT"); eq((await logout(a)).err, undefined, "해제"); eq((await a.chat()).ok?.reply, ASK, "EXAONE");
  cur().routes.gpt = gpt(ASK); eq((await login(a)).err, undefined, "로그인"); eq((await a.chat()).ok?.reply, ASK, "새 로그인");
});

const USAGE = "subscription_sharing_usage_limit_exceeded";
for (const [what, code, want] of [["rate_limit_exceeded", "rate_limit_exceeded", "gpt_busy"], ["코드 없음", null, "gpt_busy"], ["server_overloaded", "server_overloaded", "gpt_busy"], ["요금제 한도", USAGE, "gpt_limit"]])
  for (const stage of ["gpt", "models", "token"])
    after(`429 · ChatGPT ${stage} 단계 ${what} → ${want}`, { cred: SLOT.chatgpt, token: stage === "token" ? "expired" : true }, { ...GPT, [stage]: limit({ "retry-after": "60" }, code) }, async (a) => {
      eq((await a.chat()).err, want, "오류"); eq(count(stage), 1, "요청 수");
    });
after("429 · ChatGPT 스트림 안의 요금제 한도 → gpt_limit", { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: sse({ type: "error", code: USAGE }) }, async (a) => { eq((await a.chat()).err, "gpt_limit", "오류"); });
for (const [what, code, words, not] of [["일시 429", "rate_limit_exceeded", /ChatGPT 요청이 잠시 많습니다/, /사용 한도/], ["요금제 한도", USAGE, /사용 한도에 도달/, /잠시 많습니다/]]) {
  screen(`429 · 문서 창 문구: ${what}`, { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: limit({ "retry-after": "60" }, code) }, async (a) => {
    const t = await open(a, "docpanel"); await t.say(); const b = await failed(t, words); check(!not.test(await t.text("#chat-log .error")), "두 문구가 섞임"); near(left(b), 60, "버튼");
  });
  screen(`429 · 일정 창 문구: ${what}`, { cred: SLOT.chatgpt, token: true }, { ...GPT, gpt: limit({ "retry-after": "60" }, code) }, async (a) => {
    const t = await open(a, "trial"); await t.page.$eval('[aria-controls="agenda"]', (e) => e.click()); await t.page.waitForSelector("#quick:enabled", { visible: true }); await t.page.type("#quick", "회의"); await t.click("#quick-go"); await t.page.waitForSelector("dialog[open]"); await t.click("#accept"); await t.has("#feedback", words);
  });
}
after("429 · 다른 제공자의 과부하는 ai_unavailable, 한도는 제공자별 코드", { cred: SLOT.gemini }, { gemini: [limit({ "retry-after": "60" }, "server_overloaded")] }, async (a) => {
  eq((await a.chat()).err, "ai_unavailable", "과부하"); a.stop(); await sleep(200); a.start(); cur().routes.gemini = limit({ "retry-after": "60" }); eq((await a.chat()).err, "gemini_limit", "한도");
});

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
if (chrome) await (await chrome).close();
if (screen !== after && !opt.before) console.log("건너뜀  화면 시나리오(PUPPETEER, CHROME 없음)");
const fail = list.filter((s) => s.error).length;
console.log(`\n통과 ${list.length - fail} · 실패 ${fail} (${opt.before ? "수정 전 " + opt.before : "작업 폴더"})`);
process.exit(fail ? 1 : 0);
