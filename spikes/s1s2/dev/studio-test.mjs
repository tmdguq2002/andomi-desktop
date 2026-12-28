import { existsSync, appendFileSync, readFileSync as read } from "node:fs";
import assert from "node:assert/strict";
import { fileURLToPath, pathToFileURL } from "node:url";
const { default: puppeteer } = await import(
  process.env.PUPPETEER ? pathToFileURL(process.env.PUPPETEER).href : "puppeteer-core"
);
const part = process.argv.includes("--part") ? process.argv[process.argv.indexOf("--part")+1] : "all";
assert(["live","rest","all"].includes(part));
const browser = await puppeteer.launch({
  executablePath: process.env.CHROME,
  ignoreDefaultArgs: ["--hide-scrollbars"],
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
    if (/^stage=(studio_ready|studio|motion|live_\w+) ms=\d+$/.test(m.text())) console.log(m.text());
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
    if (self !== top) {
      // Inspect the renderer in its own origin. No pixels cross the IPC boundary.
      let watching = false;
      function checkPage() {
        if (!watching) return;
        const box = document.querySelector("#scroll-container").getBoundingClientRect();
        const center = box.top+box.height/2;
        const ink = [...document.querySelectorAll(".document-page-canvas")].some(canvas => {
          const rect = canvas.getBoundingClientRect();
          return canvas.width && canvas.dataset.rhwpRenderedZoom && rect.top < center+20 && rect.bottom > center-20;
        });
        if (!ink) throw Error("blank live frame");
        requestAnimationFrame(checkPage);
      }
      addEventListener("message", e => {
        if (e.source !== parent) return;
        if (["andomi-live-idle","andomi-live-play","andomi-live-still"].includes(e.data)) {
          watching = true;
          checkPage();
        }
        if (["andomi-live-settle","andomi-live-end"].includes(e.data)) watching = false;
      });
      new MutationObserver(() => {
        const mask = document.querySelector(".andomi-writing");
        if (mask && (!window.startedWriting || window.motionMs)) {
          window.startedWriting = performance.now();
          window.motionMs = 0;
        }
        if (!mask && window.startedWriting && !window.motionMs) window.motionMs = performance.now()-startedWriting;
      }).observe(document,{childList:true,subtree:true});
    }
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
  async function checkCarets(pens, frames = 3) {
    // Read composited Chromium frames, independently of Studio's metrics.
    // Each purple caret should have newly revealed ink on its left.
    const gaps = [];
    for (let n = 0; n < frames; n++) {
      // Sample frames within the shortest animation.
      if (n) await new Promise(resolve => setTimeout(resolve, pens === 1 ? 95 : 60));
      const name = n === 0 ? "start" : n === frames-1 ? "middle" : null;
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
      if (n) assert(frameGaps.length >= pens, `frame ${n}, caret gaps: ${JSON.stringify(frameGaps)}`);
      gaps.push(...frameGaps);
    }
    console.log("writing caret gaps in CSS pixels", gaps);
    await page.evaluate(() => delete window.lastWritingFrame);
    assert.ok(gaps.every(g => g != null && g <= 3),
      `${pens} caret(s), gaps in CSS px by frame: ${JSON.stringify(gaps)} (null = no new ink within 12px)`);
  }
  const samples = process.env.ANDOMI_HWPDOC_SAMPLES;
  if (samples) {
    if (part !== "live") {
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
    await frame.waitForSelector(".andomi-writing",{hidden:true,timeout:2400});
    assert(await frame.evaluate(() => motionMs <= 2000),"U9 short");
    // Replay on the same raster to compare composited pixels while scrolling.
    async function replayWriting() {
      await page.evaluate(() => {
        const {port2} = new MessageChannel();
        document.querySelector("iframe").contentWindow.postMessage("andomi-writing","http://studio.localhost",[port2]);
      });
      await frame.waitForSelector(".andomi-writing",{visible:true,timeout:2400});
    }
    async function ink() {
      const png = await page.screenshot({encoding:"base64",clip:{x:100,y:180,width:740,height:660}});
      return page.evaluate(async png => {
        const img = new Image();
        img.src = "data:image/png;base64,"+png;
        await img.decode();
        const canvas = document.createElement("canvas");
        canvas.width = img.width;
        canvas.height = img.height;
        const ctx = canvas.getContext("2d");
        ctx.drawImage(img,0,0);
        const pixels = ctx.getImageData(0,0,img.width,img.height).data;
        let ink = 0, purple = 0;
        for (let i=0; i<pixels.length; i+=4) {
          if (pixels[i] < 160 && pixels[i+1] < 160 && pixels[i+2] < 160) ink++;
          if (pixels[i] === 117 && pixels[i+1] === 51 && pixels[i+2] === 235) purple++;
        }
        return {ink,purple};
      },png);
    }
    await page.mouse.move(500,500);
    await replayWriting();
    await frame.evaluate(() => {
      const box = document.querySelector("#scroll-container");
      const mask = document.querySelector(".andomi-writing");
      const page = document.querySelector(".document-page-canvas");
      const offset = () => mask.getBoundingClientRect().top-page.getBoundingClientRect().top;
      const initial = offset();
      window.offsetErrors = [];
      box.dispatchEvent(new PointerEvent("pointerdown",{bubbles:true,clientX:box.clientWidth-1}));
      const timer = setInterval(() => {
        if (!mask.isConnected) return clearInterval(timer);
        box.scrollTop = box.scrollTop > 45 ? 20 : 65;
        offsetErrors.push(Math.abs(offset()-initial));
      },200);
    });
    const early = await ink();
    await page.mouse.wheel({deltaY:30});
    await frame.waitForFunction(() => offsetErrors.length >= 2 || motionMs,{timeout:1000});
    const later = await ink();
    assert(early.purple && later.purple && later.ink > early.ink,"U8 "+JSON.stringify({early,later}));
    await frame.waitForSelector(".andomi-writing",{hidden:true,timeout:2000});
    const offsets = await frame.evaluate(() => offsetErrors);
    assert(offsets.length >= 2 && offsets.every(d => d <= 1),"U8 offsets "+offsets);
    assert(await frame.evaluate(() => motionMs <= 2000),"U9 scrolling");
    const final = await ink();
    assert(!final.purple && final.ink >= later.ink,"U9 pixels "+JSON.stringify(final));
    await replayWriting();
    await checkCarets(4);
    await frame.waitForSelector(".andomi-writing",{hidden:true,timeout:2400});
    await replayWriting();
    await frame.focus('[aria-label="문서 편집 입력"]');
    const beforeEdit = await page.evaluate(async () => (await editor.getDocumentState()).changeSeq);
    await page.keyboard.type("x");
    assert.equal(await frame.$(".andomi-writing"),null);
    assert(await page.evaluate(async n => (await editor.getDocumentState()).changeSeq > n,beforeEdit),"U10");
    await page.setViewport({width:960,height:600});
    assert.equal(await frame.$(".andomi-writing"), null);
    }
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
    if (part !== "live") {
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
    const fixtures = await page.evaluate(() => ({auc:__docStub.auc, blank:__docStub.blank, facts:__docStub.facts}));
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
    } else {
      await page.evaluate(report => Object.assign(__docStub,{report,agreed:true}),report);
      await menu("new");
      await page.waitForSelector(".surface:not(.staging) iframe");
      const blank = await (await visible(".surface iframe")).contentFrame();
      await blank.focus('[aria-label="문서 편집 입력"]');
      await page.keyboard.type("draft");
    }
    if (part !== "rest") {
    await menu("ai");
    await page.emulateMediaFeatures([]);
    // The dialog can move as chat bubbles reflow. Target the checkbox by
    // keyboard so a stale pointer coordinate cannot silently miss the toggle.
    const toggleMotion = async expected => {
      const checkbox = await visible("#chat-motion:enabled");
      await checkbox.press("Space");
      assert.equal(await checkbox.evaluate(el => el.checked), expected);
    };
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
    // Observe the bytes at the real Studio boundary, before transport takes ownership.
    await page.evaluate(async () => {
      const {RhwpEditor} = await import("/editor/index.js");
      const load = RhwpEditor.prototype.loadFile;
      RhwpEditor.prototype.loadFile = function(bytes,...args) {
        const final = atob(__docStub.flow.draft.result.data);
        this._iframe.dataset.final = String(bytes.length === final.length &&
          bytes.every((v,i) => v === final.charCodeAt(i)));
        this._iframe.testEditor = this;
        const result = load.call(this,bytes,...args);
        if (this._iframe.closest(".live-back") && __docStub.warmLoads < 3)
          return result.then(value => { __docStub.warmLoads++; return value; });
        if (__docStub.holdPartial && this._iframe.dataset.final === "false" &&
            this._iframe.closest(".live-back") && document.querySelector(".live-front")) {
          __docStub.holdPartial = false;
          window.partialStarted = performance.now();
          releaseResult();
          return result.then(() => window.partialReply);
        }
        if (window.partialStarted && this._iframe.dataset.final === "true")
          window.finalDelay = performance.now() - window.partialStarted;
        return result;
      };
    });
    const flows = Object.fromEntries(["gongmun","report","report_b","yoji","fast","retry","revise","long"].map(name =>
      [name,JSON.parse(read(samples + "/flow-" + name + ".json"))]));
    const setup = async (flow,delay = 100) => page.evaluate((flow,delay) => {
      __docStub.flow = flow;
      __docStub.setDelay(0,delay);
    },flow,delay);
    await page.evaluate(data => { __docStub.warm = data; },flows.report.draft.views[0].data);
    const draftCount = () => page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_draft").length);
    const sendText = async value => {
      await visible("#chat-input:enabled");
      await page.focus("#chat-input");
      await page.keyboard.sendCharacter(value);
      await page.keyboard.press("Enter");
    };
    const hit = selector => page.$eval(selector, el => {
      const r = el.getBoundingClientRect();
      return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2) === el;
    });
    async function chatTurns(flow,delay) {
      const before = await draftCount();
      // The streaming probe uses paced deltas. Replay other turns immediately.
      const turns = flow.turns.map(t => ({...t,events:t.events.map(({event}) => ({event,after:0}))}));
      await setup({...flow,turns},delay);
      for (const {text,result} of flow.turns) {
        const kind = ["① 요지로 해 줘","② 공문서로 해 줘","③ 보고서로 해 줘"].indexOf(text);
        if (kind >= 0) await click("#answer-"+kind);
        else if (text === "아직 미정") await click("#answer-1");
        else if (text.startsWith("더 묻지")) await click("#turn .fast:enabled");
        else await sendText(text);
        if (result.next === "write") break;
        await visible("#chat-send:enabled");
        const reply = await page.$$eval("#chat-log .reply",els => els.at(-1).textContent);
        assert.equal(reply,result.reply.replaceAll("**",""));
        if (result.card) {
          assert.equal(await page.$$eval(".question [role=option]",els => els.length),result.card.options.length);
          assert.equal(await page.$eval(".question form .letter",el => el.textContent),"E");
          assert((await page.$eval(".question header",el => el.textContent)).includes("질문 "+result.card.number));
          assert.equal(await page.$eval("#chat-input",el => el.value),"");
        }
        if (reply.includes("<b>")) {
          assert.equal(await page.$("#chat-log b"),null);
          assert.equal(await page.$eval("#chat-log strong",el => el.textContent),"작성 부서");
        }
      }
      if (flow.turns.at(-1).result.next !== "write") assert.equal(await draftCount(),before);
    }
    const summary = async (flow,delay) => {
      await chatTurns(flow,delay);
      await visible("#turn .primary:enabled");
      for (const [width,height,deviceScaleFactor] of [[960,600,1],[960,600,1.5],[1100,728,1]]) {
        await page.setViewport({width,height,deviceScaleFactor});
        assert(await hit("#turn .primary") && await hit("#chat-input"));
      }
    };
    const confirm = async () => {
      await click("#turn .primary:enabled");
      await click("#ask[open] #ask-yes");
      await visible("#ai-pending");
    };
    const complete = async (expected,writing = false) => {
      await visible("#ai[open] #chat-send:enabled");
      assert.equal(await page.$("#draft-sheet"),null);
      assert.equal(await page.$("#turn button"),null);
      assert.match(await page.$eval("#chat-log p:last-child",el => el.textContent),/한글에서 채울 칸/);
      const iframe = await visible(".surface:not(.staging) iframe");
      assert.equal(await iframe.evaluate(el => el.dataset.final),"true");
      const frame = await iframe.contentFrame();
      if (expected != null) assert.equal(await visiblePage(frame),expected);
      await checkZoom(frame);
      if (!writing) assert.equal(await frame.$(".andomi-writing"),null);
      return frame;
    };
    const probe = structuredClone(flows.report);
    await setup(probe);
    await page.evaluate(() => {
      // Keep the first delta isolated until the wrong-id and duplicate checks finish.
      __docStub.warmLoads = 0;
      __docStub.flow.turns[0].events[1].hold = new Promise(resolve => { window.resumeChat = resolve; });
      window.leaked = false;
      const log = document.querySelector("#chat-log");
      new MutationObserver(() => { window.leaked ||= log.textContent.includes("[["); })
        .observe(log,{subtree:true,childList:true,characterData:true});
    });
    await sendText(probe.turns[0].text);
    await page.waitForFunction(() => document.querySelector(".reply")?.textContent.length);
    await page.evaluate(() => {
      const {id} = __docStub.calls.findLast(c => c.cmd === "docs_chat").args;
      window.sendDelta = (key,seq) => __docStub.emit("docs://chat",{id:key,seq,kind:"text",text:"오류"});
      sendDelta("other",99);
      sendDelta(id,0);
      window.lateChat = () => sendDelta(id,99);
    });
    assert.equal(await page.$eval(".reply",p => p.textContent),probe.turns[0].events[0].event.text);
    // Both background editors and the blank page restore focus after loading.
    await page.waitForFunction(() => __docStub.warmLoads === 3);
    await page.evaluate(() => resumeChat());
    await visible("#answer-0");
    await page.evaluate(() => lateChat());
    assert.equal(await page.$eval(".reply",p => p.textContent),probe.turns[0].result.reply);
    await page.evaluate(() => { __docStub.failNext.docs_chat = "auc_privacy"; });
    await page.keyboard.press("ArrowDown");
    assert.equal(await page.$eval("[role=listbox]",el => el.getAttribute("aria-activedescendant")),"answer-1");
    await page.keyboard.press("ArrowUp");
    await page.keyboard.press("c");
    assert.equal(await page.$eval("[role=listbox]",el => el.getAttribute("aria-activedescendant")),"answer-2");
    assert.equal(await page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_chat").length),1);
    await page.keyboard.press("Enter");
    await visible("#chat-log .error");
    assert.match(await page.$eval("#chat-log .error",el => el.textContent),/이름·전화·이메일/);
    await visible(".question");
    await page.keyboard.press("e");
    await page.keyboard.press("a");
    await page.$eval("#chat-input",el => el.dispatchEvent(new KeyboardEvent("keydown",
      {key:"Enter",isComposing:true,bubbles:true})));
    assert.equal(await page.$eval("#chat-input",el => el.value),"a");
    await page.evaluate(() => { __docStub.failNext.docs_chat = "auc_privacy"; });
    await click("#chat-send");
    await visible(".question");
    assert.equal(await page.$eval("#chat-input",el => el.value),"a");
    assert.deepEqual(await page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_chat").map(c => c.args.text)),
      [probe.turns[0].text,probe.turns[1].text,"a"]);
    await click("#ai-reset");
    const chats = () => page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_chat").map(c => c.args.text));
    for (const [input, action, expected] of [
      ["담당자 홍길동 넣어줘", "#ask-no", null],
      ["담당자는 홍길동이야", "#ask-yes", "담당자는 ○○이야"],
      ["참석: 전략기획부 권민수(6급)", "#ask-yes", "참석: 전략기획부 ○○(6급)"],
      ["참석자: 홍길동, 김철수, 이영희", "#ask-yes", "참석자: ○○, ○○, ○○"],
      ["참석: 전략기획부 권민수(6급), 주차사업부 이영희(7급), 동안체육사업부 박준호(7급)",
        "#ask-yes", "참석: 전략기획부 ○○(6급), 주차사업부 ○○(7급), 동안체육사업부 ○○(7급)"],
      ["담당자 홍길동·김철수/이영희", "#ask-yes", "담당자 ○○·○○/○○"],
      ["담당자 홍길동 넣어줘", "#ask-original", "담당자 홍길동 넣어줘"],
      ["담당자 이름은 생략하고 참석 명단은 나중에", null],
      ["사업코드 010-2027-0001", null],
    ]) {
      const before = await chats();
      await page.evaluate(() => {
        __docStub.failNext.docs_chat = "auc_privacy";
        __docStub.failNext.docs_live_warm = "studio";
      });
      await sendText(input);
      if (action) {
        await visible("#ask-original");
        assert.deepEqual(await chats(), before);
        if (action === "#ask-yes") {
          const preview = await page.$eval("#ask-text", el => el.innerText);
          assert.equal(preview.split("\n\n").at(-1), expected);
        }
        await click(action);
      }
      if (expected === null) {
        assert.deepEqual(await chats(), before);
        assert.equal(await page.$eval("#chat-input", el => el.value), input);
      } else {
        await visible("#chat-log .error");
        assert.deepEqual(await chats(), [...before, expected ?? input]);
        if (input.includes("010-")) assert.match(await page.$eval("#chat-log .error", el => el.textContent), /전화번호처럼.*○○/);
      }
      await click("#ai-reset");
    }
    const wide = structuredClone(flows.report);
    wide.turns[0].events = [];
    wide.turns[0].result.card.options = Array.from({length:4},(_,i) =>
      ({label:"<b>"+i+"가".repeat(55),hint:"설명".repeat(40)}));
    await setup(wide);
    await page.setViewport({width:960,height:600,deviceScaleFactor:1.5});
    await sendText(wide.turns[0].text);
    await visible("#answer-3");
    assert.equal(await page.$(".question b"),null);
    assert((await page.$eval("#answer-0",el => el.textContent)).includes("<b>"));
    assert(await page.$eval(".question",el => el.scrollWidth <= el.clientWidth &&
      el.getBoundingClientRect().right <= innerWidth));
    await click("#ai-reset");
    const delayed = structuredClone(flows.gongmun);
    const revisions = delayed.draft.events.filter(e => e.event.kind === "rev");
    revisions[1].after = 900;
    // The second view exceeds the partial deadline after text is visible.
    // The final load must still reuse the other warm frame.
    revisions.at(-1).after = 1600;
    await page.evaluate(() => { __docStub.viewDelay = 1700; });
    await summary(delayed,500);
    await click("#turn .primary");
    await click("#ask-no");
    assert.equal(await draftCount(),0);
    await toggleMotion(true);
    await page.waitForFunction(() => __docStub.calls.findLastIndex(c => c.cmd === "docs_create") >
      __docStub.calls.findLastIndex(c => c.cmd === "docs_live_warm"));
    await new Promise(r => setTimeout(r,900));
    await page.evaluate(() => {
      __docStub.holdDraft = new Promise(resolve => { window.resumeDraft = resolve; });
    });
    await confirm();
    const front = async () => (await visible(".live-front iframe")).contentFrame();
    const idle = await front();
    assert.equal(await idle.$$eval(".andomi-idle",els => els.length),3);
    assert.equal(await page.$("#draft-sheet"),null);
    const changeSeq = () => page.$eval(".live-front iframe",async el => (await el.testEditor.getDocumentState()).changeSeq);
    const seq = await changeSeq();
    await idle.focus('[aria-label="문서 편집 입력"]');
    await page.keyboard.type("x");
    assert.equal(await changeSeq(),seq);
    const zoom = await idle.$eval("#sb-zoom-val",el => el.textContent);
    await page.mouse.move(420,240);
    await page.keyboard.down("Control");
    await page.mouse.wheel({deltaY:120});
    await page.keyboard.up("Control");
    assert.equal(await idle.$eval("#sb-zoom-val",el => el.textContent),zoom);
    await page.focus("#chat-input");
    await page.evaluate(() => resumeDraft());
    await page.waitForFunction(() => __docStub.calls.filter(c => c.cmd === "docs_draft_view").length >= 2);
    assert.equal(await page.evaluate(() => document.activeElement.id),"chat-input");
    const partial = await front();
    assert(partial !== idle,"revision swapped Studio frames");
    assert(partial.url().startsWith(studio));
    assert(await page.$eval(".live-back",el => el.inert && getComputedStyle(el).opacity === "1"));
    assert(!await page.evaluate(() => performance.getEntriesByType("resource").some(r => r.name.endsWith("draft-sheet.js"))));
    const geometry = frame => frame.evaluate(() => {
      const canvas = document.querySelector(".document-page-canvas");
      const r = canvas.getBoundingClientRect();
      const box = document.querySelector("#scroll-container");
      return [r.left,r.width,canvas.dataset.rhwpRenderedZoom,box.scrollLeft,box.scrollTop];
    });
    const completed = await complete(null,true);
    assert.equal(completed,idle,"slow view discarded the warm pair");
    await page.evaluate(() => { __docStub.viewDelay = 0; });
    assert(await completed.$("#sb-message"),"restore Studio status after background loading");
    assert.equal(await completed.$(".andomi-idle"),null);
    assert.equal(await page.$$eval(".surface",els => els.length),1);
    await setup(flows.revise,350);
    await sendText(flows.revise.draft.text);
    await page.waitForFunction(() => __docStub.calls.filter(c => c.cmd === "docs_draft").length >= 2);
    assert.equal(await page.$("#draft-sheet"),null);
    await visible(".surface:not(.staging) iframe");
    const beforeRevision = await geometry(completed);
    const revision = await complete(null,true);
    assert.deepEqual(await geometry(revision),beforeRevision);
    // An edit can move every original glyph without appending a line.
    await revision.focus('[aria-label="문서 편집 입력"]');
    await page.keyboard.type("x");
    assert.equal(await revision.$(".andomi-writing"),null);
    assert(await page.$eval(".surface iframe",async el => (await el.testEditor.getDocumentState()).dirty),
      "completed editor accepts input");
    console.log("chat, discard, live writing, event ordering and revision passed");

    await click("#ai-reset");
    // Complete the AI request during a real loadFile, withholding its reply
    // until the final file has taken over. Waiting for drain would cost 1500ms.
    const overlap = structuredClone(flows.yoji);
    overlap.draft.events = overlap.draft.events.filter(e => e.event.rev === 1);
    await summary(overlap,0);
    await page.evaluate(() => {
      __docStub.holdPartial = true;
      __docStub.holdResult = new Promise(resolve => { window.releaseResult = resolve; });
      window.partialReply = new Promise(resolve => { window.releasePartial = resolve; });
    });
    await confirm();
    await complete(1,true);
    assert(await page.evaluate(() => finalDelay < 1000),"final waited for an obsolete partial load");
    await page.evaluate(() => {
      releasePartial();
      __docStub.holdResult = window.partialStarted = null;
    });
    await click("#ai-reset");
    const silent = structuredClone(flows.report_b);
    for (const item of [...silent.turns,silent.draft]) item.events = [];
    await summary(silent);
    await page.setViewport({width:960,height:950});
    await confirm();
    const writing = await complete(2,true);
    await checkCarets(4,2);
    await writing.waitForSelector(".andomi-writing",{hidden:true,timeout:2400});
    assert(await writing.evaluate(() => motionMs <= 2000),"U9 report");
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
        return window.fitDone && canvas?.width >= 2 * (document.querySelector("#scroll-container").clientWidth - 45) &&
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
      await visible("#ai[open] #chat-send:enabled");
      assert(await page.evaluate(() => window.chatSeparatedOnOpen));
    };
    await checkClosed(writing, 2);
    await shot("writing-end");
    assert(await page.$eval("#check", el => el.hidden));
    assert.equal(await page.$eval("#check-open", el => el.textContent), "점검 " + (report.fix + report.review));
    assert((await page.$eval("#feedback", el => el.textContent)).includes("빨간 ○○ " + report.unfilled + "곳"));
    for (const [width,height] of [[1092,540],[910,440]]) {
      await page.setViewport({width,height});
      assert(await hit("#chat-input"));
      assert.equal(await page.$eval(".surface",el => el.clientHeight),height - 62 - 90);
    }
    await toggleMotion(false);
    async function captureBody(frame) {
      const rect = await (await frame.$("#scroll-container")).boundingBox();
      // Exclude scrollbars and the status bar, retain the document pixels.
      // Studio's native caret blinks independently of the writing masks.
      const caret = await frame.$(".caret");
      const original = await caret?.evaluate(el => {
        const value = el.style.visibility;
        el.style.visibility = "hidden";
        return value;
      });
      try {
        return await page.screenshot({captureBeyondViewport:false,clip:{
          x:rect.x+40,y:rect.y+10,width:rect.width-80,height:Math.min(255,rect.height-30)
        }});
      } finally {
        await caret?.evaluate((el,value) => { el.style.visibility = value; },original);
        await caret?.dispose();
      }
    }
    for (const name of ["report","report_b","yoji","retry","fast","long"]) {
      await click("#ai-reset");
      const flow = structuredClone(flows[name]);
      if (name === "retry") {
        await page.evaluate(() => { __docStub.warm = ""; });
      }
      const paced = ["long","report","report_b","yoji"].includes(name);
      if (paced) {
        await page.evaluate(() => {
          __docStub.holdResult = new Promise(resolve => { window.releaseResult = resolve; });
        });
        const revs = flow.draft.events.filter(e => e.event.kind === "rev");
        revs[1].after = 950;
        revs.at(-1).after = 900;
        flow.draft.events.find(e => e.event.stage === "rendering").after = 950;
      }
      if (flow.turns.at(-1).result.next === "write") {
        await chatTurns(flow,500);
        await click("#ask-yes");
      } else {
        await summary(flow,500);
        if (paced) {
          await page.waitForFunction(() => __docStub.calls.findLastIndex(c => c.cmd === "docs_create") >
            __docStub.calls.findLastIndex(c => c.cmd === "docs_live_warm"));
          await new Promise(r => setTimeout(r,800));
        }
        await confirm();
      }
      if (name === "retry") {
        await complete(1);
        await page.evaluate(data => { __docStub.warm = data; },flows.report.draft.views[0].data);
        continue;
      }
      const blank = await front();
      assert.equal(await blank.$(".andomi-idle"),null);
      if (name === "fast") await complete(1);
      else {
        await page.waitForFunction(() => document.querySelector(".live-front iframe")?.dataset.final === "false" &&
          __docStub.calls.findLastIndex(c => c.cmd === "docs_draft_view") > __docStub.calls.findLastIndex(c => c.cmd === "docs_draft"));
        await new Promise(r => setTimeout(r,1100));
        if (name === "long") {
          await page.mouse.move(450,280);
          for (let i = 0; i < 6; i++) {
            await page.mouse.wheel({deltaY:45});
            await new Promise(r => setTimeout(r,200));
          }
        } else await new Promise(r => setTimeout(r,1300));
        await page.waitForFunction(() => document.querySelector("#ai-progress").textContent.includes("한글 문서로 만드는 중"));
        // The last view may still be loading when rendering starts.
        await new Promise(r => setTimeout(r,1100));
        const prior = await front();
        if (name === "long") {
          const track = await (await prior.$("#scroll-container")).boundingBox();
          const fraction = await prior.$eval("#scroll-container",box =>
            (box.scrollTop + box.clientHeight/2) / box.scrollHeight);
          const x = track.x+track.width-6, y = track.y+track.height*fraction;
          await page.mouse.move(x,y);
          await page.mouse.down();
          await page.mouse.move(x,y+10,{steps:4});
          await new Promise(r => setTimeout(r,150));
        }
        const before = await geometry(prior);
        if (name === "long") assert(before[4] > 1300, "wheel scrolled into the body");
        const pixels = await captureBody(prior);
        const views = await page.evaluate(() => {
          const calls = __docStub.calls;
          return calls.slice(calls.findLastIndex(c => c.cmd === "docs_draft"))
            .filter(c => c.cmd === "docs_draft_view").length;
        });
        await page.evaluate(() => { releaseResult(); __docStub.holdResult = null; });
        if (name === "long") {
          await page.waitForFunction(() => document.querySelector(".live-back iframe")?.dataset.final === "true");
          await new Promise(r => setTimeout(r,1000));
          assert(await front() === prior,"drag defers the final swap");
          await page.mouse.up();
        }
        const done = await complete(name === "long" ? null : name === "yoji" ? 1 : 2);
        assert.deepEqual(await geometry(done),before);
        // After a >1.5s first load the last partial can still be the empty
        // template. Its newly filled body must not be compared as old ink.
        if (views > 1) assert(Buffer.from(pixels).equals(Buffer.from(await captureBody(done))),
          name+" changed previously painted pixels");
        else console.log(name,"slow first load, geometry only");
      }
    }
    await click("#ai-reset");
    assert.equal(await page.evaluate(() => leaked),false);
    await summary(flows.yoji,0);
    await page.evaluate(() => { window.previous = document.querySelector(".surface:not(.live-back) iframe"); });
    for (const outcome of ["error","cancel","clear"]) {
      await page.evaluate(outcome => {
        __docStub.draftError = outcome === "error" ? "stream_interrupted" : null;
        __docStub.holdDraft = new Promise(resolve => { window.resumeDraft = resolve; });
      },outcome);
      await confirm();
      await page.waitForFunction(() => document.querySelector("#ai-progress").textContent.includes("확인한 내용"));
      if (outcome === "cancel") await click("#ai-abort:enabled");
      if (outcome === "clear") await page.evaluate(() => __docStub.emit("docs://cleared"));
      await page.evaluate(() => resumeDraft());
      await page.waitForSelector(".live-front,.live-back",{hidden:true});
      assert(await page.evaluate(() => previous.isConnected),outcome);
      if (outcome !== "clear") await visible("#turn .primary:enabled");
    }
    await new Promise(r => setTimeout(r,450));
    assert(await page.evaluate(() => previous.isConnected));
    assert.equal(await page.$eval("#chat-log",el => el.textContent),"");
    assert.equal(await page.$("#ai[open]"),null);
    assert.equal(await page.$("#turn button"),null);
    await page.evaluate(() => __docStub.emit("docs://close"));
    await (await visible("#ask[open] #ask-yes:enabled")).press("Enter");
    await page.waitForFunction(() => __docStub.closed === 1);
    console.log("save as, blank, dirty guard, chat, lock passed");
    }
  }
  if (part !== "live") {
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
  }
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
