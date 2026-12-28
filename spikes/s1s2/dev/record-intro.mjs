// Run with CHROME, PUPPETEER as in studio-test.mjs. Requires Python 3 and ffmpeg.
// Generate fixtures with ANDOMI_HWPDOC_SAMPLES=$PWD/target/r21 cargo test -p andomi-hwpdoc --lib
import { readFileSync as read, mkdirSync, writeFileSync, copyFileSync, mkdtempSync, rmSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { homedir, tmpdir } from "node:os";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath, pathToFileURL } from "node:url";
const { default: puppeteer } = await import(
  process.env.PUPPETEER ? pathToFileURL(process.env.PUPPETEER).href : "puppeteer-core"
);
const browser = await puppeteer.launch({
  executablePath: process.env.CHROME,
  args: process.env.NO_SANDBOX ? ["--no-sandbox"] : [],
});
const ui = fileURLToPath(new URL("../ui/", import.meta.url));
const host = "http://tauri.localhost",
  studio = "http://studio.localhost";
const external = [],
  errors = [];
const samples = process.env.ANDOMI_HWPDOC_SAMPLES || ui + "../../../target/r21";
const out = homedir() + "/andomi-downloads/video";
mkdirSync(out + "/frames", { recursive: true });
const tmp = mkdtempSync(tmpdir() + "/andomi-");
const json = (name) => JSON.parse(read(samples + "/" + name + ".json"));
function sample(name, changes) {
  return execFileSync("python3", [
    "-c",
    `
import sys,json,io,zipfile,re
buf=io.BytesIO()
with zipfile.ZipFile(sys.argv[1]) as src,zipfile.ZipFile(buf,"w") as dst:
 for entry in src.infolist():
  data=src.read(entry)
  if entry.filename.startswith("Contents/section"):
   for a,b in json.loads(sys.argv[2]).items(): data=data.replace(a.encode(),b.encode())
  # Reproduce the red placeholder style of generated documents in the check fixture.
  if sys.argv[1].endswith("/check.hwpx"):
   if entry.filename=="Contents/header.xml":
    x=data.decode()
    count=int(re.search('<hh:charProperties itemCnt="([0-9]+)"',x)[1])
    red=re.search('<hh:charPr id="8".*?</hh:charPr>',x)[0].replace('id="8"',f'id="{count}"').replace('#000000','#DD1538')
    x=x.replace(f'<hh:charProperties itemCnt="{count}"',f'<hh:charProperties itemCnt="{count+1}"')
    data=x.replace('</hh:charProperties>',red+'</hh:charProperties>').encode()
   elif entry.filename.startswith("Contents/section"):
    run='</hp:t></hp:run><hp:run charPrIDRef="{}"><hp:t>'
    data=data.decode().replace('○○',run.format(count)+'○○'+run.format(8)).encode()
  dst.writestr(entry,data)
sys.stdout.buffer.write(buf.getvalue())`,
    samples + "/" + name + ".hwpx",
    JSON.stringify(changes),
  ]).toString("base64");
}
const page = await browser.newPage();
try {
  page.setDefaultTimeout(7000);
  page.on("pageerror", console.warn);
  await page.setRequestInterception(true);
  page.on("request", async (r) => {
    if (r.url().startsWith("data:") || r.url().startsWith("blob:")) return r.continue();
    const { origin, pathname } = new URL(r.url());
    if (![studio, host].includes(origin)) {
      external.push(r.url());
      return r.abort();
    }
    const child = origin === studio;
    const csp = child
      ? read(ui + "../src-tauri/src/docs_helper/studio.csp", "utf8").trim()
      : JSON.parse(read(ui + "../src-tauri/tauri.conf.json")).app.security.csp;
    if (!child && pathname === "/favicon.ico") return r.respond({ status: 204 });
    try {
      const body =
        pathname === "/"
          ? Buffer.from("<!doctype html><body></body>")
          : read(ui + (child ? "studio" : "") + decodeURIComponent(pathname));
      await r.respond({
        body,
        contentType:
          pathname === "/"
            ? "text/html"
            : {
                html: "text/html",
                js: "text/javascript",
                css: "text/css",
                wasm: "application/wasm",
                svg: "image/svg+xml",
                png: "image/png",
                woff2: "font/woff2",
              }[pathname.split(".").pop()] || "application/octet-stream",
        headers: { "Content-Security-Policy": csp },
      });
    } catch {
      await r.respond({ status: 404 });
    }
  });
  await page.evaluateOnNewDocument(read(ui + "../src-tauri/src/docs_helper/studio-init.js", "utf8"));
  await page.evaluateOnNewDocument(() => {
    if (!/\/(trial|reminder).html/.test(location.pathname)) return;
    let locked = true;
    const day = new Intl.DateTimeFormat("sv-SE", { timeZone: "Asia/Seoul" }).format(new Date());
    window.__TAURI__ = {
      event: { listen() {} },
      core: {
        async invoke(n) {
          if (n === "trial_unlock") locked = false;
          if (n === "trial_unlock" || n === "trial_status")
            return locked
              ? { state: "locked", items: [] }
              : {
                  state: "unlocked",
                  items: [{ id: "demo", title: "시설 안전점검 회의", startAt: day + "T15:00:00+09:00" }],
                };
          return {
            trial_bubble: { side: "right", offset: 290 },
            exaone_key_status: location.search ? "none" : "saved",
            ai_provider: "chatgpt",
            chatgpt_connected: false,
            reminder_get: 10,
          }[n];
        },
      },
    };
  });
  await page.evaluateOnNewDocument(
    'if(location.pathname==="/docpanel.html"){' + read(ui + "../dev/docpanel-stub.js", "utf8") + "\n}",
  );
  const visible = (s) => page.waitForSelector(s, { visible: true });
  const click = async (s) => {
    await visible(s);
    await page.click(s);
  };
  const shots = [];
  let scene = 0,
    caption = "";
  function start(title) {
    console.log(title, shots.reduce((a, s) => a + s.frames, 0) / 30);
    scene++;
  }
  async function shot(frames, selector, hero = false) {
    const pos = selector
      ? await page.$eval(selector, (e) => {
          const r = e.getBoundingClientRect();
          return [r.right - 14, r.top + r.height / 2];
        })
      : null;
    shots.push({
      scene,
      caption,
      frames,
      pos,
      hero,
      png: await page.screenshot({ omitBackground: true, encoding: "base64" }),
    });
  }
  const trial = async (suffix) => {
    await page.setViewport({ width: 438, height: 630 });
    await page.goto(host + "/trial.html" + suffix);
    await sleep(350);
  };
  start("연결");
  await trial("?first");
  await visible("#key:enabled");
  await page.select("#provider", "chatgpt");
  await sleep(250);
  caption = "ChatGPT 계정으로 로그인하거나";
  await shot(105, "#save", true);
  await page.select("#provider", "exaone");
  await click("#key");
  caption = "EXAONE API 키를 입력해 시작하세요";
  await shot(105, "#key");
  const batch = json("batch");
  batch.targets[0][2] = batch.facts[0].text = "시설 점검을 실시합니다.";
  batch.facts[0].length = batch.facts[0].text.length;
  const report = json("check");
  report.items = report.items.filter((i) => ["ending", "unfilled", "sum"].includes(i.kind));
  Object.assign(report, { fix: 1, review: 2, unfilled: 2 });
  report.items[1].count = 2;
  report.items[1].after = "명";
  Object.assign(report.items[0], { after: "", before: "참석 ○○명 [확인] ○○ • 안전성 향상이 " });
  const flow = json("flow-report");
  const revisions = flow.draft.events.filter(e => e.event.kind === "rev");
  for (const item of revisions) item.after = 130;
  const docs = async (sampleData) => {
    await page.setViewport({ width: 1280, height: 646 });
    await page.goto(host + "/docpanel.html");
    await page.evaluate((d) => Object.assign(__docStub, d), {
      agreed: true,
      blank: read(samples+"/blank.hwpx").toString("base64"),
      flow,
      batch,
      report,
      sample: sampleData,
      pickOpen: "시설 안전점검 보고서.hwpx",
    });
    await page.waitForFunction(() => !document.body.inert);
    if (sampleData) await click("#home [data-action=open]");
  };
  start("작성");
  await docs();
  caption = "‘AI와 문서 작성’을 선택하세요";
  await shot(45, "#home [data-action=ai]");
  await click("#home [data-action=ai]");
  async function type(input, frames) {
    await click("#chat-input:enabled");
    for (const c of input) {
      await page.keyboard.sendCharacter(c);
      await shot(frames);
    }
    await shot(24);
    await page.keyboard.press("Enter");
  }
  caption = "원하는 문서를 대화로 설명하세요";
  await type(flow.turns[0].text, 2);
  caption = "먼저 문서 종류를 확인하세요";
  const reportButton = "#answer-2";
  await visible(reportButton);
  await shot(38, reportButton);
  await click(reportButton);
  await visible("#turn .fast:enabled");
  caption = "질문에 답하거나 아직 미정을 선택하세요";
  await type(flow.turns[2].text, 2);
  await visible("#turn .fast:enabled");
  await shot(30,"#answer-1");
  await click("#answer-1");
  await visible("#turn .fast:enabled");
  await type(flow.turns[4].text, 2);
  await visible("#turn .primary:enabled");
  caption = "요약을 확인하고 작성을 시작하세요";
  await shot(55, "#turn .primary");
  await click("#turn .primary");
  await visible(".live-front iframe");
  caption = "확인한 내용부터 문서에 채워집니다";
  const offset = shots.length;
  while (shots.length - offset < 100 && await page.$(".live-front")) await shot(1);
  await shot(1);
  await page.waitForSelector("#ai[open] #chat-send:enabled", {visible:true, timeout:20000});
  caption = "완성한 문서와 한글에서 채울 칸을 확인하세요";
  const motion = shots.slice(offset);
  console.log("motion", motion.length);
  motion.forEach((s, i) => {
    s.frames = Math.floor(((i + 1) * 110) / motion.length) - Math.floor((i * 110) / motion.length);
    s.hero = i === Math.floor(motion.length * 0.45);
  });
  const hold = (seconds) => seconds * 30 - shots.reduce((a, s) => a + s.frames, 0);
  await sleep(200);
  if (hold(22) <= 0) throw Error("draft scene exceeded 22s");
  await shot(hold(22));
  start("다듬기");
  await docs(
    sample("batch", {
      "첫 문장입니다.": "시설 점검을 실시합니다.",
      "둘째 문장입니다.": "점검 결과를 공유합니다.",
      "○○입니다.": "참석 인원은 ○○명입니다.",
    }),
  );
  const action = "nav [data-action=polishAll]";
  await page.waitForSelector(action + ":enabled");
  await click("nav details:has([data-action=polishAll]) summary");
  caption = "AI 메뉴에서 ‘전체 문단 다듬기’를 선택하세요";
  await shot(90, action);
  await click(action);
  await visible("#ask-yes");
  await shot(60, "#ask-yes");
  await click("#ask-yes");
  await visible("#review");
  await sleep(200);
  caption = "원문과 수정안을 비교하고 반영할 문장을 고르세요";
  await shot(150, null, true);
  start("점검");
  await docs(
    sample("check", {
      "&lt;b&gt; 신청인 900101-1234567 확인": "시설 안전점검 결과 보고",
      기대된다: "• 안전성 향상이 기대된다",
      "🎉": "",
      "010-1234-5678": "운영부",
      "a+b@auc.or.kr": "시설부",
    }),
  );
  await visible("#check-open:enabled");
  caption = "제출 전에는 ‘점검’을 눌러 보세요";
  await shot(66, "#check-open");
  await click("#check-open");
  await visible(".check-item");
  await sleep(400);
  caption = "고칠 것과 살펴볼 것, 빨간 ○○ 빈칸을 확인하세요";
  await shot(174, null, true);
  start("일정");
  await trial("#locked");
  await click('[aria-controls="agenda"]');
  await click("#password:enabled");
  caption = "내 일정에서 비밀번호를 입력하고 Enter를 누르세요";
  await shot(40);
  for (const c of "demo1234") {
    await page.keyboard.type(c);
    await shot(7);
  }
  await shot(24);
  await page.keyboard.press("Enter");
  await visible("#items button");
  await sleep(250);
  caption = "오늘의 일정을 확인하세요";
  await shot(90);
  await page.setViewport({ width: 202, height: 66 });
  await page.goto(host + "/reminder.html");
  const bubble = await page.screenshot({ omitBackground: true, encoding: "base64" });
  caption = "회의 10분 전, 말풍선으로 알려 드려요";
  for (let i = 1; i <= 12; i++)
    shots.push({
      ...shots.at(-1),
      caption,
      bubble,
      scale: 1 - (1 - i / 12) ** 3,
      frames: i === 12 ? 139 : 1,
      hero: i === 12,
    });
  if (external.length || errors.length) throw Error(JSON.stringify({ external, errors }));
  const canvas = await browser.newPage();
  await canvas.setViewport({ width: 1280, height: 720 });
  await canvas.setContent('<style>body{margin:0}</style><canvas width="1280" height="720"></canvas>');
  await canvas.evaluate(
    async (sprite) => {
      const ctx = document.querySelector("canvas").getContext("2d");
      async function load(data) {
        const img = new Image();
        img.src = "data:image/png;base64," + data;
        await img.decode();
        return img;
      }
      const mascot = await load(sprite);
      const label = (str, x, y, size, color, weight = 700) => {
        ctx.fillStyle = color;
        ctx.font = weight + " " + size + 'px "Pretendard Variable", sans-serif';
        ctx.fillText(str, x, y);
      };
      window.paint = async ({ png, scene, caption, pos, bubble, scale }) => {
        const img = await load(png);
        const bg = ctx.createLinearGradient(0, 0, 1280, 646);
        bg.addColorStop(0, "#f6f5ff");
        bg.addColorStop(1, "#dbdcff");
        ctx.fillStyle = bg;
        ctx.fillRect(0, 0, 1280, 720);
        const compact = img.width < 500;
        const x = compact ? 392 : 0,
          y = compact ? 8 : 0;
        ctx.textAlign = "left";
        if (compact) {
          label("안도미", 106, 242, 29, "#5746bc", 800);
          label(scene === 1 ? "AI 연결" : "내 일정", 102, 322, 64, "#272350", 800);
          label(scene === 1 ? "처음 시작하기" : "잠금 해제와 알림", 106, 375, 26, "#534e76", 500);
          ctx.drawImage(mascot, 858, 222, 258, 258);
          if (bubble) {
            ctx.save();
            ctx.translate(987, 226);
            ctx.scale(scale, scale);
            ctx.drawImage(await load(bubble), -151, -99, 303, 99);
            ctx.restore();
          }
        }
        ctx.drawImage(img, x, y);
        if (pos) {
          ctx.beginPath();
          ctx.arc(x + pos[0], y + pos[1], 13, 0, 2 * Math.PI);
          ctx.fillStyle = "#ffac3538";
          ctx.fill();
          ctx.strokeStyle = "#fa9e20";
          ctx.lineWidth = 3;
          ctx.stroke();
        }
        ctx.fillStyle = "#211e40";
        ctx.fillRect(0, 646, 1280, 74);
        ctx.textAlign = "center";
        label(caption, 640, 692, 27, "white", 600);
        for (let i = 0; i < 5; i++) {
          ctx.fillStyle = i === scene - 1 ? "#c6baff" : "#555073";
          ctx.fillRect(35 + i * 23, 682, 17, 4);
        }
        return ctx.canvas.toDataURL().split(",")[1];
      };
    },
    read(ui + "sprites/app-celebrate@2x.png", "base64"),
  );
  let concat = "";
  for (const [i, s] of shots.entries()) {
    const path = tmp + "/" + i + ".png";
    writeFileSync(path, await canvas.evaluate((s) => paint(s), s), "base64");
    if (s.hero) copyFileSync(path, out + "/frames/" + s.scene + ".png");
    concat += "file '" + path + "'\noption framerate 30\nduration " + s.frames / 30 + "\n";
  }
  writeFileSync(
    tmp + "/list",
    concat + "file '" + tmp + "/" + (shots.length - 1) + ".png'\noption framerate 30\n",
  );
  execFileSync(process.env.FFMPEG || homedir() + "/.hermes/tools/ffmpeg-9.0.1-linux-x64/bin/ffmpeg", [
    "-y",
    "-loglevel",
    "error",
    "-f",
    "concat",
    "-safe",
    "0",
    "-i",
    tmp + "/list",
    "-vf",
    "fps=30",
    "-frames:v",
    "1560",
    "-an",
    "-c:v",
    "libx264",
    "-threads",
    "4",
    "-crf",
    "15",
    "-pix_fmt",
    "yuv420p",
    "-movflags",
    "+faststart",
    out + "/andomi-intro.mp4",
  ]);
} finally {
  await browser.close();
  rmSync(tmp, { recursive: true, force: true });
}
