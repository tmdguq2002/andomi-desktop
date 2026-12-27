import { existsSync, appendFileSync, readFileSync as read } from "node:fs";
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
    if (/^stage=(studio_ready|studio|motion) ms=\d+$/.test(m.text())) console.log(m.text());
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
  // Simulate a late initial scroll reset and a slow first Studio frame.
  await page.evaluateOnNewDocument(() => {
    addEventListener("message", e => {
      if (!e.isTrusted || e.source !== parent) return;
      if (e.data === "andomi-show-body") window.__showBody = true;
      if (e.data !== "andomi-writing-body") return;
      document.querySelector("#scroll-container").scrollTop = 0;
      const raf = window.requestAnimationFrame;
      window.requestAnimationFrame = callback => {
        window.requestAnimationFrame = raf;
        return setTimeout(() => raf.call(window, callback), 700);
      };
    }, true);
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
    // Each purple caret should have newly revealed ink on its left.
    const gaps = [];
    for (let n = 0; n < 6; n++) {
      // Sample six frames within the shortest animation.
      if (n) await new Promise(resolve => setTimeout(resolve, pens === 1 ? 95 : 60));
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
              if (Math.abs(prev[j]-data[j])>60 && !(prev[j]===117 && prev[j+1]===51 && prev[j+2]===235)) gap=Math.min(gap,dx-1);
            }
          }
          gaps.push(Number.isFinite(gap) ? gap : null);
        }
        return gaps;
      }, png);
      if (n) assert.equal(frameGaps.length, pens, `frame ${n}, caret gaps: ${JSON.stringify(frameGaps)}`);
      gaps.push(...frameGaps);
    }
    console.log("writing caret gaps in CSS pixels", gaps);
    await page.evaluate(() => delete window.lastWritingFrame);
    assert.ok(gaps.every(g => g != null && g <= 3),
      `${pens} caret(s), gaps in CSS px by frame: ${JSON.stringify(gaps)} (null = no new ink within 12px)`);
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
    await page.evaluateOnNewDocument(read(ui + "../dev/docpanel-stub.js", "utf8"));
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"reduce"}]);
    await page.goto(host + "/docpanel.html");
    assert.equal(await page.$eval("#chat-motion", el => el.checked), false);
    await page.emulateMediaFeatures([]);
    await page.evaluate((fixture) => Object.assign(window.__docStub, fixture), {
      auc,
      chats:Object.fromEntries(["a","b","answered","updated","yoji","gongmun"].map(name => {
        const bundle = JSON.parse(read(samples + "/chat-" + name + ".json"));
        return [name, {...bundle, data:Buffer.from(bundle.data).toString("base64")}];
      })),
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
      const selector = '[data-action="' + action + '"]';
      await page.waitForSelector("nav " + selector + ":enabled");
      await click("nav details:has(" + selector + ") summary");
      // The menu overlaps the cross-origin Studio frame. A layout box alone
      // doesn't mean Chromium has painted the open menu above that frame.
      const item = await visible("nav details[open] " + selector + ":enabled");
      await item.evaluate(() => new Promise(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
      const received = await item.evaluateHandle(button => {
        const result = {clicked:false};
        button.addEventListener("click", e => { result.clicked = e.isTrusted; }, {once:true});
        return result;
      });
      await item.click();
      assert(await received.evaluate(result => result.clicked), `Menu click missed: ${action}`);
      await received.dispose();
      await item.dispose();
    };
    await page.waitForFunction(() => !document.body.inert);
    assert.equal(await page.evaluate(() => document.documentElement.scrollHeight <= innerHeight), true);
    await shot("r7home");
    assert.equal(await page.$eval("#check-open", b => b.disabled), true);
    const shared = existsSync(samples + "/check.hwpx");
    const body = {section:0, paragraph:1, length:7, part:"body", cell:null, movable:true};
    const base = {before:"", after:"", count:1, suggestion:null, sum:null};
    const report = shared ? JSON.parse(read(samples + "/check.json")) : {
      fix:1, review:2, unfilled:3, truncated:false, items:[
        {...base, kind:"rrn", severity:"fix", at:body, text:"900101-1******", suggestion:"지우세요"},
        {...base, kind:"sum", severity:"review", at:{...body, paragraph:0, length:0, part:"table", cell:{row:1,col:1}},
          text:"합계", sum:{written:"120명", added:"118"}},
        {...base, kind:"unfilled", severity:"review", at:body, text:"○○", count:3},
      ],
    };
    const originalSample = await page.evaluate(() => __docStub.sample);
    await page.evaluate(async (sample, report) => {
      const {RhwpEditor} = await import("/editor/index.js");
      const focus = RhwpEditor.prototype.focusTarget;
      RhwpEditor.prototype.focusTarget = async function(target) {
        const result = await focus.call(this, target);
        window.selection = (await this.getSelectionContext()).target;
        return result;
      };
      Object.assign(__docStub, {sample, report});
    }, read(samples + (shared ? "/check.hwpx" : "/table.hwpx")).toString("base64"), report);
    await click("#home [data-action=open]");
    await click("#check-open:enabled");
    await visible("#check .check-item");
    assert.deepEqual(await page.$$eval("#check h2", els => els.map(el => el.textContent)),
      ["고칠 것 " + report.fix, "살펴볼 것 " + report.review]);
    const total = report.items.find(i => i.sum);
    const {row, col} = total.at.cell;
    const cell = `${row+1}행 ${col+1}열`;
    const content = await page.$eval("#check", el => el.innerText);
    assert(content.includes(cell) && content.includes(`적힌 값 ${total.sum.written} · 더한 값 ${total.sum.added}`));
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth &&
      document.documentElement.scrollHeight <= innerHeight && document.querySelector("#check").offsetWidth === 300));
    assert.equal(await page.$eval('#check [aria-label="다시 점검"][title="다시 점검"]', b => b.textContent), "↻");
    await shot("check");
    const jump = async (item, msg) => {
      const rows = await page.$$("#check .check-item");
      await rows[report.items.indexOf(item)].click();
      await page.waitForFunction(msg => document.querySelector("#feedback").textContent.includes(msg), {}, msg);
      const target = await page.evaluate(() => window.selection);
      assert.equal(target.section, item.at.section);
      assert.equal(target.paragraph, item.at.paragraph);
      assert.equal(await page.evaluate(() => document.activeElement.tagName), "IFRAME");
    };
    const paragraph = report.items.find(i => i.at.part === "body" && i.at.length);
    await jump(total, cell);
    await jump(paragraph, "쪽으로 이동");
    await page.keyboard.type("x");
    await page.evaluate(() => {
      __docStub.report = {fix:0, review:0, unfilled:0, items:[], truncated:false};
    });
    await click("#check [aria-current]");
    await page.waitForFunction(() => document.querySelector("#feedback").textContent.includes("고쳤거나"));
    assert.equal(await page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_check").length), 2);
    await page.evaluate(r => { r.items[0].before = "<b>"; __docStub.report = r; }, report);
    await menu("save");
    await page.waitForFunction(() => document.querySelector("#feedback").textContent.includes("[점검]"));
    assert((await page.$eval("#check", el => el.innerText)).includes("<b>"));
    assert.equal(await page.$eval("#check-open", el => el.textContent), "점검 " + (report.fix + report.review));
    await page.evaluate(() => { __docStub.failNext.docs_check = "invalid_file"; });
    await menu("save");
    await page.waitForFunction(() => document.querySelector("#check-open").textContent === "점검");
    assert.equal(await page.$eval("#feedback", el => el.textContent), "저장했어요.");
    await page.evaluate(() => __docStub.emit("docs://cleared"));
    assert(await page.$eval("#check", el => el.hidden && !el.querySelector("#check-results").textContent));
    // Clearing the check panel expands Studio by 300px. Wait for the child
    // viewport to catch up before opening the file menu over it.
    const studioFrame = page.frames().find(f => f.url().startsWith(studio));
    await studioFrame.waitForFunction(width => innerWidth === width, {}, page.viewport().width);
    await page.evaluate(() => {
      __docStub.checkReply = () => new Promise(resolve => { window.release = resolve; });
    });
    await menu("save");
    await page.waitForFunction(() => !!window.release);
    await menu("new");
    await page.waitForFunction(() => document.querySelector("#filename").textContent === "새 문서.hwpx");
    await page.evaluate(() => release(__docStub.report));
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => resolve())));
    assert.equal(await page.$eval("#check-open", el => el.textContent), "점검");
    console.log("check panel, navigation, edit, save, clear and stale reply passed", shared ? "shared" : "stub");
    const fixtures = await page.evaluate(() => ({chats:__docStub.chats,auc:__docStub.auc, blank:__docStub.blank, facts:__docStub.facts}));
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"reduce"}]);
    await page.reload();
    await page.evaluate(data => Object.assign(__docStub, data), {
      ...fixtures, report, agreed:true, sample:read(samples + "/batch.hwpx").toString("base64"),
      batch:JSON.parse(read(samples + "/batch.json")),
    });
    await page.waitForFunction(() => !document.body.inert);
    await click("#home [data-action=open]");
    await menu("polishAll");
    await click("#ask-no");
    assert.equal(await page.evaluate(() => __docStub.sent || 0), 0);
    await menu("polishAll");
    await click("#ask-yes");
    await visible("#review");
    assert.equal(await page.evaluate(() => __docStub.sent), 2);
    await click("#include-change");
    await click("#next-change");
    assert.equal(await page.$eval("#before", el => el.textContent), "둘째 문장입니다.");
    await click("#previous-change");
    assert.equal(await page.$eval("#include-change", el => el.checked), false);
    await click("#include-change");
    await click("#apply");
    await page.waitForFunction(() => document.querySelector("#feedback").textContent.includes("2개 문단을 바꿨어요"));
    await menu("undo");
    await page.waitForFunction(() => document.querySelector("#feedback").textContent.includes("되돌렸"));
    await page.evaluate(() => __docStub.setDelay(0, 400));
    await menu("polishAll");
    await click("#ask-yes");
    await page.waitForFunction(() => __docStub.sent === 3);
    await click("#ai-abort");
    await new Promise(resolve => setTimeout(resolve, 500));
    assert.equal(await page.evaluate(() => __docStub.sent), 3);
    assert.equal(await page.$eval("#compare", el => el.open), false);
    console.log("whole document review, adjacent changes, undo and cancel passed");
    await page.reload();
    await page.emulateMediaFeatures([]);
    await page.evaluate(data => Object.assign(__docStub, data), {...fixtures, sample:originalSample, report});
    await page.waitForFunction(() => !document.body.inert);
    await click("#home [data-action=open]");
    // The first paragraph contains section controls. Send navigation to Studio's
    // real input, independent of page layout, DPI and the host's menu focus.
    const checkZoom = async child => {
      const [zoom, width, pixels, available] = await child.evaluate(() => {
        const canvas = document.querySelector(".document-page-canvas");
        return [Number(canvas.dataset.rhwpRenderedZoom), canvas.getBoundingClientRect().width,
          canvas.width, document.querySelector("#scroll-container").clientWidth];
      });
      console.log("Studio zoom, CSS width, raster width, viewport", zoom, width, pixels, available);
      assert(zoom > 1 && width <= available && width >= available - 45);
      assert(pixels >= 2 * width - 1);
    };
    const focusDocument = async () => {
      const iframe = await visible(".surface:not(.staging) iframe");
      const child = await iframe.contentFrame();
      const input = '[aria-label="문서 편집 입력"]';
      await child.waitForSelector(".document-page-canvas", { visible: true });
      await checkZoom(child);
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
    await visible("#ask[open]");
    assert.deepEqual(await page.evaluate(() => {
      const { section, paragraph } = __docStub.calls.find(c => c.cmd === "docs_paragraph").args;
      return [section, paragraph];
    }), [0, 1]);
    assert.equal(await page.evaluate(() => __docStub.sent || 0), 0);
    await page.keyboard.press("Escape");
    await menu("polish");
    await visible("#ai-safe");
    assert.equal(await page.$eval("#ask-yes", el => el.disabled), true);
    await click("#ai-safe");
    await click("#ask-yes");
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
    await applied.waitForSelector(".andomi-applied", {hidden:true});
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
    await menu("close");
    await click("#ask-no");
    assert.equal(await page.evaluate(() => __docStub.closed || 0), 0);
    await menu("ai");
    const chat = async input => {
      await visible("#chat-input:enabled");
      await page.type("#chat-input", input);
      await page.keyboard.press("Enter");
    };
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"reduce"}]);
    // The dialog can move as chat bubbles reflow. Target the checkbox by
    // keyboard so a stale pointer coordinate cannot silently miss the toggle.
    const toggleMotion = async expected => {
      const checkbox = await visible("#chat-motion:enabled");
      await checkbox.press("Space");
      assert.equal(await checkbox.evaluate(el => el.checked), expected);
    };
    await toggleMotion(true);
    await page.setViewport({width:1100,height:728});
    await page.evaluate(() => { __docStub.chat = "b"; __docStub.setDelay(0, 1500); });
    await chat("회의 결과보고서 써 줘");
    await page.waitForSelector(".staging[inert] iframe");
    assert.equal(await page.$eval("#ai-pending", el => el.hidden), false);
    await click("#ask-yes");
    await visible("#ai[open] #chat-input:enabled");
    await page.evaluate(() => __docStub.setDelay(0, 30));
    const questionVisible = () => page.evaluate(() =>
      ((doc, chat) => doc.right <= chat.left || doc.bottom <= chat.top)(
        document.querySelector(".surface iframe").getBoundingClientRect(),
        document.querySelector("#ai").getBoundingClientRect()) &&
      ["#chat-log p:last-child", "#chat-input:enabled"].every(selector => {
        const el = document.querySelector(selector);
        if (!el) return false;
        const r = el.getBoundingClientRect();
        return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === el;
      }));
    const writing = page.frames().find(f => f.url().startsWith(studio));
    const visiblePage = frame => frame.evaluate(() => {
      const view = document.querySelector("#scroll-container").getBoundingClientRect();
      const pages = [...document.querySelectorAll(".document-page-canvas")];
      const visible = pages.filter(canvas => {
        const r = canvas.getBoundingClientRect();
        return r.bottom > view.top && r.top < view.bottom;
      }).sort((a,b) => a.offsetTop - b.offsetTop)[0];
      if (!visible || Math.abs(visible.getBoundingClientRect().top - view.top) > 16) return 0;
      return 1 + Math.floor(visible.offsetTop / visible.offsetHeight);
    });
    assert.equal(await visiblePage(writing), 2);
    await checkZoom(writing);
    await writing.waitForSelector(".andomi-writing span", {visible:true, timeout:2000});
    assert.equal(await visiblePage(writing), 2);
    await checkCarets(1);
    await writing.waitForSelector(".andomi-writing", {hidden:true, timeout:6000});
    assert.equal(await visiblePage(writing), 2);
    const checkClosed = async (frame, expected) => {
      await frame.evaluate(() => {
        window.fitDone = false;
        document.querySelector("#sb-zoom-fit-width").addEventListener("click", () => {
          requestAnimationFrame(() => requestAnimationFrame(() => { window.fitDone = true; }));
        }, {once:true});
      });
      await click("#ai [data-cancel]");
      await frame.waitForFunction(() => {
        const canvas = document.querySelector(".document-page-canvas");
        return window.fitDone && canvas?.width >= 2 * (innerWidth - 65) &&
          canvas.getBoundingClientRect().width >= document.querySelector("#scroll-container").clientWidth - 45;
      });
      await checkZoom(frame);
      assert.equal(await visiblePage(frame), expected);
      // Check the very first open layout, even if Studio replies before the next CDP call.
      await page.evaluate(() => {
        const dialog = document.querySelector("#ai");
        window.chatSeparatedOnOpen = false;
        const observer = new MutationObserver(() => {
          if (!dialog.open) return;
          observer.disconnect();
          const doc = document.querySelector(".surface iframe").getBoundingClientRect();
          const chat = dialog.getBoundingClientRect();
          window.chatSeparatedOnOpen = doc.right <= chat.left || doc.bottom <= chat.top;
        });
        observer.observe(dialog, {attributeFilter:["open"]});
      });
      await menu("ai");
      await visible("#ai[open] #chat-input:enabled");
      assert(await page.evaluate(() => window.chatSeparatedOnOpen));
    };
    await checkClosed(writing, 2);
    await shot("writing-end");
    assert(await page.$eval("#check", el => el.hidden));
    assert.equal(await page.$eval("#check-open", el => el.textContent), "점검 " + (report.fix + report.review));
    assert((await page.$eval("#feedback", el => el.textContent)).includes("빨간 ○○ " + report.unfilled + "곳"));
    // Approximate the maximized client area after taskbar and title bar.
    for (const [width,height] of [[1092,540],[910,440]]) {
      await page.setViewport({width,height});
      assert(await questionVisible());
      assert.equal(await page.$eval(".surface", el => el.clientHeight), height - 62 - 90);
    }
    await page.setViewport({width:960,height:600});
    await page.emulateMediaFeatures([]);
    console.log("new report_b writing motion passed");
    assert.equal(await page.$eval("#chat-log p:last-child", el => el.textContent), "결정 사항 ○○에 무엇을 넣을까요?");
    assert(await questionVisible());
    await page.evaluate(() => { __docStub.chat = "answered"; });
    await toggleMotion(false);
    await chat("시범 운영 결정");
    await visible("#ai[open] #chat-input:enabled");
    assert.deepEqual(await page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_ai_send").at(-1).args.conversation.focus.path),
      ["sections", 0, "blocks", 0, "square"]);
    assert.match(await page.$eval("#chat-log p:last-child", el => el.textContent), /장소 \[확인\]/);
    await click("#chat-skip");
    assert.match(await page.$eval("#chat-log p:last-child", el => el.textContent), /기획부 · 인원.*○○명/);
    await click("#chat-skip");
    assert(await page.$eval("#fill", el => el.hidden));
    await page.setViewport({width:1880,height:980});
    await page.evaluate(() => { __docStub.chat = "updated"; });
    await chat("제목 변경");
    await visible("#ai[open] #chat-input:enabled");
    const updated = page.frames().find(f => f.url().startsWith(studio));
    assert.equal(await updated.evaluate(() => window.__showBody), true);
    assert.equal(await visiblePage(updated), 2);
    assert.equal(await updated.$(".andomi-writing"), null);
    await checkZoom(updated);
    await checkClosed(updated, 2);
    assert.equal(await page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_ai_send").at(-1).args.conversation.previous.sections[0].blocks[0].square), "결정 사항 시범 운영 결정");
    assert.equal(await page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_chat_render").at(-1).args.document.title), "제목 변경");
    await menu("ai");
    const original = await page.$(".surface iframe");
    await chat("blocked");
    await visible("#chat-log .error");
    assert.match(await page.$eval("#chat-log .error", el => el.textContent), /개인정보/);
    assert.ok(await original.evaluate(el => el.isConnected));
    assert.equal(await page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_ai_consent" && c.args.agreed).length), 1);
    await page.evaluate(() => { __docStub.failNext.docs_ai_send = "auc_json"; });
    await chat("회의 보고서");
    await page.waitForFunction(() => document.querySelector("#chat-input").value === "회의 보고서" &&
      document.querySelector("#chat-log p:last-child").textContent.includes("문서 서식"));
    assert.ok(await original.evaluate(el => el.isConnected));
    await page.$eval("#chat-input", el => { el.value = ""; });
    await page.evaluate(() => { __docStub.failNext.docs_ai_send = "ai_timeout"; });
    await chat("시간 초과 시험");
    await page.waitForFunction(() => document.querySelector("#chat-input").value === "시간 초과 시험" &&
      document.querySelector("#chat-log p:last-child").textContent.includes("시간이 초과"));
    assert.equal(await page.$(".staging"), null);
    assert.ok(await original.evaluate(el => el.isConnected));
    await page.$eval("#chat-input", el => { el.value = ""; });
    await page.evaluate(() => __docStub.setDelay(0, 350));
    await chat("취소 시험");
    await page.waitForFunction(() => __docStub.sent === 6);
    assert.equal(await page.$eval("#chat-input", el => el.value), "");
    await click("#ai-abort");
    assert.equal(await page.$(".staging"), null);
    await new Promise(resolve => setTimeout(resolve, 450));
    assert.ok(await original.evaluate(el => el.isConnected));
    assert.equal(await page.$eval("#chat-input", el => el.value), "");
    await page.keyboard.press("Escape");
    console.log("chat question, generation, follow-up, privacy block and cancellation passed");
    await menu("ai");
    await page.evaluate(() => __docStub.setDelay(0, 400));
    await chat("잠금 시험");
    await page.waitForFunction(() => __docStub.sent === 7);
    await page.evaluate(() => __docStub.emit("docs://cleared"));
    await new Promise((resolve) => setTimeout(resolve, 500));
    assert.equal(await page.evaluate(() => document.querySelector("dialog[open]") === null), true);
    assert.equal(await page.evaluate(() => document.querySelector("#chat-log").textContent), "");
    await menu("ai");
    await page.evaluate(() => {
      __docStub.chat = "a";
    });
    await page.setViewport({width:960,height:600,deviceScaleFactor:1});
    await toggleMotion(true);
    await chat("내부 점검 계획 오후 2시 예산 1000만원");
    await click("#ask-yes");
    await visible("#ai[open] #chat-input:enabled");
    const plain = page.frames().find(f => f.url().startsWith(studio));
    assert.deepEqual({page:await visiblePage(plain), question:await questionVisible()}, {page:2, question:true});
    await plain.waitForSelector(".andomi-writing span", {visible:true, timeout:2000});
    await plain.waitForSelector(".andomi-writing", {hidden:true, timeout:6000});
    assert.equal(await visiblePage(plain), 2);
    await checkZoom(plain);
    await checkClosed(plain, 2);
    const expectQuestions = async patterns => {
      for (const pattern of patterns) {
        assert(await questionVisible());
        assert.match(await page.$eval("#chat-log p:last-child", el => el.textContent), pattern);
        await click("#chat-skip");
      }
      assert.match(await page.$eval("#chat-log p:last-child", el => el.textContent), /빈 곳을 찾지 못했어요/);
    };
    await expectQuestions([/장소: ○○○/, /○까지 메일/, /추후 확정/, /^(?!.*(?:14:00|10,000|1차)).*17명.*8개소.*맞나요/]);
    // Chromium can shrink a cross-origin frame to 640 CSS px at emulated
    // 150% DPI. Test the 960px fit above and repeat navigation at high DPI.
    await page.setViewport({width:960,height:600,deviceScaleFactor:1.5});
    for (const [name, motion, expected] of [
      ["a",true,2], ["a",false,2], ["yoji",false,1], ["gongmun",false,1],
      ["yoji",true,1], ["gongmun",true,1],
    ]) {
      await page.evaluate(({name,motion}) => {
        __docStub.chat = name;
        document.querySelector("#chat-motion").checked = motion;
      }, {name,motion});
      await chat("다시 작성");
      await visible("#ai[open] #chat-input:enabled");
      const frame = page.frames().find(f => f.url().startsWith(studio));
      assert.equal(await visiblePage(frame), expected, name);
      if (motion) {
        await frame.waitForSelector(".andomi-writing span", {visible:true, timeout:2000});
        await frame.waitForSelector(".andomi-writing", {hidden:true, timeout:6000});
      } else assert.equal(await frame.$(".andomi-writing"), null);
      assert.equal(await visiblePage(frame), expected, name);
      assert(await questionVisible());
      console.log("Studio", name, "motion", motion, "page", expected);
      await expectQuestions(name === "yoji" && !motion ? [/미정/, /부서.*빈칸/, /2026.*맞나요/] : []);
    }
    await page.setViewport({width:960,height:600,deviceScaleFactor:1});
    await page.evaluate(() => __docStub.emit("docs://close"));
    await (await visible("#ask[open] #ask-yes:enabled")).press("Enter");
    await page.waitForFunction(() => __docStub.closed === 1);
    console.log("save as, blank, dirty guard, chat, lock passed");
  }
  await page.evaluateOnNewDocument(() => {
    if (!location.pathname.endsWith("/trial.html")) return;
    window.requests = [];
    window.__TAURI__ = {
      event: { listen() {} },
      core: { async invoke(name, args) {
        requests.push(name);
        if (name === "chatgpt_diagnose" && args.confirmed) return ["ok", "gpt_no_models", "skipped"];
        if (name === "account_action") {
          requests.push(args.action + "-" + args.provider);
          if (args.action === "login") return new Promise((resolve, reject) => {
            window.finishLogin = resolve;
            window.stopLogin = reject;
          });
          return;
        }
        if (name === "account_cancel") return window.stopLogin("login_cancelled");
        if (name === "exaone_key_delete") return "none";
        const item = {id:"abc", title:"알림 시험", startAt:"2099-01-01T09:00:00+09:00"};
        if (name === "exaone_key_save" && args.provider === "chatgpt" && args.key === "") {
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
          ai_provider:window.savedProvider || "chatgpt", exaone_key_status: location.search === "?retired" ? "retired" : location.search ? "none" : "saved", trial_bubble: { side: "top", offset: 100 },
          docs_show: "ok", trial_unlock: {state:"unlocked",items:[]}, trial_status: { state: location.hash === "#locked" ? "locked" : "unlocked", items: location.hash ? [] : [item] },
          update_check: {current:"1.0.0",latest:"1.1.0",newer:true},
          ai_consent_status: true, exaone_schedule: { title: "회의", date: "2027-01-01", allDay: true },
        }[name];
      } },
    };
  });
  await page.setViewport({ width: 360, height: 620 });
  await page.goto(host + "/trial.html#locked");
  await page.waitForSelector("#home:not([hidden])");
  await page.click('[aria-controls="agenda"]');
  await page.waitForSelector("#password:enabled", {visible:true});
  await page.type("#password","test");
  await page.$eval("#password", el => {
    for (const options of [{isComposing:true},{keyCode:229},{repeat:true}])
      el.dispatchEvent(new KeyboardEvent("keydown",{key:"Enter",...options}));
  });
  assert.equal(await page.evaluate(() => requests.includes("trial_unlock")), false);
  await page.keyboard.press("Enter");
  await page.waitForSelector("#quick:enabled",{visible:true});
  assert.equal(await page.evaluate(() => requests.filter(x => x === "trial_unlock").length),1);
  console.log("unlock Enter and IME passed");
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
  assert.match(await page.$eval("#question", el => el.textContent), /ChatGPT/);
  await page.click("#accept");
  await page.waitForSelector("#draft-title", { visible: true });
  await page.click("#draft-cancel");
  await page.waitForSelector("#quick", { visible: true });
  assert.equal(await page.evaluate(() => requests.includes("trial_add")), false);
  await page.click("#menu");
  await page.click('[aria-controls="ai"]');
  await page.waitForSelector("#update:enabled", {visible:true});
  assert.equal(await page.$eval("#provider", el => el.value), "chatgpt");
  assert.equal(await page.$eval("#key", el => el.hidden), true);
  await page.select("#provider", "exaone");
  await page.type("#key", "mock");
  await page.select("#provider", "chatgpt");
  assert.equal(await page.$eval("#key", el => el.value), "");
  await page.click("#diagnose");
  await page.waitForSelector("dialog[open]");
  assert.equal(await page.evaluate(() => requests.includes("chatgpt_diagnose")), false);
  await page.click("#accept");
  await page.waitForSelector("#diagnosis div");
  assert.match(await page.$eval("#diagnosis", el => el.textContent), /토큰 갱신 · 성공.*모델 목록.*모델이 없습니다.*짧은 응답 · 건너뜀/);
  await page.click("#update");
  await page.waitForSelector("dialog[open]");
  assert.match(await page.$eval("#question", el => el.textContent), /1\.1\.0/);
  await page.click("#cancel");
  assert.equal(await page.evaluate(() => requests.includes("update_install")), false);
  console.log("menu, completion, schedule preview, provider switch and update cancellation passed");
  await page.goto(host + "/trial.html?retired");
  await page.waitForSelector("#key:enabled", {visible:true});
  assert.match(await page.$eval("#key-note", el => el.textContent), /로그인 지원이 종료/);
  assert.equal(await page.evaluate(() => requests.includes("account_action") || requests.includes("ai_provider")), false);
  await page.goto(host + "/trial.html?first");
  await page.waitForSelector("#key:enabled", {visible:true});
  assert.deepEqual(await page.$$eval("#provider option", els => els.map(el => el.value)), ["exaone","chatgpt"]);
  await page.select("#provider", "chatgpt");
  assert.equal(await page.$eval("#save", el => el.textContent), "ChatGPT로 계속");
  await page.click("#save");
  await page.waitForSelector("#login-cancel:enabled", {visible:true});
  await page.waitForSelector('#content[aria-busy="true"] #feedback.working',{visible:true});
  assert.equal(await page.evaluate(() => requests.includes("login-chatgpt")), true);
  assert.equal(await page.evaluate(() => requests.includes("exaone_key_save")), false);
  await page.click("#login-cancel");
  await page.waitForFunction(() => document.querySelector("#feedback").textContent.includes("취소"));
  assert.equal(await page.$eval("#logout", el => el.hidden), true);
  assert.equal(await page.evaluate(() => requests.includes("account_installed")), false);
  for (const [code,word] of [["gpt_timeout","초과"],["gpt_plan","요금제"],["gpt_limit","사용 한도"]]) {
    await page.click("#save");
    await page.waitForSelector("#login-cancel:enabled", {visible:true});
    await page.waitForSelector('#content[aria-busy="true"] #feedback.working',{visible:true});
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
  console.log("browser login, cancellation, timeout and logout passed");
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
