// The app's real Rust path (docs_helper -> trial_ai/account -> HTTP) against a fake server.
//   node app-path-qa.mjs                 working tree
//   node app-path-qa.mjs --before <rev>  sources of <rev>; checks that the reported screen is reproduced
//   --only <text>                        scenarios whose name contains <text>
//   --skip <text>                        leave those scenarios out (run "작성" on an idle machine: it measures time)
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

const { values: opt } = parseArgs({ options: { before: { type: "string" }, only: { type: "string" }, skip: { type: "string" } } });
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
    if (!r.chunks) return res.writeHead(r.status, r.headers).end(r.body);
    res.writeHead(r.status, r.headers);
    for (const [ms, chunk] of r.chunks) { await sleep(ms); if (res.destroyed) return; res.write(chunk); }
    r.cut ? res.destroy() : res.end();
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
const UI = process.env.UI_DIR ?? fileURLToPath(new URL("../ui/", import.meta.url)); // UI_DIR: measure another version
let chrome;
const browser = () => (chrome ??= import(pathToFileURL(process.env.PUPPETEER).href).then(({ default: p }) => p.launch({
  executablePath: process.env.CHROME,
  args: [...(process.env.NO_SANDBOX ? ["--no-sandbox"] : []), "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows"],
})));
async function open(a, win, live) {
  const context = await (await browser()).createBrowserContext(), page = await context.newPage();
  (cur().contexts ??= []).push(context); // Left open, every Studio keeps running and slows the next scenario.
  page.setDefaultTimeout(8000);
  const csp = JSON.parse(readFileSync(UI + "../src-tauri/tauri.conf.json", "utf8")).app.security.csp;
  await page.setRequestInterception(true);
  if (live) await live.before(page);
  page.on("request", (r) => {
    if (/^(data|blob):/.test(r.url())) return r.continue();
    const { origin, pathname } = new URL(r.url()), path = UI + pathname.slice(1);
    live?.requests.push(r.url());
    if (live && origin === "http://studio.localhost") return live.studio(r, pathname);
    if (origin !== "http://tauri.localhost" || !existsSync(path)) return r.respond({ status: 404 });
    const type = { html: "text/html", js: "text/javascript", css: "text/css", png: "image/png" }[pathname.split(".").pop()];
    r.respond({ body: readFileSync(path), contentType: type, headers: { "Content-Security-Policy": csp } });
  });
  await page.exposeFunction("__call", (cmd, args) => a.call(cmd, args, win));
  await page.evaluateOnNewDocument(() => {
    if (self !== top) return;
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

// ---------- R33: writing in the real Studio, question cards ----------
const PRIVATE_TEXT = ["체육시설 안전점검", "돌출물"];
const EDITOR_SETUP = { cred: SLOT.chatgpt, token: true };
const long = "시설 이용객의 안전을 위하여 전 구역을 점검하고 미비 사항은 즉시 조치한 뒤 결과를 공유";
const table = { header: ["구 분", "내 용", "비 고"], rows: [["바닥", "돌출물 확인", "즉시"], ["조명", "점멸 여부", "○○"], ["전기", "누전 차단", "매월"]] };
const REPORT = { type: "report", style: "a", dept: "안전감사팀", title: "체육시설 안전점검 추진계획", purpose: "겨울철 체육시설 안전사고를 예방하고자 함",
  sections: ["추진배경", "점검개요", "세부계획", "행정사항", "향후계획"].map((title, i) => ({ title, blocks: [{ num: `점검 개요 ${i + 1}` }, { circle: `점검 대상: 체육시설 전체 (${long})` }, { dash: "돌출물, 누수, 조명, 전기설비를 구분하여 확인" }, { table }, { circle: [["중점 사항", true], [" 이용 시간 외 점검으로 불편 최소화", false]] }, { note: "세부 일정은 부서별 협의" }] })), decided: ["점검 순서"] };
const DOCS = {
  "보고서 A": REPORT,
  "보고서 B": { type: "report", style: "b", dept: "전략기획부", subtitle: "-협력 활성화를 위한-", title: [["제2회 ", false], ["협의회", true], [" 결과보고", false]], summary: [["협의체를 구성", true], ["하고 우수사례를 공유함", false]],
    sections: ["관련근거", "추진결과", "향후일정"].map((title) => ({ title, blocks: [{ square: long }, { agenda: "[안건1] 성과공유제" }, { dash: "제도 개정사항 안내" }, { bullet: "신기술 제도만 과업연장 가능" }, { table: { header: ["기 관", "참 석 자"], rows: [["안양도시공사", "○○"]] } }] })), decided: [] },
  "공문": { type: "gongmun", receiver: "수신자참조", title: "풋살장 안전점검 실시 요청", body: [{ text: `최근 ${long}하고자 합니다.` }, { text: [["안전점검을 철저히 이행", true], ["하여 주시기 바랍니다.", false]], sub: [{ text: "점검기간: ○○" }, { text: "점검대상: 전 구역" }] }, { box: { title: "주요 점검 사항", items: ["돌출물 점검", "조명 점검"] } }, { text: "적극 협조하여 주시기 바랍니다." }], attachments: ["안전점검표"], receivers: ["체육사업부장"], approvers: ["★담당자", "팀장"], sender: "안양도시공사사장", decided: [] },
  "요지(가운데 표)": { type: "yoji", dept: "안전감사팀", title: "체육시설 안전점검 요지", blocks: [{ circle: long }, { dash: "돌출물 확인" }, { circle: "점검기간 : ○○" }, { dash: long }, { table }, { circle: "협조사항" }, { dash: "부서별 결과 회신" }], decided: [] },
};
const START = "안전점검표 붙임으로 체육시설 문서 작성";
const CARD = "점검은 언제 하실 예정인가요? 결재받는 계획이라 짐작해서 쓸 수 없습니다.\n[[선택]] 체육시설 안전점검\n- 2027년 1월\n- 2027년 1분기 중 | 1~3월 사이로 여유 있게 적습니다.\n- 2027년 상반기 중\n- 아직 미정 | ○○로 두고 한글에서 채우시게 합니다.";
const SUMMARY = "이렇게 쓰겠습니다.\n제목 체육시설 안전점검\n붙임 안전점검표";
// About the measured pace of gpt-6.1-terra: first text after 1.5 s, then roughly 600 characters a second.
const paced = (text, { first = 1500, size = 12, gap = 20, cut } = {}) => {
  const parts = text.match(new RegExp(`[^]{1,${size}}`, "g")), line = (e) => `data: ${JSON.stringify(e)}\n\n`;
  const chunks = parts.map((p, i) => [i ? gap : first, line(delta(p))]);
  return { status: 200, headers: { "content-type": "text/event-stream" }, chunks: cut ? chunks.slice(0, Math.floor(chunks.length * cut)) : [...chunks, [0, line({ type: "response.completed" })]], cut };
};
const script = (...replies) => ({ ...GPT, gpt: [gpt(CARD), gpt(SUMMARY), ...replies] });
const median = (v) => [...v].sort((a, b) => a - b)[v.length >> 1];

class Live {
  requests = []; samples = []; shots = []; stages = [];
  async before(page) {
    this.page = page;
    await page.setViewport({ width: 1100, height: 1000 });
    page.on("console", (m) => { const s = m.text().match(/^stage=(\S+) ms=(\d+)$/); if (s) this.stages.push([s[1], Number(s[2])]); });
    page.on("pageerror", (e) => this.stages.push(["pageerror " + String(e).slice(0, 80), 0]));
    await page.exposeFunction("__samples", (list) => { this.samples.push(...list); });
    // Same order as the app: the all-frames initialization script runs before Studio.
    await page.evaluateOnNewDocument(readFileSync(UI + "../src-tauri/src/docs_helper/studio-init.js", "utf8"));
    await page.evaluateOnNewDocument(() => {
      if (self !== top) {
        if (location.origin !== "http://studio.localhost") return;
        let id, list = [];
        addEventListener("message", (e) => { if (e.data?.qa) { id = e.data.qa; e.stopImmediatePropagation(); } }, true);
        setInterval(() => {
          const box = document.querySelector("#scroll-container"); if (!id || !box) return;
          const pages = [...document.querySelectorAll(".document-page-canvas")].filter((p) => { const r = p.getBoundingClientRect(); return p.width && r.bottom > 40 && r.top < innerHeight - 40; }), p = pages[0], r = p?.getBoundingClientRect();
          list.push({ id, t: Date.now(), pages: pages.length, left: r?.left, width: r?.width, zoom: p?.dataset.rhwpRenderedZoom, top: box.scrollTop, height: box.scrollHeight, masks: document.querySelectorAll(".andomi-writing").length, pens: document.querySelectorAll(".andomi-writing span").length, idle: document.querySelectorAll(".andomi-idle").length });
          if (list.length >= 8) window.__samples(list.splice(0));
        }, 25);
        return;
      }
      const qa = window.__qa = { fronts: [], calls: [], loads: [], ids: new WeakMap(), n: 0 };
      const idOf = (el) => { if (!qa.ids.has(el)) qa.ids.set(el, ++qa.n); return qa.ids.get(el); };
      const sha = async (data) => [...new Uint8Array(await crypto.subtle.digest("SHA-256", data))].map((b) => b.toString(16)).join("");
      const look = () => {
        for (const f of document.querySelectorAll(".surface iframe")) f.contentWindow.postMessage({ qa: idOf(f.parentElement) }, "http://studio.localhost");
        const on = [...document.querySelectorAll(".surface")].filter((s) => !s.matches(".live-back,.staging") && s.style.visibility !== "hidden").map(idOf);
        if (JSON.stringify(on) !== JSON.stringify(qa.fronts.at(-1)?.on)) qa.fronts.push({ t: Date.now(), on });
      };
      addEventListener("DOMContentLoaded", async () => {
        new MutationObserver(look).observe(document.querySelector("#workspace"), { subtree: true, childList: true, attributes: true, attributeFilter: ["class", "style"] });
        setInterval(look, 100);
        const { RhwpEditor } = await import("/editor/index.js"), load = RhwpEditor.prototype.loadFile;
        RhwpEditor.prototype.loadFile = async function (data, ...rest) { const row = { id: idOf(this._iframe.parentElement), t: Date.now(), sha: await sha(data) }; const r = await load.call(this, data, ...rest); qa.loads.push({ ...row, end: Date.now() }); return r; };
        const invoke = window.__TAURI__.core.invoke;
        window.__TAURI__.core.invoke = async (cmd, args, o) => {
          const row = { cmd, t: Date.now(), after: args?.after, id: args?.id }; qa.calls.push(row);
          try { const r = await invoke(cmd, args, o); row.end = Date.now(); if (r?.data) row.sha = await sha(Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0))); row.rev = r?.rev; return r; }
          catch (e) { row.end = Date.now(); row.err = e; throw e; }
        };
      });
    });
  }
  studio(r, pathname) {
    const path = UI + "studio" + decodeURIComponent(pathname);
    if (!existsSync(path)) return r.respond({ status: 404 });
    const type = { html: "text/html", js: "text/javascript", css: "text/css", wasm: "application/wasm", svg: "image/svg+xml" }[pathname.split(".").pop()] ?? "application/octet-stream";
    r.respond({ body: readFileSync(path), contentType: type, headers: { "Content-Security-Policy": readFileSync(UI + "../src-tauri/src/docs_helper/studio.csp", "utf8").trim() } });
  }
  async record() {
    const c = await this.page.createCDPSession();
    c.on("Page.screencastFrame", (f) => { this.shots.push({ t: f.metadata.timestamp * 1000, data: f.data }); c.send("Page.screencastFrameAck", { sessionId: f.sessionId }).catch(() => {}); });
    await c.send("Page.startScreencast", { format: "png", everyNthFrame: 1 });
    return () => c.send("Page.stopScreencast");
  }
  qa() { return this.page.evaluate(() => ({ fronts: __qa.fronts, calls: __qa.calls, loads: __qa.loads, surfaces: document.querySelectorAll(".surface").length })); }
  async front() { return (await this.page.waitForSelector(".surface:not(.live-back):not(.staging) iframe")).contentFrame(); }
}
// Composited frames, decoded in a blank page: paper, ink and page edges in the document area.
async function pixels(shots, view) {
  const page = await (await browser()).newPage();
  try {
    const out = [];
    for (const s of shots) out.push({ t: s.t, ...(await page.evaluate(async (data, v) => {
      const img = new Image(); img.src = "data:image/png;base64," + data; await img.decode();
      const k = document.createElement("canvas"); k.width = img.width; k.height = img.height; const g = k.getContext("2d", { willReadFrequently: true }); g.drawImage(img, 0, 0);
      const s = img.width / v.w, y0 = Math.round((v.y + 30) * s), y1 = Math.round((v.y + v.h - 40) * s), d = g.getImageData(0, y0, img.width, y1 - y0).data, w = img.width, n = d.length / 4;
      let ink = 0, paper = 0, left = w, right = 0;
      for (let i = 0; i < n; i++) { const a = d[4 * i], b = d[4 * i + 1], c = d[4 * i + 2]; if (a > 250 && b > 250 && c > 250) { paper++; const x = i % w; if (x < left) left = x; if (x > right) right = x; } else if (a < 110 && b < 110 && c < 110) ink++; }
      const before = window.last; window.last = d; let lost = 0;
      if (before?.length === d.length) for (let i = 0; i < d.length; i += 4) if (before[i] < 90 && before[i + 1] < 90 && before[i + 2] < 90 && d[i] > 200 && d[i + 1] > 200 && d[i + 2] > 200) lost++;
      return { ink, paper: paper / n, left, right, lost };
    }, s.data, view)) });
    return out;
  } finally { await page.close(); }
}
const live = process.env.PUPPETEER && process.env.CHROME ? (name, setup, routing, run) => add(fixed)("작성 · " + name, setup, routing, run) : () => {};
async function studio(a) { const l = new Live(), t = await open(a, "docpanel", l); return Object.assign(t, { l }); }
const listbox = (t) => t.page.waitForSelector(".question [role=listbox]", { visible: true });
const toSummary = async (t) => { await t.say(START); await listbox(t); await t.page.keyboard.press("Enter"); await t.page.waitForSelector("#turn .primary:enabled", { visible: true }); };
// The pair warms up while a person reads the summary.
const warm = async (t) => { await t.page.waitForFunction(() => document.querySelectorAll(".surface.live-back").length >= 2 && __qa.loads.length >= 3, { timeout: 15000 }).catch(async () => { throw Error("편집기 예열이 끝나지 않음: " + JSON.stringify(await t.page.evaluate(() => ({ surfaces: [...document.querySelectorAll(".surface")].map((e) => e.className), loads: __qa.loads.length, calls: __qa.calls.map((c) => c.cmd + (c.err ? "!" + c.err : "")).slice(-6) })))); }); await sleep(500); };
const make = async (t) => { t.t0 = Date.now(); await t.page.click("#turn .primary"); };
const ready = async (t, timeout = 30000) => { await t.page.waitForSelector("#ai[open] #chat-send:enabled", { visible: true, timeout }); t.t1 = Date.now(); };
const done = async (t) => { await ready(t); const e = await t.page.$("#chat-log .error"); check(!e, "화면 오류: " + (e && await t.text("#chat-log .error"))); await sleep(2300); };
function visibleSamples(l, q, from, to) {
  const rows = []; for (const s of l.samples) { if (s.t < from || s.t > to) continue; const f = q.fronts.filter((x) => x.t <= s.t).at(-1); if (f?.on.includes(s.id)) rows.push(s); } return rows.sort((x, y) => x.t - y.t);
}
// The checks every finished draft must pass; returns the measured times.
async function verify(t, s) {
  const { l } = t, q = await l.qa(), draft = q.calls.findLast((c) => c.cmd === "docs_draft"), id = q.fronts.at(-1).on[0];
  check(!l.requests.some((u) => u.includes("draft-sheet")) && !(await t.page.$("#draft-sheet")), "옛 미리보기 종이를 씀");
  eq(q.surfaces, 1, "남은 편집기 수"); eq(q.fronts.at(-1).on.length, 1, "보이는 편집기 수");
  eq(q.loads.findLast((x) => x.id === id).sha, draft.sha, "열린 문서와 완성본 바이트");
  const swap = q.fronts.at(-1).t, step = l.stages.filter(([n]) => n === "live_step").map(([, ms]) => ms), final = l.stages.findLast(([n]) => n === "live_final")?.[1], first = l.stages.findLast(([n]) => n === "live_first")?.[1];
  const errors = l.stages.filter(([n]) => n.startsWith("pageerror")); check(!errors.length, "페이지 오류 " + errors);
  const seen = visibleSamples(l, q, t.t0 + 400, Date.now()), typing = seen.filter((x) => x.masks && x.t >= swap);
  const motion = typing.length ? typing.at(-1).t - swap : 0;
  const m = { first, steps: step.length, step: median(step), stepMax: step.length ? Math.max(...step) : undefined, ai: draft.end - t.t0, final, edit: t.t1 - t.t0, after: t.t1 - draft.end, motion };
  s.note = `부분 전환 ${m.steps}회(중앙 ${m.step ?? "–"}/최대 ${m.stepMax ?? "–"}ms) · 첫 전환 ${m.first ?? "–"}ms · AI 끝 ${m.ai}ms · 편집 가능 ${m.edit}ms(AI 끝 +${m.after}) · 완성 뒤 타자 ${m.motion}ms`;
  check(motion <= 2000, `완성 뒤 타자 ${motion}ms`);
  return { q, swap, seen, draft, m };
}
// Right after a swap: strokes that vanish and come back, or an amount of ink that dips or spikes for a moment
// (an empty sheet, or text shown before it is typed). Ink also covers swaps that scroll at once.
async function flicker(t, q, seen) {
  const swaps = q.fronts.filter((f, i) => i && f.t > t.t0 && f.on.length === 1 && q.fronts[i - 1].on.length === 1 && q.fronts[i - 1].on[0] !== f.on[0]).map((f) => f.t), out = [];
  const top = (at) => seen.reduce((a, b) => (Math.abs(b.t - at) < Math.abs(a.t - at) ? b : a), seen[0])?.top;
  const still = (at) => Math.abs(top(at - 60) - top(at + 60)) < 1; // Strokes are compared only while nothing scrolls.
  const view = await t.page.$eval(".surface", (e) => { const r = e.getBoundingClientRect(); return { y: r.y + 145, h: r.height - 175, w: innerWidth }; });
  const page = await (await browser()).newPage();
  try {
    for (const [i, at] of swaps.entries()) {
      const shots = t.l.shots.filter((s) => s.t > at - 60 && s.t < Math.min(swaps[i + 1] ?? Infinity, at + 600)); if (shots.length < 3) continue;
      const rows = await page.evaluate(async (list, v) => {
        const m = []; for (const { data } of list) { const img = new Image(); img.src = "data:image/png;base64," + data; await img.decode(); const k = document.createElement("canvas"), s = img.width / v.w; k.width = img.width; k.height = v.h * s; const g = k.getContext("2d", { willReadFrequently: true }); g.drawImage(img, 0, -v.y * s); const d = g.getImageData(0, 0, k.width, k.height).data, x = new Uint8Array(d.length / 4); for (let i = 0; i < x.length; i++) { const a = d[4 * i], b = d[4 * i + 1], c = d[4 * i + 2]; x[i] = a < 90 && b < 90 && c < 90 ? 1 : a > 200 && b > 200 && c > 200 ? 2 : 0; } m.push(x); }
        return m.map((x, i) => {
          let ink = 0, back = 0; const later = list.map((_, j) => j).filter((j) => j > i && Math.abs(list[j].top - list[i].top) < 1).map((j) => m[j]), prev = i && Math.abs(list[i].top - list[i - 1].top) < 1 ? m[i - 1] : null;
          for (let k = 0; k < x.length; k++) { if (x[k] === 1) ink++; else if (prev && x[k] === 2 && prev[k] === 1 && later.some((y) => y[k] === 1)) back++; }
          return { ink, back };
        });
      }, shots.map((s, k) => ({ data: s.data, top: still(s.t) ? top(s.t) : -1000 * (k + 1) })), view);
      const soon = (k) => rows.filter((_, j) => j > k && shots[j].t - shots[k].t <= 150).map((r) => r.ink), when = [];
      rows.forEach((r, k) => {
        if (!k || shots[k].t > at + 300) return; const was = rows[k - 1].ink, ahead = soon(k);
        if (r.back > 300) when.push([k, "사라졌다 돌아옴 " + r.back]);
        else if (was > 1000 && r.ink < 0.4 * was && ahead.some((n) => n > 0.7 * was)) when.push([k, `비었음 ${was}→${r.ink}`]);
        else if (r.ink > 1.5 * was + 1000 && ahead.some((n) => n < 0.67 * r.ink)) when.push([k, `미리 비침 ${was}→${r.ink}→${Math.min(...ahead)}`]);
      });
      out.push({ at: Math.round(at - t.t0), when: when.map(([k, what]) => `+${Math.round(shots[k].t - at)}ms ${what}`), ink: rows.map((r, k) => Math.round(shots[k].t - at) + ":" + r.ink).join(" ") });
    }
  } finally { await page.close(); }
  return out;
}
const self = (name) => fixed.find((s) => s.name === "작성 · " + name);

for (const [kind, doc] of Object.entries(DOCS)) {
  const name = `실제 편집기에서 써지고 완성 때 화면이 그대로임: ${kind}`;
  live(name, EDITOR_SETUP, script(paced(JSON.stringify(doc))), async (a) => {
    const t = await studio(a), { l } = t; await toSummary(t); await warm(t);
    const stop = await l.record(); await make(t); await done(t); await stop();
    const { q, swap, seen, m } = await verify(t, self(name));
    // Short answers end within a second, before a second step can start.
    check(m.steps >= (doc === REPORT ? 2 : 1), `부분 전환이 ${m.steps}회뿐`);
    const blank = seen.filter((x) => !x.pages); check(!blank.length, `보이는 편집기에 쪽이 없는 순간 ${blank.length}개/${seen.length}`);
    const before = seen.filter((x) => x.t < swap).at(-1), after = seen.filter((x) => x.t > swap);
    for (const k of ["left", "width", "zoom"]) { const bad = after.filter((x) => Math.abs(x[k] - before[k]) > 1); check(!bad.length, `완성 때 ${k} ${before[k]} → ${bad[0]?.[k]}`); }
    const widths = [...new Set(seen.map((x) => Math.round(x.width)))]; eq(widths.length, 1, "작성 중 쪽 너비 " + widths);
    const jump = Math.max(...after.map((x) => Math.abs(x.top - before.top))); check(jump <= 1, `완성 때 화면 위치 ${jump}px 이동`);
    const view = await t.page.$eval(".surface", (e) => { const r = e.getBoundingClientRect(); return { y: r.y, h: r.height, w: innerWidth }; });
    const shown = l.shots.filter((x) => x.t > (q.fronts.find((f) => f.t > t.t0)?.t ?? 0) + 150), px = await pixels(shown, view);
    const typed = px.findIndex((p) => p.ink > 300); check(typed >= 0, "글자가 보인 화면 없음");
    const empty = px.slice(typed).filter((p) => p.ink < 100 || p.paper < 0.35); check(!empty.length, `합성 화면이 빈 프레임 ${empty.length}/${px.length}`);
    const last = shown.filter((x) => x.t < swap).at(-1), [, end] = await pixels([last, shown.at(-1)], view);
    self(name).note += ` · 글자 보임 ${Math.round(px[typed].t - t.t0)}ms · 합성 프레임 ${px.length}개 · 완성 때 사라진 획 ${end.lost}px`;
    const blink = await flicker(t, q, seen), bad = blink.filter((x) => x.when.length);
    self(name).note += ` · 깜빡인 전환 ${bad.length}/${blink.length}${bad.map((x) => ` [${x.at}ms: ${x.when.join(", ")}]`).join("")}`; if (process.env.INK) for (const x of blink) console.log("INK", x.at, x.ink);
    check(end.lost < 150, `완성 전환 뒤 사라진 글자 획 ${end.lost}px`);
  });
}
// Without the screen recorder, which slows every frame down. Limits: r33-live-editor.md section 5.
for (const kind of ["보고서 A", "공문"]) {
  const name = `시간 예산: ${kind} 3회`;
  live(name, EDITOR_SETUP, {}, async (a) => {
    const runs = [], views = [], steps = [];
    for (let i = 0; i < 3; i++) {
      Object.assign(cur().routes, script(paced(JSON.stringify(DOCS[kind]))));
      const t = await studio(a); await toSummary(t); await warm(t); await make(t); await done(t); const { q, m } = await verify(t, self(name));
      runs.push(m); steps.push(...t.l.stages.filter(([n]) => n === "live_step").map(([, ms]) => ms)); views.push(...q.calls.filter((c) => c.cmd === "docs_draft_view" && c.rev).map((c) => c.end - c.t)); await t.page.browserContext().close();
    }
    const v = (k) => runs.map((m) => m[k]), max = (x) => Math.max(...x);
    self(name).note = `rev→새 글자 ${steps.join("/")}ms(중앙 ${median(steps)}, 그중 부분 문서 만들기 중앙 ${median(views)}·디버그 빌드) · 첫 전환 ${v("first").join("/")}ms · 결과→완성본 전환 ${v("final").join("/")}ms · 결과→편집 가능 ${v("after").join("/")}ms · 완성 뒤 타자 ${v("motion").join("/")}ms · 전체 ${v("edit").join("/")}ms`;
    const over = []; if (median(steps) > 700) over.push(`rev→새 글자 중앙값 ${median(steps)}ms > 700`); if (max(steps) > 1000) over.push(`최대 ${max(steps)}ms > 1,000`); if (median(v("final")) > 900) over.push(`결과→전환 중앙값 ${median(v("final"))}ms > 900`); if (median(v("after")) > 1000) over.push(`결과→편집 가능 중앙값 ${median(v("after"))}ms > 1,000`);
    check(!over.length, "예산 초과: " + over.join(", "));
  });
}
const NAMES = {
  fast: "첫 말에 바로 작성(편집기 준비 전)", whole: "한 번에 오는 EXAONE 답도 실제 편집기에서 완성", retry: "형식 오류로 다시 써도 보이던 글이 지워지지 않음", cut: "도중 끊김 → 이전 문서 복귀 → 다시 시도로 완성",
  scroll: "쓰는 동안 계속 스크롤해도 써지고 위치가 유지됨", lock: "쓰는 동안 편집·확대가 막히고 끝나면 바로 입력됨", still: "모션을 끄면 커서 없이 완성", resize: "쓰는 동안 창 크기를 바꿔도 너비 맞춤 유지", revise: "완성 뒤 수정은 보던 문서에서 달라진 글자만 씀", slow: "4배 느린 PC에서도 빈 화면 없이 완성",
};
live(NAMES.fast, EDITOR_SETUP, { ...GPT, gpt: [gpt("[[작성]]"), paced(JSON.stringify(REPORT))] }, async (a) => {
  const t = await studio(a); t.t0 = Date.now(); await t.say(START); await done(t); const { m, seen } = await verify(t, self(NAMES.fast)); check(m.final, "예비 경로로 완성됨"); check(!seen.slice(seen.findIndex((x) => x.pages)).some((x) => !x.pages), "빈 화면");
});
live(NAMES.whole, { cred: SLOT.exaone }, { exaone: [exaone(CARD), exaone(SUMMARY), exaone(JSON.stringify(REPORT))] }, async (a) => {
  const t = await studio(a); await toSummary(t); await warm(t); await make(t); await done(t); const { m, seen } = await verify(t, self(NAMES.whole)); eq(m.steps, 0, "부분 전환"); check(m.final, "예비 경로로 완성됨"); check(m.motion >= 500, "타자 효과 없음 " + m.motion); check(!seen.some((x) => !x.pages), "빈 화면");
});
live(NAMES.retry, EDITOR_SETUP, script(paced(JSON.stringify({ ...REPORT, sections: [...REPORT.sections.slice(0, 2), { title: "세부계획", blocks: [{ photo: { bad: 1 } }] }] })), paced(JSON.stringify(REPORT))), async (a) => {
  const t = await studio(a); await toSummary(t); await warm(t); await make(t); await done(t); const { seen } = await verify(t, self(NAMES.retry)); eq(count("gpt"), 4, "요청 수");
  let peak = 0; for (const x of seen) { check(x.height >= peak - 2, `문서 높이가 ${peak} → ${x.height}로 줄어듦`); peak = Math.max(peak, x.height); } check(!seen.some((x) => !x.pages), "빈 화면");
});
live(NAMES.cut, EDITOR_SETUP, script(paced(JSON.stringify(DOCS["공문"])), gpt(CARD), gpt(SUMMARY), paced(JSON.stringify(REPORT), { cut: 0.6 }), paced(JSON.stringify(REPORT))), async (a) => {
  const t = await studio(a), { page, l } = t; await toSummary(t); await warm(t); await make(t); await done(t); const id = (await l.qa()).fronts.at(-1).on[0];
  await t.click("#ai-reset"); await page.waitForFunction(() => !document.querySelector("#chat-log").textContent); await t.say(START); await listbox(t); await page.keyboard.press("Enter"); await page.waitForSelector("#turn .primary:enabled", { visible: true }); await sleep(3500);
  await make(t); await t.click("#ask-yes"); await t.has("#chat-log .error", /도중 연결이 끊겼습니다/, 20000); await sleep(400);
  let q = await l.qa(); eq([q.fronts.at(-1).on, q.surfaces], [[id], 1], "되돌아온 문서·편집기 수"); check(q.loads.length > 4, "부분 문서가 보이지 않음");
  await t.click("#chat-log .error button"); if (await page.$("#ask[open]")) await t.click("#ask-yes"); await sleep(300); if (await page.$("#ask[open]")) await t.click("#ask-yes"); await done(t); await verify(t, self(NAMES.cut));
});
const partway = async (a) => { const t = await studio(a); await toSummary(t); await warm(t); await make(t); await t.page.waitForFunction(() => __qa.calls.some((c) => c.cmd === "docs_draft_view" && c.rev >= 2), { timeout: 15000 }); await sleep(300); return t; };
for (const [what, act] of [
  ["취소", (t) => t.page.$eval("#ai-abort", (e) => e.click())],
  ["키를 지움", async (t, a) => eq((await a.call("exaone_key_delete", { provider: null })).err, undefined, "키 삭제")],
  ["창 닫기", (t) => t.page.evaluate(() => window.__emit("docs://close"))],
]) live(`쓰는 도중 ${what} → 편집기와 부분 문서가 남지 않음`, EDITOR_SETUP, script(paced(JSON.stringify(REPORT), { gap: 40 })), async (a) => {
  const t = await partway(a), id = (await t.l.qa()).calls.findLast((c) => c.cmd === "docs_draft_view").id;
  await act(t, a); await sleep(1500); const q = await t.l.qa(); eq(q.surfaces, 0, "남은 편집기"); eq((await a.call("docs_draft_view", { id, after: 0 })).ok, null, "부분 문서");
  const n = q.calls.length; await sleep(1500); eq((await t.l.qa()).calls.slice(n).filter((c) => c.cmd === "docs_draft_view").length, 0, "뒤늦은 부분 문서 요청");
  check(await t.page.$eval("#home", (e) => getComputedStyle(e).visibility === "visible"), "처음 화면이 보이지 않음"); if (what === "취소") await t.page.waitForSelector("#turn .primary:enabled", { visible: true });
});
live("쓰는 도중 로그아웃은 거절되고 작성은 끝까지 감", EDITOR_SETUP, { ...script(paced(JSON.stringify(REPORT))), ...REVOKE }, async (a) => {
  const t = await partway(a); eq((await logout(a)).err, "busy", "로그아웃"); await done(t); await verify(t, self("쓰는 도중 로그아웃은 거절되고 작성은 끝까지 감"));
});
live(NAMES.scroll, EDITOR_SETUP, script(paced(JSON.stringify(REPORT))), async (a) => {
  const t = await studio(a), { page, l } = t; await toSummary(t); await warm(t); await make(t); await page.waitForFunction(() => __qa.calls.filter((c) => c.cmd === "docs_draft_view" && c.rev).length >= 4, { timeout: 15000 });
  await page.mouse.move(500, 400); let n = 0; while (await page.$("#chat-send:disabled")) { await page.mouse.wheel({ deltaY: n++ % 4 === 3 ? -60 : 90 }); await sleep(200); }
  t.t1 = Date.now(); const top = await (await l.front()).evaluate(() => document.querySelector("#scroll-container").scrollTop); await sleep(2300);
  const { q, swap, seen, m } = await verify(t, self(NAMES.scroll)); const end = seen.at(-1); check(m.steps >= 3, "스크롤 중 부분 전환 " + m.steps); check(n >= 5, "스크롤 횟수 " + n);
  eq(Math.abs(end.top - top) <= 1, true, `완성 뒤 위치 ${top} → ${end.top}`);
  for (let i = 1; i < q.fronts.length; i++) { const f = q.fronts[i]; if (f.t < t.t0 + 3000 || f.t > swap) continue; const x = seen.filter((s) => s.t < f.t).at(-1), y = seen.find((s) => s.t > f.t); if (x && y) check(Math.abs(x.top - y.top) <= 200, `전환 때 위치 ${x.top} → ${y.top}`); }
  check(!seen.some((x) => !x.pages), "빈 화면");
});
live(NAMES.lock, EDITOR_SETUP, script(paced(JSON.stringify(REPORT))), async (a) => {
  const t = await studio(a), { page, l } = t; await toSummary(t); await warm(t); await make(t); await page.waitForFunction(() => __qa.calls.some((c) => c.cmd === "docs_draft_view" && c.rev >= 3), { timeout: 15000 });
  for (let i = 0; i < 6; i++) { await page.mouse.click(480, 420); await page.keyboard.type("침입"); await page.keyboard.press("Delete"); await page.keyboard.down("Control"); await page.mouse.wheel({ deltaY: -200 }); await page.keyboard.up("Control"); await sleep(200); }
  await done(t); const { seen, draft } = await verify(t, self(NAMES.lock)); eq(new Set(seen.map((x) => x.zoom)).size, 1, "배율 종류");
  const f = await l.front(), state = () => page.evaluate(async () => { const { RhwpEditor } = await import("/editor/index.js"); return RhwpEditor && document.querySelector("#filename").textContent; });
  await state(); check(!(await f.evaluate(() => document.body.innerText)).includes("침입"), "입력이 들어감");
  const probe = () => f.evaluate(() => document.querySelector("#sb-page, #sb-message")?.textContent); await probe();
  await page.evaluate(async () => { const { RhwpEditor } = await import("/editor/index.js"); const p = RhwpEditor.prototype, g = p.getDocumentState; p.getDocumentState = function () { window.__ed = this; return g.call(this); }; });
  await t.page.$eval("#check-open", (e) => e.click()); await page.waitForFunction(() => window.__ed, { timeout: 5000 }); const st = () => page.evaluate(async () => { const s = await __ed.getDocumentState(); return [s.dirty, s.changeSeq]; });
  const s0 = await st(); eq(s0[0], false, "완성 직후 수정됨 표시"); await f.focus('[aria-label="문서 편집 입력"]'); await page.keyboard.type("x"); await sleep(300); const s1 = await st(); check(s1[1] > s0[1], "완성 뒤 입력이 들어가지 않음"); check(draft.sha, "완성본");
});
live(NAMES.still, EDITOR_SETUP, script(paced(JSON.stringify(REPORT))), async (a) => {
  const t = await studio(a); await toSummary(t); await warm(t); await t.page.$eval("#chat-motion", (e) => e.click()); eq(await t.page.$eval("#chat-motion", (e) => e.checked), false, "모션"); await make(t); await done(t);
  const { seen, m } = await verify(t, self(NAMES.still)); check(m.steps >= 2, "부분 전환"); check(!seen.some((x) => x.pens || x.idle), "커서가 보임"); check(!seen.some((x) => !x.pages), "빈 화면");
});
live(NAMES.resize, EDITOR_SETUP, script(paced(JSON.stringify(REPORT))), async (a) => {
  const t = await studio(a), { page } = t; await toSummary(t); await warm(t); await make(t); await page.waitForFunction(() => __qa.calls.some((c) => c.cmd === "docs_draft_view" && c.rev >= 3), { timeout: 15000 }); await page.setViewport({ width: 940, height: 760 }); await done(t);
  const { seen, m } = await verify(t, self(NAMES.resize)); const end = seen.at(-1); check(m.final, "예비 경로로 완성됨"); check(end.width <= 940 && end.width >= 940 - 60, `쪽 너비 ${end.width} (창 940)`);
});
live(NAMES.revise, EDITOR_SETUP, script(paced(JSON.stringify(REPORT)), paced(JSON.stringify({ ...REPORT, title: "체육시설 겨울 안전점검 계획" }))), async (a) => {
  const t = await studio(a), { page, l } = t; await toSummary(t); await warm(t); await make(t); await done(t); const q0 = await l.qa(), id = q0.fronts.at(-1).on[0]; l.stages.length = 0;
  t.t0 = Date.now(); await t.say("제목만 ‘체육시설 겨울 안전점검 계획’으로"); await sleep(2500); eq((await l.qa()).fronts.at(-1).on, [id], "보던 문서"); await done(t);
  const { q, seen, m } = await verify(t, self(NAMES.revise)); check(!q.calls.slice(q0.calls.length).some((c) => c.cmd === "docs_draft_view" && c.rev), "부분 문서를 씀"); check(m.final, "예비 경로로 완성됨"); check(!seen.some((x) => !x.pages), "빈 화면"); eq(new Set(seen.map((x) => Math.round(x.width))).size, 1, "너비 종류");
});
live(NAMES.slow, EDITOR_SETUP, script(paced(JSON.stringify(REPORT))), async (a) => {
  const t = await studio(a), { page, l } = t; await toSummary(t); await sleep(6000);
  for (const f of page.frames()) await (f === page.mainFrame() ? page.emulateCPUThrottling(4) : f.client?.send("Emulation.setCPUThrottlingRate", { rate: 4 }).catch(() => {}));
  await make(t); await ready(t, 45000); await sleep(2500); const { seen } = await verify(t, self(NAMES.slow)); const from = seen.findIndex((x) => x.pages); check(!seen.slice(from).some((x) => !x.pages), "빈 화면"); eq(await page.$("#chat-log .error"), null, "오류"); check(l.stages.length, "단계");
});

// R33 review H1: one late or failed partial step must not take the written page away.
const homeWatch = (t) => t.page.evaluate(() => { window.__home = []; let last; setInterval(() => { const h = document.querySelector("#home"), v = !h.hidden && getComputedStyle(h).visibility === "visible" && !document.querySelector(".surface:not(.live-back):not(.staging)"); if (v !== last) __home.push([Date.now(), last = v]); }, 20); });
// Runs in the page: act on the n-th loadFile after the pair is warm, or on the finished bytes.
const onLoad = (t, how, n) => t.page.evaluate(async (how, n) => {
  const p = (await import("/editor/index.js")).RhwpEditor.prototype, load = p.loadFile, warm = __qa.loads.length; let seen = 0, failed = false;
  p.loadFile = async function (...a) {
    const final = __qa.calls.some((c) => c.cmd === "docs_draft" && c.end);
    if (how === "slow" && !final && ++seen === n) { __qa.hit = Date.now(); await new Promise((r) => setTimeout(r, 1700)); }
    if (how === "fail" && final && !failed) { failed = true; __qa.hit = Date.now(); throw Error("load"); }
    return load.apply(this, a);
  };
}, how, n);
const lateView = (a, wait) => { let n = 0; const call = a.call.bind(a); a.call = async (c, ...x) => { const r = await call(c, ...x); if (c === "docs_draft_view" && ++n === 3) { a.hit = Date.now(); await wait(); } return r; }; };
for (const [what, act, warmPair] of [
  ["부분 문서 응답이 1.7초 늦음", (t, a) => lateView(a, () => sleep(1700)), true],
  ["부분 문서 응답이 끝내 오지 않음", (t, a) => lateView(a, () => sleep(20000)), true],
  ["부분 문서 열기가 1.7초 늦음", (t) => onLoad(t, "slow", 2), true],
  ["완성본 열기가 한 번 실패", (t) => onLoad(t, "fail"), false],
]) {
  const name = `쓰던 글이 완성까지 남음: ${what}`;
  live(name, EDITOR_SETUP, script(paced(JSON.stringify(REPORT), { gap: 40 })), async (a) => {
    const t = await studio(a); await toSummary(t); await warm(t); await homeWatch(t); await act(t, a); await make(t); await done(t);
    const { q, swap, seen, m } = await verify(t, self(name)), home = await t.page.evaluate(() => __home), hit = a.hit ?? await t.page.evaluate(() => __qa.hit);
    check(hit, "지연·실패가 일어나지 않음");
    const from = q.fronts.find((f) => f.t >= t.t0 && f.on.length).t, bare = home.filter(([at, v]) => v && at > from + 100), gone = q.fronts.filter((f) => f.t > from && !f.on.length);
    self(name).note += ` · 처음 화면이 다시 보인 횟수 ${bare.length} · 편집기 없는 순간 ${gone.length} · 완성본 전환 ${m.final ?? "예비 경로"}`;
    check(!bare.length && !gone.length, "쓰던 화면이 사라짐"); eq(!!m.final, warmPair, "데워 둔 편집기로 완성");
    const page = seen.findIndex((x) => x.pages); check(page >= 0 && !seen.slice(page).some((x) => !x.pages), "빈 화면"); check(swap > hit, "순서");
  });
}

// ---------- question cards ----------
const lastUser = () => JSON.parse(cur().hits.at(-1).body).input.filter((m) => m.role === "user").at(-1).content;
const users = () => cur().hits.filter((h) => h.name === "gpt").length;
const choice = (n, act) => async (a) => { const t = await studio(a); await t.say(START); await listbox(t); const before = users(); await act(t); await t.page.waitForFunction((n) => __qa.calls.filter((c) => c.cmd === "docs_chat").length > n, {}, before); await sleep(400); eq(users(), before + 1, "보낸 횟수"); eq(lastUser(), n, "보낸 답"); return t; };
const card = (name, routing, run) => screen("카드 · " + name, EDITOR_SETUP, { ...GPT, ...routing }, run);
card("제목·번호·추천·설명·직접 입력이 보이고 표시는 새지 않음", { gpt: gpt(CARD) }, async (a) => {
  const t = await studio(a); await t.say(START); await listbox(t); eq(await t.text(".question header"), "체육시설 안전점검 (질문 1)", "제목");
  eq(await t.page.$$eval(".question [role=option]", (r) => r.map((e) => [e.querySelector(".letter").textContent, e.children[1].textContent, e.querySelector("small")?.textContent ?? ""])), [["A", "2027년 1월", ""], ["B", "2027년 1분기 중", "1~3월 사이로 여유 있게 적습니다."], ["C", "2027년 상반기 중", ""], ["D", "아직 미정", "○○로 두고 한글에서 채우시게 합니다."]], "선택지");
  check(!(await t.text("#ai")).includes("[["), "표시가 보임"); eq(await t.page.$eval(".question form .letter", (e) => e.textContent), "E", "직접 입력");
  const look = await t.page.evaluate(() => { const c = (s) => getComputedStyle(document.querySelector(s)); return [c(".question .reply").fontWeight, c(".question [role=option]").backgroundColor !== c(".question [role=option]:nth-child(2)").backgroundColor, c(".question").borderRadius !== "0px"]; }); eq(look, ["700", true, true], "굵기·추천 강조·모서리");
});
card("B를 누르면 그 답이 한 번 전송되고 카드가 말풍선으로 접힘", { gpt: [gpt(CARD), gpt(CARD.replace("점검은", "보고는"))] }, async (a) => {
  const t = await choice("2027년 1분기 중", (t) => t.page.click(".question [role=option]:nth-child(2)"))(a); await listbox(t); eq(await t.page.$$eval(".question", (e) => e.length), 1, "카드 수"); eq(await t.text(".question header"), "체육시설 안전점검 (질문 2)", "번호");
  eq(await t.page.$$eval("#chat-log p.user", (e) => e.map((x) => x.textContent)), [START, "2027년 1분기 중"], "사용자 말풍선"); eq(await t.page.$eval("#chat-input", (e) => e.value), "", "입력칸");
});
card("C 키와 Enter로 보냄, 글자 키만으로는 보내지 않음", { gpt: gpt(CARD) }, async (a) => { await choice("2027년 상반기 중", async (t) => { await t.page.keyboard.press("KeyC"); await sleep(500); eq(users(), 1, "글자 키만 눌렀을 때"); await t.page.keyboard.press("Enter"); })(a); });
card("화살표와 Enter", { gpt: gpt(CARD) }, async (a) => { await choice("아직 미정", async (t) => { await t.page.keyboard.press("ArrowUp"); await t.page.keyboard.press("Enter"); })(a); });
card("E로 직접 입력, 입력칸의 A·C는 글자로 들어감", { gpt: gpt(CARD) }, async (a) => { await choice("ACT 3월", async (t) => { await t.page.keyboard.press("KeyE"); eq(await t.page.evaluate(() => document.activeElement.id), "chat-input", "초점"); await t.page.keyboard.type("ACT 3월"); await t.page.keyboard.press("Enter"); })(a); });
card("↑ 버튼으로 직접 입력을 보냄", { gpt: gpt(CARD) }, async (a) => { await choice("4월 예정", async (t) => { await t.page.type("#chat-input", "4월 예정"); await t.page.click("#chat-send"); })(a); });
for (const [what, reply, want] of [
  ["표시 없음", "점검은 언제 하나요?", 0], ["빈 묶음", "점검은 언제 하나요?\n[[선택]]", 0], ["선택지 1개", "점검은 언제 하나요?\n[[선택]] 점검\n- 1월", 0],
  ["선택지 6개", "점검은 언제 하나요?\n[[선택]] 점검\n" + [1, 2, 3, 4, 5].map((n) => `- ${n}월`).join("\n") + "\n- 아직 미정", 4], ["전화번호가 든 선택지", "점검은 언제 하나요?\n[[선택]] 점검\n- 010-1234-5678로 문의\n- 1월\n- 2월", 2],
  ["표시가 어긋남", "점검은 언제 하나요?\n[[선택지]]\nA) 1월\n② 2월 | 설명 | 더", 2], ["HTML과 60자 넘는 답", "점검은 언제 하나요?\n[[선택]] <b>점검</b>\n- <img src=x onerror=alert(1)>\n- 2월\n- " + "가".repeat(61), 2], ["묶음 안에 JSON", "점검은 언제 하나요?\n[[선택]]\n{\"options\":[\"1월\",\"2월\"]}", 0],
]) card(`어긋난 형식도 오류 없이 질문이 보임: ${what}`, { gpt: [gpt(reply), gpt(SUMMARY)] }, async (a) => {
  const t = await studio(a); await t.say(START); await t.page.waitForSelector(".question #chat-input", { visible: true }); check(/점검은 언제 하나요\?/.test(await t.text(".question .reply")), "질문"); eq(await t.page.$$eval(".question [role=option]", (e) => e.length), want, "선택지 수");
  check(!/\[\[|010-1234/.test(await t.text("#ai")), "표시나 번호가 보임"); eq([await t.page.$("#chat-log .error"), await t.page.$(".question img")], [null, null], "오류·태그");
  await t.page.type("#chat-input", "1월 중"); await t.page.keyboard.press("Enter"); await t.page.waitForSelector("#turn .primary:enabled", { visible: true }); eq(lastUser(), "1월 중", "보낸 답");
});
card("첫 답에 ①②③만 있어도 종류를 고를 수 있음", { gpt: gpt(ASK) }, async (a) => { await choice("③ 보고서로 해 줘", (t) => t.page.click(".question [role=option]:nth-child(3)"))(a); });
card("전송이 실패하면 카드와 입력한 글이 돌아오고 다시 보내면 이어짐", { gpt: [gpt(CARD), json(503, {}), gpt(SUMMARY)] }, async (a) => {
  const t = await studio(a); await t.say(START); await listbox(t); await t.page.type("#chat-input", "5월 예정"); await t.page.keyboard.press("Enter"); await t.page.waitForSelector("#chat-log .error"); await sleep(200); eq([await t.page.$$eval(".question [role=option]", (e) => e.length), await t.page.$eval("#chat-input", (e) => e.value)], [4, "5월 예정"], "카드·입력");
  await t.page.waitForSelector("#chat-log .error button:enabled", { timeout: 17000 }); await t.click("#chat-log .error button"); await t.page.waitForSelector("#turn .primary:enabled", { visible: true }); eq(lastUser(), "5월 예정", "보낸 답"); eq(await t.page.$(".question"), null, "카드"); eq(await t.page.$eval("#chat-input", (e) => e.value), "", "입력칸");
});
card("이름이 든 직접 입력은 가려 보낼지 묻고 카드가 유지됨", { gpt: gpt(CARD) }, async (a) => {
  const t = await studio(a); await t.say(START); await listbox(t); await t.page.type("#chat-input", "담당자 홍길동"); await t.page.keyboard.press("Enter"); await t.has("#ask-text", /담당자 ○○/); await t.click("#ask-no"); await sleep(200); eq([users(), await t.page.$$eval(".question [role=option]", (e) => e.length), await t.page.$eval("#chat-input", (e) => e.value)], [1, 4, "담당자 홍길동"], "취소 뒤");
});
card("작은 창과 긴 답에서도 카드와 입력칸을 쓸 수 있음", { gpt: gpt("점검은 언제 하나요? ".repeat(6) + "\n[[선택]] 점검\n" + ["가", "나", "다", "라"].map((c) => `- ${c.repeat(58)} | ${c.repeat(78)}`).join("\n")) }, async (a) => {
  const t = await studio(a); await t.page.setViewport({ width: 760, height: 520, deviceScaleFactor: 1.5 }); await t.say(START); await listbox(t); await sleep(200);
  for (const s of [".question [role=option]:nth-child(4)", "#chat-input", "#chat-send", "#turn .fast"]) { const ok = await t.page.$eval(s, (e) => { e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(), h = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); return r.left >= 0 && r.right <= innerWidth && (h === e || e.contains(h)); }); check(ok, s + "이 가려짐"); }
});
live("아직 미정 → 완성본에 빨간 ○○가 남고 안내에 나옴", EDITOR_SETUP, { ...GPT, gpt: [gpt(CARD), gpt(SUMMARY), paced(JSON.stringify(DOCS["공문"]))] }, async (a) => {
  const t = await studio(a); await t.say(START); await listbox(t); await t.page.click(".question [role=option]:nth-child(4)"); await t.page.waitForSelector("#turn .primary:enabled", { visible: true }); eq(lastUser(), "아직 미정", "보낸 답"); await warm(t); await make(t); await done(t); await verify(t, self("아직 미정 → 완성본에 빨간 ○○가 남고 안내에 나옴"));
  await t.has("#chat-log", /한글에서 채울 칸/); await t.has("#feedback", /빨간 ○○ \d+곳/); const d = await a.call("docs_live_warm"); check(d.ok, "골격");
});

async function runOne(s) {
  const ctx = { hits: [], routes: Object.fromEntries(Object.entries(s.routing).map(([k, v]) => [k, Array.isArray(v) ? [...v] : v])) };
  const close = await serve(ctx);
  const began = Date.now();
  s.error = await store.run(ctx, async () => {
    const app = new App(s.setup);
    try {
      await Promise.race([s.run(app), sleep(60000).then(() => { throw Error("60초 초과"); })]);
      for (const secret of [KEY, ACCESS, REFRESH, "llm wiki", "client-1", ...PRIVATE_TEXT]) check(!app.log.includes(secret), "ai.log에 비밀 또는 내용");
    } catch (e) { return e.message; } finally { app.stop(); for (const c of cur().contexts ?? []) await c.close().catch(() => {}); }
  });
  s.ms = Date.now() - began;
  close();
}
const list = [...(opt.before ? repro : fixed), ...both].filter((s) => (!opt.only || opt.only.split("|").some((x) => s.name.includes(x))) && !(opt.skip && opt.skip.split("|").some((x) => s.name.includes(x))));
// Studio scenarios measure frames and time, so they run alone after the others.
const alone = (s) => s.name.startsWith("작성");
const queue = list.filter((s) => !alone(s));
await Promise.all(Array.from({ length: 6 }, async () => { while (queue.length) await runOne(queue.shift()); }));
for (const s of list.filter(alone)) await runOne(s);
for (const s of list) console.log((s.error ? "실패  " : "통과  ") + s.name + ` (${(s.ms / 1000).toFixed(1)}초)` + (s.note ? "\n      " + s.note : "") + (s.error ? "\n      " + s.error : ""));
if (chrome) await (await chrome).close();
if (screen !== after && !opt.before) console.log("건너뜀  화면 시나리오(PUPPETEER, CHROME 없음)");
const fail = list.filter((s) => s.error).length;
console.log(`\n통과 ${list.length - fail} · 실패 ${fail} (${opt.before ? "수정 전 " + opt.before : "작업 폴더"})`);
process.exit(fail ? 1 : 0);
