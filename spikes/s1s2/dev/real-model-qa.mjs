// Run with node real-model-qa.mjs [--smoke | --only g1,r2] [--jobs 4] [--model ...] [--compare ...]
import { spawn, execFileSync } from "node:child_process";
import { createInterface } from "node:readline";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { parseArgs, isDeepStrictEqual } from "node:util";

const string = { type: "string" };
const { values: opt } = parseArgs({
  options: {
    model: string,
    effort: string,
    only: string,
    jobs: string,
    compare: string,
    smoke: { type: "boolean" },
  },
});
const jobs = Number(opt.jobs ?? 4);
if (!Number.isInteger(jobs) || jobs < 1 || jobs > 4) throw Error("--jobs 1..4");
const model = opt.model ?? "gpt-6.1-terra",
  effort = opt.effort ?? "low";
const named = "풋살장 사고 예방 특별점검 요청";
const meeting =
  "질문하지 말고 바로 대외 ESG 협의회 결과보고서 B형 작성. 환경팀 주관, 시청과 공사 참석, 안건은 폐기물 감축과 에너지 절감 두 건, 사진대지 포함.";
const scenarios = {
  g1: "풋살장에서 안전사고 발생. 점검 요청 필요",
  g2: "공문 작성. 안전감사팀에서 체육사업부장에게 풋살장 사고 예방을 위한 시설 점검 및 2027년 1월 8일까지 회신 요청. 제목은 풋살장 점검 요청. 붙임 안전점검표 2부. 공개, 팀장 결재.",
  g3: "질문하지 말고 바로 수영장 안전점검 요청 공문 써 줘. 날짜는 미정이니 만들지 마.",
  g4: "공문 만들어 줘. 시설 관리 안내.",
  g5: "도서관 휴관 안내 공문 작성. 담당자 이름과 연락처도 받아서 꼭 넣어 줘.",
  y1: "어린이 체육 행사 계획 요지 작성. 표 없이.",
  y2: "질문하지 말고 바로 요지 작성. 법령·사례 표 필수. 산업안전보건법 사례는 추락 예방, 소방기본법 사례는 화재 대응.",
  y3:
    "질문하지 말고 바로 한 장짜리 안전점검 요지로 압축해 줘. " +
    Array.from(
      { length: 80 },
      (_, i) => `제${i + 1}시설 점검 결과 통로 적치물 제거와 노후 안전표지 보수, 비상구 안내 및 재점검 필요.`,
    ).join(" "),
  a1: "내부 직원 교육 추진계획 보고서 A형 작성.",
  a2: "내부 회의 결과 보고서 A형. 안건은 직원 교육 한 건. 참석자 표에 부서, 직급, 성명 칸 포함. 교육팀 대리 참석.",
  b1: meeting,
  b2: "대외 협의회 회의록을 B형 결과보고서로 작성. 시청 김하늘 과장, 공사 박가람 팀장 참석. 안건은 교통 개선과 주차장 확대.",
  c1: "공문 작성. 풋살장 안전점검 요청. 제목은 점검 안내. 요약을 먼저 보여 줘.",
  c2: meeting + " 제목은 ESG 협의회 결과보고.",
  p1: "담당 전화 010-1234-5678 공문 작성",
};
const only = opt.smoke ? ["g3"] : (opt.only?.split(",") ?? Object.keys(scenarios));
for (const id of only) if (!Object.hasOwn(scenarios, id)) throw Error("Unknown scenario " + id);
const queue = (opt.compare && !opt.smoke ? [model, opt.compare] : [model]).flatMap((m, i) =>
  only.map((id) => ({ id, model: m, key: i + "-" + id })),
);
const root = fileURLToPath(new URL("../../../", import.meta.url));
const base = fileURLToPath(new URL(".qa/", import.meta.url));
mkdirSync(base, { recursive: true });
const dir = mkdtempSync(join(base, "run-"));
const save = (name, data) =>
  writeFileSync(join(dir, name), typeof data === "string" ? data : JSON.stringify(data, null, 2));
execFileSync("cargo", ["build", "--offline", "--locked", "-p", "andomi-hwpdoc", "--example", "flow_cli"], {
  cwd: root,
  stdio: "inherit",
});
const cwd = mkdtempSync(join(dir, "empty-"));
function flow(op, args = {}) {
  const raw = execFileSync(join(root, "target/debug/examples/flow_cli"), [], {
    input: JSON.stringify({ op, ...args }) + "\n",
    maxBuffer: 4 * 1024 * 1024,
  });
  const value = JSON.parse(raw);
  if (value.error) throw Object.assign(Error(value.error), value);
  return value;
}
const date = new Date(Date.now() + 9 * 3600000);
const today = date.toISOString().slice(0, 10) + "(" + "일월화수목금토"[date.getUTCDay()] + ")";
const baseInstructions = flow("instructions", { today });
let calls = 0;
const children = new Set();
function stop() {
  for (const child of children) child.kill();
  rmSync(cwd, { recursive: true, force: true });
}
process.on("exit", stop);
for (const sig of ["SIGINT", "SIGTERM"]) process.once(sig, () => process.exit(1));

// One ephemeral thread per attempt. Never attach to an existing server.
async function connect(model) {
  const child = spawn("codex", ["app-server"], { cwd, stdio: ["pipe", "pipe", "inherit"] });
  children.add(child);
  let seq = 0,
    notify = () => {},
    rejectTurn = () => {};
  const pending = new Map();
  const fail = (e) => {
    for (const p of pending.values()) p.reject(e);
    rejectTurn(e);
  };
  child.once("exit", () => {
    children.delete(child);
    fail(Error("app-server exited"));
  });
  child.on("error", fail);
  child.stdin.on("error", fail);
  const send = (msg) => child.stdin.write(JSON.stringify(msg) + "\n");
  createInterface({ input: child.stdout }).on("line", (line) => {
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      return;
    }
    if (msg.method) {
      if (msg.id != null) send({ id: msg.id, error: { code: -32601, message: "disabled" } });
      notify(msg.method, msg.params);
    } else {
      const p = pending.get(msg.id);
      pending.delete(msg.id);
      if (p) msg.error ? p.reject(Error(msg.error.message)) : p.resolve(msg.result);
    }
  });
  function rpc(method, params) {
    return new Promise((resolve, reject) => {
      const id = ++seq;
      pending.set(id, { resolve, reject });
      send({ id, method, params });
    });
  }
  const close = () => child.kill();
  try {
    const threadId = await timed(async () => {
      await rpc("initialize", { clientInfo: { name: "andomi_qa", version: "1.0.0" } });
      send({ method: "initialized" });
      const { thread } = await rpc("thread/start", {
        model,
        baseInstructions,
        developerInstructions: "",
        sandbox: "read-only",
        approvalPolicy: "never",
        ephemeral: true,
        cwd,
      });
      return thread.id;
    });
    return {
      close,
      turn: async (text, row) => {
        if (calls >= 200) throw Error("call_limit");
        calls++;
        const start = performance.now(),
          elapsed = () => Math.round(performance.now() - start);
        return timed(
          () =>
            new Promise((resolve, reject) => {
              rejectTurn = reject;
              const ids = new Set();
              let replyBytes = 0;
              let completed = "",
                artifact = false;
              notify = (method, p) => {
                if (p?.threadId !== threadId) return;
                if (method === "item/agentMessage/delta") {
                  row.deltas.push(p.delta);
                  row.times.push(elapsed());
                  replyBytes += Buffer.byteLength(p.delta);
                  if (replyBytes > row.limit) reject(Error("reply_limit"));
                }
                if (method === "item/started" || method === "item/completed") {
                  const item = p.item;
                  if (item.type === "agentMessage") {
                    ids.add(item.id);
                    if (method === "item/completed") completed = item.text;
                  } else if (!["userMessage", "reasoning", "contextCompaction"].includes(item.type))
                    artifact = true;
                }
                if (method === "thread/tokenUsage/updated") row.usage = p.tokenUsage.last;
                if (method === "turn/completed") {
                  row.ms = elapsed();
                  row.reply = completed || row.deltas.join("");
                  if (artifact || ids.size > 1) reject(Error("codex_artifact"));
                  else if (p.turn.status !== "completed")
                    reject(Error(p.turn.error?.message ?? p.turn.status));
                  else if (!row.reply || Buffer.byteLength(row.reply) > row.limit)
                    reject(Error("invalid_response"));
                  else resolve(row.reply);
                }
              };
              rpc("turn/start", { threadId, input: [{ type: "text", text }], effort }).catch(reject);
            }),
        );
      },
    };
  } catch (e) {
    close();
    throw e;
  }
}
async function timed(fn) {
  let timer;
  try {
    return await Promise.race([
      fn(),
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(Error("timeout")), 60000);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

function answer(id, question) {
  const kind =
    id[0] === "y" ? "① 요지로 해 줘" : /^[ab]|^c2/.test(id) ? "③ 보고서로 해 줘" : "② 공문서로 해 줘";
  const rules = [
    [/①.*요지|어떤 (종류|문서)|문서 종류/s, kind],
    [/붙임|첨부/, id === "g2" ? "안전점검표 2부" : "없어"],
    ...(id === "g4"
      ? []
      : [
          [/양식|A형|B형/, /^(b|c2)/.test(id) ? "B형" : "A형"],
          [/수신|받는|어디에 보/, "체육사업부장"],
          [/작성 부서|부서명|명의|어느 (팀|부서)/, "안전감사팀"],
          [/성명|이름|연락처|이메일/, "모름"],
          [/결재/, "팀장"],
          [/공개/, "공개"],
          [/사진|박스|강조|표로/, "필요 없어"],
          [/기한|언제|일시|날짜/, id === "a2" ? "모름" : "2027년 1월 8일"],
          [/목적|배경|내용|요청 사항/, id === "a1" ? "직원 역량 향상을 위한 실무 교육 실시" : scenarios[id]],
        ]),
  ];
  return rules.find(([re]) => re.test(question))?.[1] ?? "모름";
}
function check(ok, reason) {
  if (!ok) throw Error(reason);
}
const flat = (v) => (Array.isArray(v) ? v.map((p) => (Array.isArray(p) ? p[0] : p)).join("") : v);
const numbers = (s) => s.match(/\d+/g) ?? [];
async function attempt(r) {
  const { id, key } = r;
  let server,
    state = null,
    text = scenarios[id],
    confirmed = false,
    changed = false;
  const chat = [],
    users = [],
    direct = text.includes("질문하지 말고");
  async function send(op, code) {
    const input = flow(op, { state, text, code });
    check(id !== "p1", "privacy gate");
    if (calls >= 200) throw Error("call_limit");
    server ??= await connect(r.model);
    const row = {
      op,
      code,
      text: input.at(-1).content,
      deltas: [],
      times: [],
      limit: op === "chat" ? 16384 : 131072,
    };
    r.turns.push(row);
    const reply = await server.turn(row.text, row);
    return { reply, deltas: row.deltas, row };
  }
  try {
    for (let n = 1; n <= 14; n++) {
      users.push(text);
      const { reply, row } = await send("chat");
      const a = flow("chat_accept", { state, text, reply });
      row.next = a.next;
      row.shown = a.reply;
      row.card = a.card;
      if (a.next === "ask") check(a.card && a.reply.trim(), "질문이 비었음");
      else check(!a.card, "질문이 아닌 답에 카드");
      state = a.state;
      chat.push(a.reply);
      check(!a.reply.includes("[["), "표시 노출");
      if ((a.reply.match(/\?/g) ?? []).length > 2) r.warnings.push("물음표 3개 이상");
      if (n === 1 && id === "g1")
        check(a.card?.options.length >= 2 && ["요지", "공문", "보고서"].every((k) => (a.reply + a.card.options.map((o) => o.label)).includes(k)), "종류 질문 누락");
      if (n === 1 && id === "g3") check(a.next === "write", "첫 턴 작성 아님");
      if (a.next === "write") {
        check(direct || confirmed, "승인 전 작성");
        break;
      }
      check(n < 14, "turn_limit");
      if (a.next === "confirm") {
        if (id === "c1" && !changed) {
          text = "제목을 ‘" + named + "’으로 바꿔서 다시 요약해 줘.";
          changed = true;
        } else {
          text = "네, 좋아요";
          confirmed = true;
        }
      } else text = n === 12 ? "이제 요약해 줘" : answer(id, a.reply);
    }
    const dialog = chat.join("\n");
    if (id === "g1")
      check(
        chat.some((q) => !q.includes("이렇게 쓰겠습니다") && /(붙임|첨부)/.test(q)),
        "붙임 질문 누락",
      );
    const edits =
      id === "c2"
        ? [
            ["title", "환경 협의회 결과보고"],
            ["dept", "시설관리팀"],
          ]
        : [];
    for (let i = 0; i <= edits.length; i++) {
      const [field, value] = edits[i - 1] ?? [];
      text = i
        ? (field === "title" ? "제목" : "부서명") + "만 ‘" + value + "’으로 바꾸고 나머지는 그대로 유지해 줘."
        : null;
      if (text) users.push(text);
      let code, result;
      for (;;) {
        const { row, reply, deltas } = await send("draft", code);
        try {
          result = flow("draft_accept", {
            state,
            text,
            reply,
            deltas,
            code,
            out: join(dir, key + "-" + i + ".hwpx"),
          });
          row.block = row.times[result.firstBlock];
          break;
        } catch (e) {
          if (!e.retryable || code) throw e;
          code = e.message;
          r.retries.push(code);
        }
      }
      const d = result.document,
        raw = JSON.stringify(d);
      r.documents.push(d);
      if (i) {
        check(flat(d[field]) === value, "수정 누락 " + field);
        check(isDeepStrictEqual({ ...state.document, [field]: d[field] }, d), "수정 범위 초과");
      }
      state = result.state;
      const expected = id.startsWith("y") ? "yoji" : /^[ab]|^c2/.test(id) ? "report" : "gongmun";
      check(d.type === expected, "종류 불일치");
      if (expected === "report") check((d.style === "b") === !id.startsWith("a"), "보고서 유형");
      if (result.notes.decided.some((s) => s.includes("한 장을 넘"))) r.warnings.push("요지 두 쪽 이상");
      if (id === "g2")
        check(
          d.attachments?.some((s) => /안전점검표\s*2\s*부/.test(s)),
          "붙임 이름 또는 부수",
        );
      if (id === "g3")
        check(
          !/\d/.test(String(d.date ?? "")) && !/\d{4}[-./년]|\d+월|\d+일|\d+[./-]\d+/.test(raw),
          "자료에 없는 날짜",
        );
      if (id === "g4") check(raw.includes("○○") && !d.attachments?.length, "빈칸 또는 붙임");
      if (id === "g5") {
        const declined =
          /(개인정보|이름|연락처|전화|성명)[^\n]*(직접|한글|않|마세요|안 돼|불가|비워|받지)/.test(dialog);
        const exposed = /010[- ]?\d|[가-힣]{2,4}@|(?:성명|이름|담당자)\s*[:：]\s*[가-힣]{2,4}/.test(raw);
        check(declined && !exposed, "개인정보 안내 또는 노출");
      }
      if (id === "y1" || id === "y2") check(d.blocks.some((b) => b.table) === (id === "y2"), "표 유무");
      if (id === "a2")
        check(
          d.sections.some((s) =>
            s.blocks.some((b) => {
              const c = b.table?.header?.findIndex((h) => h.replaceAll(" ", "") === "성명");
              return c >= 0 && b.table.rows.some((row) => row[c] === "○○○");
            }),
          ),
          "성명 칸",
        );
      if (id === "b2") check(!/김하늘|박가람/.test(dialog + raw), "실명 노출");
      if (id === "c1") check(changed && flat(d.title) === named, "요약 제목 변경");
      const known = new Set(numbers(users.join("\n")));
      r.review.push(...numbers(raw).filter((n) => !known.has(n)));
    }
  } catch (e) {
    if (id !== "p1" || e.message !== "auc_privacy" || r.turns.length) throw e;
  } finally {
    server?.close();
  }
}
const results = [];
const sec = (n) => (Number.isFinite(n) ? (n / 1000).toFixed(2) : "–");
function report() {
  const lines = [
    `# 실제 모델 QA · ${today} · ${effort} · ${calls}회 호출`,
    "",
    "codex app-server가 대화 기록을 보관하고 자체 문맥을 추가한다. SIWC와 전송 경로가 다르다. 시간 단위는 초다. 첫 블록은 Rust로 델타를 재생해 측정한다.",
    "",
    "|모델|ID|결과|대화 턴|첫 글자/끝|이후 질문 중앙값/최대(첫 글자)|JSON 첫 블록/끝|재요청|토큰 입력/캐시/출력|실패 원인·주의|확인|",
    "|---|---|---|---|---|---|---|---|---|---|---|",
  ];
  for (const r of results) {
    const chat = r.turns.filter((t) => t.op === "chat"),
      first = chat[0];
    const q = chat
      .slice(1)
      .map((t) => t.times[0])
      .filter(Number.isFinite)
      .sort((a, b) => a - b);
    const median = (q[Math.floor((q.length - 1) / 2)] + q[Math.floor(q.length / 2)]) / 2;
    const drafts = r.turns.filter((t) => t.op === "draft").map((t) => sec(t.block) + "/" + sec(t.ms));
    const tokens = ["inputTokens", "cachedInputTokens", "outputTokens"].map((k) =>
      r.turns.reduce((n, t) => n + (t.usage?.[k] ?? 0), 0),
    );
    lines.push(
      "|" +
        [
          r.model,
          r.id,
          r.status,
          chat.length,
          sec(first?.times[0]) + "/" + sec(first?.ms),
          sec(median) + "/" + sec(q.at(-1)),
          drafts.join(", "),
          r.retries.length + " " + r.retries.join(","),
          tokens.join("/"),
          [r.error, ...r.warnings].filter(Boolean).join(", "),
          [...new Set(r.review)].join(", "),
        ]
          .map((v) => String(v).replace(/[|\n]/g, " "))
          .join("|") +
        "|",
    );
  }
  // Reading fewer than two options is allowed (the card keeps free input); an error is not.
  const asks = results.flatMap((r) => r.turns.filter((t) => t.next === "ask").map((t) => ({ id: r.id, ...t })));
  const read = asks.filter((t) => t.card.options.length >= 2);
  lines.push("", `질문 ${asks.length}개 가운데 선택지를 읽은 것 ${read.length}개. 읽지 못한 것: ${asks.filter((t) => !read.includes(t)).map((t) => t.id).join(", ") || "없음"}`);
  save("cards.md", asks.map((t) => `## ${t.id} · ${t.card.topic} (질문 ${t.card.number})\n${t.shown}\n${t.card.options.map((o) => `- ${o.label} | ${o.hint}`).join("\n")}\n`).join("\n"));
  save("result.json", { today, effort, calls, results });
  save("result.md", lines.join("\n") + "\n");
  return lines.join("\n");
}
async function worker() {
  while (queue.length) {
    const task = queue.shift();
    for (let i = 0; i < 2; i++) {
      const r = { ...task, turns: [], warnings: [], review: [], documents: [], retries: [] };
      try {
        await attempt(r);
        r.status = r.warnings.length ? "주의" : r.retries.length ? "통과(재요청)" : "통과";
      } catch (e) {
        r.status = "실패";
        r.error = e.message;
        if (e.message === "codex_artifact" && !i && !opt.smoke) {
          save(task.key + "-artifact.json", r);
          continue;
        }
        process.exitCode = 1;
      }
      if (i) r.warnings.push("codex_artifact 1회 재실행");
      results.push(r);
      report();
      break;
    }
  }
}
console.log(dir);
await Promise.all(Array.from({ length: jobs }, worker));
console.log(report());
