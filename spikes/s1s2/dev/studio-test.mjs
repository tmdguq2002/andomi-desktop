import { appendFileSync, readFileSync as read } from "node:fs";
import assert from "node:assert/strict";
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
try {
  const page = await browser.newPage();
  page.setDefaultTimeout(15000);
  const shot = async (name) => {
    if (process.env.STUDIO_SHOTS) await page.screenshot({ path: process.env.STUDIO_SHOTS + "/" + name + ".png" });
  };
  await page.setViewport({ width: 960, height: 600 });
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => {
    if (m.type() === "error") errors.push(m.text().slice(0, 160));
  });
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
              }[pathname.split(".").pop()] || "application/octet-stream",
        headers: { "Content-Security-Policy": csp },
      });
    } catch {
      await r.respond({ status: 404 });
    }
  });
  await page.evaluateOnNewDocument(read(ui + "../src-tauri/src/docs_helper/studio-init.js", "utf8"));
  await page.goto(host);
  await page.evaluate(async () => {
    window.calls = [];
    window.__TAURI__ = { core: { invoke: (n) => calls.push(n) } };
    const { connectStudio } = await import("/studio-host.js");
    window.editor = await connectStudio(document.body);
  });
  const frame = page.frames().find((f) => f.url().startsWith(studio));
  assert.equal(await frame.evaluate(() => devicePixelRatio >= 2), true);
  assert.equal(await frame.evaluate(() => typeof indexedDB), "undefined");
  assert.equal(
    await frame.evaluate(() => {
      parent.postMessage({ type: "rhwp-request", method: "docs_file_save" }, "http://tauri.localhost");
      try {
        parent.__TAURI__.core.invoke("mock_only");
        return false;
      } catch (e) {
        return e.name === "SecurityError";
      }
    }),
    true,
  );
  assert.deepEqual(await page.evaluate(() => calls), []);
  assert.deepEqual(external, []);
  assert.deepEqual(errors, []);
  console.log("isolated Studio ready, parent IPC blocked");
  async function checkCarets(pens) {
    // Read composited Chromium frames, independently of Studio's metrics.
    // Each purple caret should have freshly darkened ink on its left.
    const gaps = [];
    for (let n = 0; n < 6; n++) {
      if (n) await new Promise(resolve => setTimeout(resolve, 160));
      const name = n === 0 ? "start" : n === 3 ? "middle" : null;
      const path = name && process.env.STUDIO_SHOTS
        ? process.env.STUDIO_SHOTS + (pens === 1 ? "/writing-" : "/parallel-") + name + ".png"
        : undefined;
      const png = await page.screenshot({encoding:"base64", path});
      const frameGaps = await page.evaluate(async png => {
        const img = new Image();
        img.src = "data:image/png;base64," + png;
        await img.decode();
        const canvas = document.createElement("canvas");
        const w = canvas.width = img.width, h = canvas.height = img.height;
        const ctx = canvas.getContext("2d");
        ctx.drawImage(img,0,0);
        const data = ctx.getImageData(0,0,w,h).data;
        const prev = window.lastWritingFrame;
        window.lastWritingFrame = data;
        if (!prev) return [];
        const purple = i => data[i] === 117 && data[i+1] === 51 && data[i+2] === 235;
        const gaps = [];
        for (let i=0; i<data.length; i+=4) {
          if (!purple(i) || purple(i-4) || purple(i-4*w) || !purple(i+4*w)) continue;
          let gap = Infinity;
          for (let row=i; purple(row); row+=4*w) {
            for (let dx=1; dx<=12; dx++) {
              const j=row-4*dx;
              if (data[j]<175 && prev[j]-data[j]>60) gap=Math.min(gap,dx-1);
            }
          }
          gaps.push(gap);
        }
        return gaps;
      }, png);
      if (n) assert.equal(frameGaps.length, pens, "missing caret");
      gaps.push(...frameGaps);
    }
    console.log("writing caret gaps in CSS pixels", gaps);
    await page.evaluate(() => delete window.lastWritingFrame);
    assert.ok(gaps.every(g => g != null && g <= 3));
  }
  const samples = process.env.ANDOMI_HWPDOC_SAMPLES;
  if (samples) {
    if (process.env.STUDIO_SHOTS) {
      await page.evaluate(async (data) => {
        const el = document.querySelector("iframe");
        el.width = 930;
        el.height = 560;
        await editor.loadFile(Uint8Array.from(atob(data), c => c.charCodeAt(0)), "bold.hwpx");
      }, read(samples + "/bold.hwpx").toString("base64"));
      await new Promise(resolve => setTimeout(resolve, 900));
      await shot("bold");
    }
    await page.setViewport({width:960,height:1220});
    await page.evaluate(async data => {
      const el = document.querySelector("iframe");
      el.width = 930;
      el.height = 1180;
      await editor.loadFile(Uint8Array.from(atob(data), c => c.charCodeAt(0)), "example.hwpx", {skipUnsavedGuard:true});
      const {port2} = new MessageChannel();
      el.contentWindow.postMessage("andomi-writing", "http://studio.localhost", [port2]);
    }, read(samples + "/example.hwpx").toString("base64"));
    await frame.waitForSelector(".andomi-writing", {visible:true, timeout:2500});
    await checkCarets(2);
    await frame.evaluate(() => window.dispatchEvent(new Event("wheel")));
    await page.setViewport({width:960,height:600});
    assert.equal(await frame.$(".andomi-writing"), null);
    const auc = {};
    for (const kind of ["yoji", "report", "report_b", "gongmun"]) {
      auc[kind] = read(samples + "/auc-" + kind + ".hwpx").toString("base64");
      if (process.env.STUDIO_SHOTS) {
        await page.evaluate(async data => {
          const el = document.querySelector("iframe");
          el.width = 930;
          el.height = 2820;
          await editor.loadFile(Uint8Array.from(atob(data), c => c.charCodeAt(0)), "auc.hwpx", {skipUnsavedGuard:true});
        }, auc[kind]);
        await new Promise(resolve => setTimeout(resolve, 350));
        await page.screenshot({path: process.env.STUDIO_SHOTS + "/" + kind + ".png", fullPage: true});
      }
    }
    const forms = ["yoji", "result", "gongmun"].map(id =>
      JSON.parse(read(ui + "../../../crates/andomi-docfmt/templates/" + id + ".json", "utf8")));
    await page.evaluateOnNewDocument(data => { window.__docTemplates = data; }, forms);
    await page.evaluateOnNewDocument(read(ui + "../dev/docpanel-stub.js", "utf8"));
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"reduce"}]);
    await page.goto(host + "/docpanel.html");
    assert.equal(await page.$eval("#writing-motion", el => el.checked), false);
    await page.emulateMediaFeatures([]);
    await page.evaluate((fixture) => Object.assign(window.__docStub, fixture), {
      auc,
      blank: read(samples + "/blank.hwpx").toString("base64"),
      sample: read(samples + "/editor.hwpx").toString("base64"),
      facts: JSON.parse(read(samples + "/editor.json")),
    });
    const visible = (selector) => page.waitForSelector(selector, { visible: true });
    const click = async (selector) => {
      await visible(selector);
      await page.click(selector);
    };
    const menu = async (action) => {
      const selector = 'nav [data-action="' + action + '"]';
      await page.waitForSelector(selector + ":enabled");
      await click("details:has(" + selector.slice(4) + ") summary");
      await click(selector);
    };
    await page.waitForFunction(() => !document.body.inert);
    assert.equal(await page.evaluate(() => document.documentElement.scrollHeight <= innerHeight), true);
    await shot("r7home");
    await click("#home [data-action=open]");
    // The first paragraph contains section controls. Send navigation to Studio's
    // real input, independent of page layout, DPI and the host's menu focus.
    const focusDocument = async () => {
      const iframe = await visible(".surface:not(.staging) iframe");
      const child = await iframe.contentFrame();
      const input = '[aria-label="문서 편집 입력"]';
      await child.waitForSelector(".document-page-canvas", { visible: true });
      await child.focus(input);
      await child.waitForFunction(selector =>
        document.hasFocus() && document.activeElement.matches(selector), {}, input);
    };
    await focusDocument();
    await page.keyboard.down("Control");
    await page.keyboard.press("End");
    await page.keyboard.up("Control");
    const metrics = await page.metrics();
    const heap = "Chromium host JS heap bytes " + metrics.JSHeapUsedSize;
    console.log(heap);
    if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, heap + "\n");
    await menu("polish");
    await page.waitForSelector("#confirm[open], #feedback.error", { visible: true });
    assert.equal(await page.$eval("#confirm", el => el.open), true,
      await page.$eval("#feedback", el => el.textContent));
    await visible("#confirm[open]");
    assert.deepEqual(await page.evaluate(() => {
      const { section, paragraph } = __docStub.calls.find(c => c.cmd === "docs_paragraph").args;
      return [section, paragraph];
    }), [0, 1]);
    assert.match(await page.$eval("#confirm-message", el => el.textContent), /시설 점검을 실시합니다\./);
    assert.equal(await page.evaluate(() => __docStub.sent || 0), 0);
    assert.equal(await page.evaluate(() => document.activeElement.id), "confirm-cancel");
    await page.keyboard.press("Escape");
    await page.waitForFunction(() => __docStub.previewCount() === 0);
    await menu("polish");
    await click("#confirm-send");
    await visible("#compare[open]");
    assert.deepEqual(
      await page.evaluate(() => ["before", "after"].map((id) => document.getElementById(id).textContent)),
      ["시설 점검을 실시합니다.", "시설을 점검합니다."],
    );
    assert.equal(await page.evaluate(() => document.querySelector("#undo").disabled), true);
    await visible("#before del");
    await visible("#after ins");
    assert.equal(await page.$eval("#after ins", el => el.textContent), "을");
    await shot("r7compare");
    await click("#apply");
    const applied = page.frames().find(f => f.url().startsWith(studio));
    await applied.waitForSelector(".andomi-applied span", {visible:true, timeout:3000});
    assert.equal(await applied.$eval(".andomi-applied span", el => el.textContent.includes("안도미")), true);
    await shot("applied");
    await menu("undo");
    await page.waitForFunction(() => document.querySelector("#feedback").textContent.includes("되돌렸"));
    await menu("save");
    await page.waitForFunction(() => __docStub.saved === 1);
    console.log("polish, compare, apply, revert, save passed");
    await menu("saveAs");
    await page.select("#format", "hwp");
    await click("#save-file");
    await page.waitForFunction(() => __docStub.saved === 2);
    await menu("new");
    await page.waitForFunction(() => document.querySelector("#filename").textContent === "새 문서.hwpx");

    await focusDocument();
    await shot("r7blank");
    await page.keyboard.type("draft");
    await menu("open");
    await click("#ask-no");
    await menu("style");
    await click("#ask-yes");
    await page.waitForFunction(() => document.querySelector("#feedback").textContent.includes("서식을 적용"));
    await menu("cover");
    await page.type("#cover-title", "보고서");
    await click("#cover-ai");
    await click("#confirm-send");
    await click("#candidates button");
    await click("#insert");
    await click("#ask-yes");
    await page.waitForFunction(() => document.querySelector("#feedback").textContent.includes("표지를 넣었"));
    await menu("close");
    await click("#ask-no");
    assert.equal(await page.evaluate(() => __docStub.closed || 0), 0);
    await menu("ai");
    assert.deepEqual(await page.$$eval("#ai-template option", opts => opts.map(o => o.text)), ["요지", "결과서", "공문서"]);
    const answer = async (id, value = "") => {
      await visible('#ai-answer[data-field="' + id + '"]');
      if (value) await page.type("#ai-answer", value);
      await click("#ai-next");
    };
    await page.select("#ai-template", "gongmun");
    await click("#ai-next");
    await answer("subject", "협조 요청");
    await answer("dept", "기획부");
    await answer("to", "총무팀");
    await answer("via");
    await answer("content", "자료 회신 요청");
    await answer("tone");
    await answer("focus");
    await visible('[data-field="attachments"][aria-required="true"]');
    await click("#ai-next");
    await answer("attachments","없음");
    assert.equal(await page.$eval("#ai-answer", e => e.placeholder), "기획부장");
    await page.evaluate(() => __docStub.emit("docs://cleared"));
    await menu("ai");
    await page.select("#ai-template", "result");
    await click("#ai-next");
    await answer("subject", "대외 협의회");
    await answer("overview", "협의회 개최");
    await answer("results", "시설 점검");
    await answer("next");
    await shot("r7form");
    await answer("style");
    await answer("intro", "결과 요약");
    await answer("subtitle");
    await answer("dept", "운영부");
    for (const field of ["approval", "cooperation", "disclosure", "table", "focus", "photo"]) await answer(field);
    await visible(".answer-row");
    assert.equal(await page.evaluate(() => __docStub.sent), 2);
    await shot("review");
    await click(".answer-row");
    await page.type("#ai-answer", " 결과서");
    await click("#ai-next");
    assert.match(await page.$eval(".answer-row", el => el.textContent), /결과서/);
    await click("#ai-preview");
    await visible("#confirm[open]");
    assert.equal(await page.evaluate(() => __docStub.sent), 2);
    await click("#confirm-send");
    await visible("#md[open]");
    assert.equal(await page.$eval("#md-auc", el => el.checked), true);
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"reduce"}]);
    await click("#writing-motion");
    assert.equal(await page.$eval("#writing-motion", el => el.checked), true);
    await page.setViewport({width:1200,height:1180});
    await click("#md-save:enabled");
    await click("#ask-yes");
    await page.waitForFunction(() => !document.querySelector("#md").open);
    assert.equal(await page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_create").at(-1).args.form.kind), "report_b");
    const writing = page.frames().find(f => f.url().startsWith(studio));
    await writing.waitForSelector(".andomi-writing span", {visible:true, timeout:2000});
    await checkCarets(1);
    await writing.waitForSelector(".andomi-writing", {hidden:true, timeout:6000});
    await shot("writing-end");
    await page.setViewport({width:960,height:600});
    await page.emulateMediaFeatures([]);
    console.log("new report_b writing motion passed");
    await menu("md");
    await page.evaluate(() => __docStub.emit("docs://cleared"));
    assert.equal(await page.evaluate(() => document.querySelector("#md-text").value), "");
    assert.equal(await page.evaluate(() => document.querySelectorAll("iframe").length), 1);
    // A late EXAONE reply must not reopen the dialog after a lock.
    await menu("title");
    await page.type("#cover-title", "가상 제목");
    await page.evaluate(() => __docStub.setDelay(0, 400));
    await click("#cover-ai");
    await click("#confirm-send");
    await page.waitForFunction(() => __docStub.sent === 4);
    await page.evaluate(() => __docStub.emit("docs://cleared"));
    await new Promise((resolve) => setTimeout(resolve, 500));
    assert.equal(await page.evaluate(() => document.querySelector("dialog[open]") === null), true);
    assert.equal(await page.evaluate(() => document.querySelector("#candidates").textContent), "");
    await page.evaluate(() => __docStub.emit("docs://close"));
    await click("#ask-yes");
    await page.waitForFunction(() => __docStub.closed === 1);
    console.log("save as, blank, rules, title, cover, dirty guard, template, markdown, lock passed");
  }
  await page.evaluateOnNewDocument(() => {
    if (!location.pathname.endsWith("/trial.html")) return;
    window.requests = [];
    window.__TAURI__ = {
      event: { listen() {} },
      core: { async invoke(name, args) {
        requests.push(name);
        if (name === "account_action") {
          requests.push(args.action + "-" + args.provider);
          if (args.action === "login") return new Promise((resolve, reject) => {
            window.finishLogin = resolve;
            window.stopLogin = reject;
          });
          if (args.action === "install") window.installed = true;
          return;
        }
        if (name === "account_cancel") return window.stopLogin("login_cancelled");
        if (name === "exaone_key_delete") return "none";
        const item = {id:"abc", title:"알림 시험", startAt:"2099-01-01T09:00:00+09:00"};
        if (name === "exaone_key_save" && ["google","chatgpt"].includes(args.provider) && args.key === "") {
          window.savedProvider = args.provider;
          return "saved";
        }
        if (name === "reminder_get") return 10;
        if (name === "reminder_status") return {minutes:10,count:1,next:window.alertAt/1000,checked:1,failure:null};
        if (name === "reminder_test") return;
        if (name === "trial_add") {
          window.alertAt = Date.parse(args.startAt) - 600000;
          return {state:"unlocked",items:[{id:"first",...args}]};
        }
        if (name === "schedule_complete") return {state:"unlocked", items:[{...item, completed:args.completed}]};
        return {
          ai_provider:window.savedProvider || "google", account_installed:window.installed || args?.provider !== "claudecode", exaone_key_status: location.search ? "none" : "saved", trial_bubble: { side: "top", offset: 100 },
          docs_show: "ok", trial_status: { state: "unlocked", items: location.hash ? [] : [item] },
          update_check: {current:"1.0.0",latest:"1.1.0",newer:true},
          ai_consent_status: true, exaone_schedule: { title: "회의", date: "2027-01-01", allDay: true },
        }[name];
      } },
    };
  });
  await page.setViewport({ width: 360, height: 620 });
  await page.goto(host + "/trial.html");
  await page.waitForSelector("#home > #docs:first-child", { visible: true });
  assert.equal(await page.$("#chat"), null);
  await new Promise(resolve => setTimeout(resolve, 400));
  await shot("menu");
  await page.click("#docs");
  await page.waitForFunction(() => requests.includes("docs_show"));
  await page.click('[aria-controls="agenda"]');
  await page.waitForSelector("#quick:enabled", { visible: true });
  await page.click("#items button");
  await page.waitForFunction(() => document.querySelector("#items span")?.style.textDecoration === "line-through");
  await page.click("#items button");
  await page.waitForFunction(() => document.querySelector("#items span")?.style.textDecoration === "");
  await page.type("#quick", "회의");
  await page.click("#quick-go");
  await page.waitForSelector("dialog[open]");
  assert.equal(await page.evaluate(() => requests.includes("exaone_schedule")), false);
  assert.match(await page.$eval("#question", el => el.textContent), /Gemini/);
  await page.click("#accept");
  await page.waitForSelector("#draft-title", { visible: true });
  await page.click("#draft-cancel");
  await page.waitForSelector("#quick", { visible: true });
  assert.equal(await page.evaluate(() => requests.includes("trial_add")), false);
  await page.click("#menu");
  await page.click('[aria-controls="ai"]');
  await page.waitForSelector("#update:enabled", {visible:true});
  assert.equal(await page.$eval("#provider", el => el.value), "google");
  assert.equal(await page.$eval("#key", el => el.hidden), true);
  await page.select("#provider", "exaone");
  await page.type("#key", "mock");
  await page.select("#provider", "claudecode");
  await page.waitForFunction(() => document.querySelector("#connect-help").textContent.includes("설치 필요"));
  assert.equal(await page.$eval("#save", el => el.disabled), true);
  assert.equal(await page.$eval("#key", el => el.value), "");
  await page.click("#update");
  await page.waitForSelector("dialog[open]");
  assert.match(await page.$eval("#question", el => el.textContent), /1\.1\.0/);
  await page.click("#cancel");
  assert.equal(await page.evaluate(() => requests.includes("update_install")), false);
  console.log("menu, completion, schedule preview, provider switch and update cancellation passed");
  await page.goto(host + "/trial.html?first");
  await page.waitForSelector("#key:enabled", {visible:true});
  for (const [id, label] of [["chatgpt","ChatGPT"],["claudecode","Claude"],["google","Google"]]) {
    await page.select("#provider", id);
    assert.equal(await page.$eval("#key", el => el.hidden), true);
    if (id === "claudecode") {
      await page.click("#install");
      await page.click("#cancel");
      assert.equal(await page.evaluate(() => requests.includes("install-claudecode")), false);
      await page.click("#install");
      await page.click("#accept");
      await page.waitForFunction(() => requests.includes("install-claudecode"));
    }
    await page.waitForSelector("#save:enabled", {visible:true});
    assert.equal(await page.$eval("#save", el => el.textContent), id === "chatgpt" ? "ChatGPT로 계속" : label + "로 로그인");
    await page.click("#save");
    await page.waitForSelector("#login-cancel:enabled", {visible:true});
    assert.equal(await page.evaluate(id => requests.includes("login-" + id), id), true);
    assert.equal(await page.evaluate(() => requests.includes("exaone_key_save")), false);
    if (id === "chatgpt") await page.click("#login-cancel");
    else if (id === "claudecode") await page.evaluate(() => stopLogin("cli_timeout"));
    else await page.evaluate(() => finishLogin());
    if (id !== "google") await page.waitForFunction(word => document.querySelector("#feedback").textContent.includes(word), {}, id === "chatgpt" ? "취소" : "초과");
  }
  await page.waitForSelector("#home", {visible:true});
  await page.click('[aria-controls="ai"]');
  await page.click("#logout");
  await page.click("#accept");
  await page.waitForFunction(() => requests.includes("logout-google"));
  assert.equal(await page.evaluate(() => requests.includes("exaone_key_delete")), true);
  await page.goto(host + "/trial.html?first");
  await page.waitForSelector("#key:enabled", {visible:true});
  await page.select("#provider", "chatgpt");
  assert.equal(await page.$eval("#install", el => el.hidden), true);
  assert.equal(await page.$eval("#logout", el => el.hidden), true);
  assert.equal(await page.evaluate(() => requests.includes("account_installed")), false);
  for (const [code,word] of [["gpt_timeout","초과"],["gpt_plan","요금제"],["gpt_limit","사용 한도"]]) {
    await page.click("#save");
    await page.waitForSelector("#login-cancel:enabled", {visible:true});
    await page.evaluate(code => stopLogin(code), code);
    await page.waitForFunction(word => document.querySelector("#feedback").textContent.includes(word), {}, word);
    assert.equal(await page.evaluate(() => requests.includes("exaone_key_save")), false);
  }
  await page.click("#save");
  await page.waitForSelector("#login-cancel:enabled", {visible:true});
  await page.evaluate(() => finishLogin());
  await page.waitForSelector("#home", {visible:true});
  await page.click('[aria-controls="ai"]');
  assert.match(await page.$eval("#badge", el => el.textContent), /ChatGPT/);
  await page.click("#delete");
  await page.click("#accept");
  await page.waitForFunction(() => requests.includes("logout-chatgpt"));
  assert.equal(await page.evaluate(() => requests.includes("exaone_key_delete")), true);
  console.log("ChatGPT plan, usage limit, timeout, connection and disconnect passed");
  console.log("account installation, browser login, cancellation, timeout and logout passed");
  await page.evaluateOnNewDocument(() => {
    if (!location.pathname.endsWith("/reminder.html")) return;
    window.__TAURI__ = {core:{async invoke(name, args) {
      if (name === "reminder_ready") window.ready = true;
      if (name === "reminder_finish") window.openedPanel = args.open;
    }}};
  });
  await page.goto(host + "/trial.html#first");
  await page.waitForSelector('[aria-controls="agenda"]', {visible:true});
  await page.click('[aria-controls="agenda"]');
  await page.waitForSelector("#add:enabled", {visible:true});
  assert.equal(await page.$eval("#remind", el => el.value), "10");
  await page.type("#title", "비공개 회의");
  await page.$eval("#start", el => el.value = "2099-01-01T09:00");
  await page.click("#add");
  await page.waitForSelector("#items button", {visible:true});
  await page.click("#lock");
  await page.waitForFunction(() => requests.includes("trial_lock"));
  const reminderAt = await page.evaluate(() => window.alertAt);
  assert.equal(reminderAt, Date.parse("2099-01-01T08:50:00+09:00"));
  assert.equal(await page.$eval("body", el => el.innerText.includes("비공개 회의")), false);
  await page.click('[aria-controls="ai"]');
  await page.waitForSelector("#reminder-test:enabled", {visible:true});
  await page.click("#reminder-test");
  await page.waitForFunction(() => requests.includes("reminder_test"));
  assert.match(await page.$eval("#reminder-status", el => el.textContent), /10분 전에.*1건.*08:50:00.*마지막 검사.*마지막 실패 없음/);
  await page.setViewport({width:202, height:66});
  for (const click of [true, false]) {
    await page.goto(host + "/reminder.html");
    await page.waitForFunction(() => window.ready === true);
    assert.equal(await page.$("#home"), null);
    assert.equal(await page.$eval("button", el => el.innerText), "일정 알림 · 확인하기 ›");
    if (click) {
      await shot("reminder");
      await page.click("button");
    }
    await page.waitForFunction(expected => window.openedPanel === expected, {}, click);
  }
  console.log("first launch, account setup and reminder click/expiry passed");
  await page.evaluateOnNewDocument(() => {
    if (!location.pathname.endsWith("/calendar.html")) return;
    const day = new Intl.DateTimeFormat("sv-SE", {timeZone:"Asia/Seoul"}).format(new Date());
    const item = {id:"abc", title:"달력 시험", startAt:day + "T10:00:00+09:00"};
    window.__TAURI__ = {event:{listen() {}}, core:{async invoke(name, args) {
      if (name === "calendar_lock") return "ok";
      if (name === "schedule_complete" && args.id === item.id) item.completed = args.completed;
      return {state:"unlocked", items:[item]};
    }}};
  });
  await page.setViewport({width:1000,height:680});
  await page.goto(host + "/calendar.html");
  await page.waitForSelector(".date .entry", {visible:true});
  await page.click(".date .entry");
  await page.waitForSelector("#entries button", {visible:true});
  await page.click("#entries button");
  await page.waitForFunction(() => [".date .entry span", "#entries li span"].every(
    s => document.querySelector(s)?.style.textDecoration === "line-through"));
  await page.click("#cancel");
  await page.click("#lock");
  await page.waitForFunction(() => !document.querySelector(".date .entry"));
  assert.equal(await page.$eval("body", el => el.textContent.includes("달력 시험")), false);
  console.log("calendar completion and lock passed");
  assert.deepEqual(external, []);
  assert.deepEqual(errors, []);
} catch (e) {
  for (const p of await browser.pages())
    console.log(
      await p
        .evaluate(() => [
          document.querySelector("#feedback")?.textContent,
          window.__docStub?.calls.map((c) => c.cmd),
        ])
        .catch(() => null),
    );
  console.log(errors, external);
  throw e;
} finally {
  await browser.close();
}
