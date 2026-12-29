import { existsSync, appendFileSync, mkdirSync, writeFileSync, readFileSync as read } from "node:fs";
import { createServer } from "node:http";
import assert from "node:assert/strict";
import { fileURLToPath, pathToFileURL } from "node:url";
const { default: puppeteer } = await import(
  process.env.PUPPETEER ? pathToFileURL(process.env.PUPPETEER).href : "puppeteer-core"
);
const part = process.argv.includes("--part") ? process.argv[process.argv.indexOf("--part")+1] : "all";
assert(["live","rest","all"].includes(part));
// Transport the large Studio binaries over loopback. Base64 CDP replies
// for two concurrent editors can exhaust Studio's handshake deadline.
const binaries = new Map();
const server = createServer((req,res) => {
  const bytes = binaries.get(req.url);
  if (!bytes) return res.writeHead(404).end();
  res.writeHead(200, {"Content-Type":"application/wasm"}).end(bytes);
});
await new Promise(resolve => server.listen(0,"127.0.0.1",resolve));
server.unref();
const browser = await puppeteer.launch({
  executablePath: process.env.CHROME,
  ignoreDefaultArgs: ["--hide-scrollbars"],
  args: [`--host-resolver-rules=MAP studio.localhost 127.0.0.1:${server.address().port}`,
    ...(process.env.NO_SANDBOX ? ["--no-sandbox"] : [])],
});
const ui = fileURLToPath(new URL("../ui/", import.meta.url));
const host = "http://tauri.localhost",
  studio = "http://studio.localhost";
const external = [],
  errors = [],
  consoleLog = [];
async function dump(error) {
  const dir = process.env.STUDIO_DUMP;
  if (!dir) return;
  mkdirSync(dir,{recursive:true});
  const save = (name,data) => writeFileSync(dir+"/"+name,data);
  const limit = work => Promise.race([work,new Promise((_,no) => setTimeout(no,5000,Error("dump timeout")))]);
  save("error.txt",String(error?.stack ?? error));
  save("console.txt",consoleLog.join("\n"));
  save("errors.json",JSON.stringify({errors,external},null,2));
  for (const [i,p] of (await browser.pages()).entries()) {
    await limit(p.screenshot({path:`${dir}/page-${i}.png`})).catch(e => save(`page-${i}-shot-error.txt`,String(e)));
    for (const [j,f] of p.frames().entries()) {
      const state = await limit(f.evaluate(() => {
        const s = typeof liveSession === "function" ? liveSession() : null;
        return {
          url:location.href, hidden:document.hidden, active:document.activeElement?.id,
          viewport:[innerWidth,innerHeight,devicePixelRatio],
          reducedMotion:matchMedia("(prefers-reduced-motion: reduce)").matches,
          motionChecked:document.querySelector("#chat-motion")?.checked,
          motion:s?.motion?.(),
          live:s && Object.fromEntries(["id","ready","first","stopped","rendering","resized","latest","after"].map(k => [k,s[k] instanceof Promise ? "pending" : s[k]])),
          idlePens:document.querySelectorAll(".andomi-idle").length,
          calls:window.__docStub?.calls.map(c => c.cmd),
          html:document.documentElement.outerHTML,
        };
      })).catch(e => ({url:f.url(),error:String(e)}));
      const {html,...rest} = state;
      save(`page-${i}-frame-${j}.json`,JSON.stringify(rest,null,2));
      if (html) save(`page-${i}-frame-${j}.html`,html);
    }
  }
}
try {
  const page = await browser.newPage();
  if (process.env.STUDIO_CPU) await page.emulateCPUThrottling(Number(process.env.STUDIO_CPU));
  page.setDefaultTimeout(15000);
  const shot = async (name) => {
    if (process.env.STUDIO_SHOTS) await page.screenshot({ path: process.env.STUDIO_SHOTS + "/" + name + ".png" });
  };
  await page.setViewport({ width: 960, height: 600 });
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => {
    consoleLog.push(`${new Date().toISOString()} ${m.type()} ${m.text().slice(0,500)}`);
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
      if (child && /^\/assets\/[\w-]+\.wasm$/.test(pathname)) {
        if (!binaries.has(pathname)) binaries.set(pathname,read(ui+"studio"+pathname));
        return r.continue();
      }
      const body =
        pathname === "/"
          ? Buffer.from("<!doctype html><body></body>")
          : read(ui + (child ? "studio" : "") + decodeURIComponent(pathname));
      // Observe the application's promises in the test server only. A stub
      // reply may still be awaiting editor state or cancellation handling.
      let response = body;
      if (pathname === "/live-editor.js") response += "\nwindow.liveSession = () => session;";
      if (pathname === "/docpanel.js") response += `
        const check = autoCheck, request = requestAI;
        autoCheck = (...args) => window.lastCheck = check(...args);
        requestAI = (...args) => window.lastAI = request(...args);
      `;
      await r.respond({
        body: response,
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
      // Freeze only the writing animation for pixel sampling. Keep Chromium
      // painting, and run the original draw and watchdog on the same clock.
      const now = performance.now.bind(performance);
      const raf = window.requestAnimationFrame.bind(window);
      const timeout = window.setTimeout.bind(window);
      let paused, skipped = 0, draw, watchdog;
      performance.now = () => (paused ?? now()) - skipped;
      window.requestAnimationFrame = callback => {
        if (paused == null || callback.name !== "draw") return raf(callback);
        draw = callback;
      };
      window.setTimeout = (callback, ms, ...args) => {
        if (!window.sampleWriting || callback.name !== "stop" || !document.querySelector(".andomi-writing"))
          return timeout(callback, ms, ...args);
        paused = now();
        watchdog = {callback, ms};
      };
      window.sampleInk = delta => {
        if (!draw || paused == null) throw Error("writing is not paused");
        skipped -= delta;
        watchdog.ms -= delta;
        const next = draw;
        draw = null;
        next();
      };
      window.resumeInk = () => {
        skipped += now() - paused;
        paused = null;
        window.sampleWriting = false;
        timeout(watchdog.callback, watchdog.ms);
        raf(draw);
        draw = null;
      };
      let watching = false;
      addEventListener("wheel", e => { if (e.ctrlKey) window.wheelSeen = true; }, true);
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
        if (["andomi-live-idle","andomi-live-play","andomi-live-play-final","andomi-live-still"].includes(e.data)) {
          watching = true;
          checkPage();
        }
        if (e.data === "andomi-live-settle") window.settling = true;
        if (e.data === "andomi-live-still") window.settling = false;
        if (["andomi-live-settle","andomi-live-end"].includes(e.data)) watching = false;
      });
      new MutationObserver(() => {
        const applied = document.querySelector(".andomi-applied span");
        if (applied?.getClientRects().length && getComputedStyle(applied).visibility === "visible")
          window.appliedLabel = applied.textContent;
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
      if (e.data === "andomi-refit-width") {
        const port = e.ports[0];
        const post = port.postMessage.bind(port);
        port.postMessage = ok => { window.fitDone = ok; post(ok); };
      }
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
  async function checkCarets(child, pens, frames = 3) {
    await child.waitForSelector(".andomi-writing span");
    // Read composited Chromium frames, independently of Studio's metrics.
    // Each purple caret should have newly revealed ink on its left.
    const gaps = [];
    for (let n = 0; n < frames; n++) {
      if (n) await child.evaluate(() => {
        const pens = [...document.querySelectorAll(".andomi-writing span")];
        const positions = pens.map(p => p.style.cssText);
        do { sampleInk(60); }
        while (pens.some((p,i) => p.style.cssText === positions[i]));
      });
      const name = n === 0 ? "start" : n === frames-1 ? "middle" : null;
      const path = name && process.env.STUDIO_SHOTS
        ? process.env.STUDIO_SHOTS + (pens === 1 ? "/writing-" : "/parallel-") + name + ".png"
        : undefined;
      // An out-of-process iframe can still show the previous raster after
      // draw returns. Compare only once the new pen positions are painted.
      const deadline = AbortSignal.timeout(page.getDefaultTimeout());
      let frameGaps;
      do {
        deadline.throwIfAborted();
        const png = await page.screenshot({encoding:"base64", path});
        frameGaps = await page.evaluate(async png => {
          const img = new Image();
          img.src = "data:image/png;base64," + png;
          await img.decode();
          const canvas = document.createElement("canvas");
          const w = canvas.width = img.width, h = canvas.height = img.height;
          const ctx = canvas.getContext("2d");
          ctx.drawImage(img,0,0);
          const data = ctx.getImageData(0,0,w,h).data;
          const prev = window.lastWritingFrame;

          const purple = i => data[i] === 117 && data[i+1] === 51 && data[i+2] === 235;
          const gaps = [], positions = [];
          for (let i=0; i<data.length; i+=4) {
            if (!purple(i) || purple(i-4) || purple(i-4*w) || !purple(i+4*w)) continue;
            positions.push(i);
            if (!prev) continue;
            let gap = Infinity;
            for (let row=i; purple(row); row+=4*w) {
              for (let dx=1; dx<=12; dx++) {
                const j=row-4*dx;
                if (Math.abs(prev[j]-data[j])>60 && !(prev[j]===117 && prev[j+1]===51 && prev[j+2]===235)) gap=Math.min(gap,dx-1);
              }
            }
            gaps.push(Number.isFinite(gap) ? gap : null);
          }
          if (!positions.length || positions.join() === window.lastPens) return null;
          window.lastPens = positions.join();
          window.lastWritingFrame = data;
          return gaps;
        }, png);
      } while (frameGaps === null);
      if (n) assert(frameGaps.length >= pens, `frame ${n}, caret gaps: ${JSON.stringify(frameGaps)}`);
      gaps.push(...frameGaps);
    }
    await child.evaluate(() => resumeInk());
    console.log("writing caret gaps in CSS pixels", gaps);
    await page.evaluate(() => { delete window.lastWritingFrame; delete window.lastPens; });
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
      await frame.waitForSelector(".document-page-canvas[data-rhwp-rendered-zoom]", {visible:true});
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
    await frame.waitForFunction(() => window.startedWriting != null);
    await frame.waitForFunction(() => window.motionMs > 0);
    assert(await frame.evaluate(() => motionMs <= 2000),"U9 short");
    // Replay on the same raster to compare composited pixels while scrolling.
    async function replayWriting() {
      await frame.evaluate(() => { window.sampleWriting = true; });
      await page.evaluate(() => {
        const {port2} = new MessageChannel();
        document.querySelector("iframe").contentWindow.postMessage("andomi-writing","http://studio.localhost",[port2]);
      });
      await frame.waitForSelector(".andomi-writing span",{visible:true});
    }
    // Stamp the iframe outside the measured rectangle. A screenshot can
    // otherwise contain a previous (or empty) surface after a scroll.
    const origin = await page.$eval("iframe", el => {
      const r = el.getBoundingClientRect();
      return [r.left+el.clientLeft+4, r.top+el.clientTop+4];
    });
    async function ink(red) {
      await frame.evaluate(red => {
        const stamp = window.stamp ??= document.body.appendChild(document.createElement("div"));
        stamp.style.cssText = "position:fixed;left:0;top:0;width:8px;height:8px;z-index:2147483647;" +
          "pointer-events:none;background:rgb("+red+",240,200)";
      },red);
      const deadline = AbortSignal.timeout(page.getDefaultTimeout());
      for (;;) {
        deadline.throwIfAborted();
        const png = await page.screenshot({encoding:"base64",captureBeyondViewport:false});
        const result = await page.evaluate(async (png,[x,y],red) => {
          const img = new Image();
          img.src = "data:image/png;base64,"+png;
          await img.decode();
          const canvas = document.createElement("canvas");
          canvas.width = img.width;
          canvas.height = img.height;
          const ctx = canvas.getContext("2d");
          ctx.drawImage(img,0,0);
          const stamp = ctx.getImageData(x,y,1,1).data;
          if (stamp[0] !== red || stamp[1] !== 240 || stamp[2] !== 200) return null;
          const pixels = ctx.getImageData(100,180,740,660).data;
          let ink = 0, purple = 0;
          for (let i=0; i<pixels.length; i+=4) {
            if (pixels[i] < 160 && pixels[i+1] < 160 && pixels[i+2] < 160) ink++;
            if (pixels[i] === 117 && pixels[i+1] === 51 && pixels[i+2] === 235) purple++;
          }
          return {ink,purple};
        },png,origin,red);
        if (result) return result;
      }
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
      window.scrollInk = top => {
        box.scrollTop = top;
        offsetErrors.push(Math.abs(offset()-initial));
        sampleInk(200);
      };
    });
    const early = await ink(50);
    await frame.evaluate(() => addEventListener("wheel", () => { window.scrolled = true; }, {capture:true,once:true}));
    await page.mouse.wheel({deltaY:30});
    await frame.waitForFunction(() => window.scrolled);
    await frame.evaluate(() => { scrollInk(65); scrollInk(20); });
    const later = await ink(100);
    await frame.evaluate(() => resumeInk());
    assert(early.purple && later.purple && later.ink > early.ink,"U8 "+JSON.stringify({early,later}));
    await frame.waitForFunction(() => window.motionMs > 0);
    const offsets = await frame.evaluate(() => offsetErrors);
    assert(offsets.length >= 2 && offsets.every(d => d <= 1),"U8 offsets "+offsets);
    assert(await frame.evaluate(() => motionMs <= 2000),"U9 scrolling");
    const final = await ink(150);
    await frame.evaluate(() => stamp.remove());
    assert(!final.purple && final.ink >= later.ink,"U9 pixels "+JSON.stringify(final));
    await replayWriting();
    await checkCarets(frame,4);
    await frame.waitForFunction(() => window.motionMs > 0);
    await replayWriting();
    await frame.focus('[aria-label="문서 편집 입력"]');
    const beforeEdit = await page.evaluate(async () => (await editor.getDocumentState()).changeSeq);
    await page.keyboard.type("x");
    assert.equal(await frame.$(".andomi-writing"),null);
    await frame.evaluate(() => resumeInk());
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
        await frame.waitForSelector(".document-page-canvas[data-rhwp-rendered-zoom]", {visible:true});
        await page.screenshot({path: process.env.STUDIO_SHOTS + "/" + kind + ".png", fullPage: true});
      }
    }
    await page.evaluateOnNewDocument(read(ui + "../dev/docpanel-stub.js", "utf8"));
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"reduce"}]);
    await page.goto(host + "/docpanel.html");
    assert.equal(await page.$eval("#chat-motion", el => el.checked), false);
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"no-preference"}]);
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
      await page.waitForFunction(button => {
        const r = button.getBoundingClientRect();
        return button.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2));
      }, {}, item);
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
    await page.evaluate(() => window.lastCheck);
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
    await page.evaluate(() => {
      __docStub.holdSend = new Promise(resolve => { window.resumeSend = resolve; });
    });
    await menu("polishAll");
    await click("#ask-yes");
    await page.waitForFunction(() => __docStub.sent === 3);
    await click("#ai-abort");
    await page.evaluate(() => resumeSend());
    await page.evaluate(() => window.lastAI);
    assert.equal(await page.evaluate(() => __docStub.sent), 3);
    assert.equal(await page.$eval("#compare", el => el.open), false);
    console.log("whole document review, adjacent changes, undo and cancel passed");
    await page.reload();
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"no-preference"}]);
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
    await applied.waitForFunction(() => !!window.appliedLabel);
    assert.equal(await applied.evaluate(() => appliedLabel.includes("안도미")), true);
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
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"no-preference"}]);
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
        if (__docStub.holdPartial && this._iframe.dataset.final === "false" &&
            this._iframe.closest(".live-back") && document.querySelector(".live-front")) {
          __docStub.holdPartial = false;
          window.partialSession = liveSession();
          releaseResult();
          return result.then(() => window.partialReply);
        }
        if (window.partialSession && this._iframe.dataset.final === "true")
          window.finalDuringPartial = !!partialSession.running;
        return result;
      };
    });
    const flows = Object.fromEntries(["gongmun","report","report_b","yoji","fast","retry","revise","long"].map(name =>
      [name,JSON.parse(read(samples + "/flow-" + name + ".json"))]));
    async function warmed() {
      await page.waitForFunction(() => !!liveSession());
      assert.equal(await page.evaluate(() => liveSession().ready), true);
    }
    const setup = async flow => page.evaluate(flow => {
      __docStub.flow = flow;
      __docStub.setDelay(0,0);
    },flow);
    await page.evaluate(data => { __docStub.warm = data; },flows.report.draft.views[0].data);
    const draftCount = () => page.evaluate(() => __docStub.calls.filter(c => c.cmd === "docs_draft").length);
    const sendText = async value => {
      // Background Studio loads restore their caret. Let any in-flight warmup
      // settle before sending keyboard input, including the failed warmup case.
      await page.evaluate(() => liveSession()?.ready);
      await visible("#chat-input:enabled");
      await page.focus("#chat-input");
      await page.keyboard.sendCharacter(value);
      assert.equal(await page.$eval("#chat-input",el => el.value),value);
      await page.keyboard.press("Enter");
    };
    const hit = selector => page.$eval(selector, el => {
      const r = el.getBoundingClientRect();
      return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2) === el;
    });
    async function chatTurns(flow) {
      const before = await draftCount();
      // The streaming probe uses paced deltas. Replay other turns immediately.
      const turns = flow.turns.map(t => ({...t,events:t.events.map(({event}) => ({event,after:0}))}));
      await setup({...flow,turns});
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
    const summary = async flow => {
      await chatTurns(flow);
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
    await warmed();
    await page.evaluate(() => resumeChat());
    await visible("#answer-0");
    await page.waitForSelector("[role=listbox]:focus");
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
    await page.waitForSelector("[role=listbox]:focus");
    await page.keyboard.press("e");
    await page.waitForSelector("#chat-input:focus");
    await page.keyboard.press("a");
    await page.$eval("#chat-input",el => el.dispatchEvent(new KeyboardEvent("keydown",
      {key:"Enter",isComposing:true,bubbles:true})));
    assert.equal(await page.$eval("#chat-input",el => el.value),"a");
    await page.evaluate(() => { __docStub.failNext.docs_chat = "auc_privacy"; });
    await click("#chat-send");
    await page.evaluate(() => window.lastAI);
    await page.waitForSelector("#chat-input:focus");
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
    // Keep the second request outstanding through the partial deadline.
    await summary(delayed);
    await click("#turn .primary");
    await click("#ask-no");
    assert.equal(await draftCount(),0);
    // Explicit choices must work even when the OS requests reduced motion.
    await page.emulateMediaFeatures([{name:"prefers-reduced-motion", value:"reduce"}]);
    await toggleMotion(true);
    await warmed();
    await page.evaluate(() => {
      __docStub.holdDraft = new Promise(resolve => { window.resumeDraft = resolve; });
      __docStub.holdView = new Promise(resolve => { window.resumeView = resolve; });
      __docStub.holdResult = new Promise(resolve => { window.releaseResult = resolve; });
      const events = __docStub.flow.draft.events;
      events.find(e => e.event.rev === 2).hold = new Promise(resolve => { window.nextView = resolve; });
      events.find(e => e.event.stage === "rendering").hold = __docStub.holdResult;
    });
    await confirm();
    const front = async () => (await visible(".live-front iframe")).contentFrame();
    await page.waitForFunction(() => liveSession()?.id);
    await warmed();
    const idle = await front();
    await idle.waitForSelector(".andomi-idle");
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
    await idle.waitForFunction(() => window.wheelSeen);
    assert.equal(await idle.$eval("#sb-zoom-val",el => el.textContent),zoom);
    await page.focus("#chat-input");
    await page.evaluate(() => resumeDraft());
    await page.waitForFunction(() => liveSession()?.first === false && !liveSession().running);
    await page.evaluate(() => nextView());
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
    await page.waitForFunction(() => liveSession()?.stopped && !liveSession().running);
    await page.evaluate(() => { releaseResult(); __docStub.holdResult = null; });
    const completed = await complete(null,true);
    assert.equal(completed,idle,"slow view discarded the warm pair");
    await page.evaluate(() => { resumeView(); __docStub.holdView = null; });
    assert(await completed.$("#sb-message"),"restore Studio status after background loading");
    assert.equal(await completed.$(".andomi-idle"),null);
    assert.equal(await page.$$eval(".surface",els => els.length),1);
    await setup(flows.revise);
    await page.evaluate(() => {
      __docStub.holdDraft = new Promise(resolve => { window.resumeDraft = resolve; });
    });
    await sendText(flows.revise.draft.text);
    await page.waitForFunction(() => __docStub.calls.filter(c => c.cmd === "docs_draft").length >= 2);
    await warmed();
    assert.equal(await page.$("#draft-sheet"),null);
    await visible(".surface:not(.staging) iframe");
    const beforeRevision = await geometry(completed);
    await page.evaluate(() => resumeDraft());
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
    await summary(overlap);
    await page.evaluate(() => {
      __docStub.holdPartial = true;
      __docStub.holdResult = new Promise(resolve => { window.releaseResult = resolve; });
      window.partialReply = new Promise(resolve => { window.releasePartial = resolve; });
    });
    await confirm();
    await complete(1,true);
    assert(await page.evaluate(() => window.finalDuringPartial === true),"final waited for an obsolete partial load");
    await page.evaluate(() => {
      releasePartial();
      __docStub.holdResult = window.partialSession = null;
    });
    await click("#ai-reset");
    const silent = structuredClone(flows.report_b);
    for (const item of [...silent.turns,silent.draft]) item.events = [];
    await summary(silent);
    await page.setViewport({width:960,height:950});
    await warmed();
    for (const slot of await page.$$(".live-back iframe"))
      await (await slot.contentFrame()).evaluate(() => { window.sampleWriting = true; });
    await confirm();
    const writing = await complete(2,true);
    await checkCarets(writing,4,2);
    await writing.waitForFunction(() => window.motionMs > 0);
    assert(await writing.evaluate(() => motionMs <= 2000),"U9 report");
    const checkClosed = async (frame, expected) => {
      await frame.evaluate(() => { window.fitDone = null; });
      await (await visible("#ai [data-cancel]")).press("Enter");
      await page.waitForSelector("#ai[open]", {hidden:true});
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
    await page.evaluate(() => window.lastCheck);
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
      const direct = flow.turns.at(-1).result.next === "write";
      if (direct) await chatTurns(flow);
      else await summary(flow);
      if (name !== "retry") {
        await warmed();
        await page.evaluate(paced => {
          __docStub.holdDraft = new Promise(resolve => { window.resumeDraft = resolve; });
          if (!paced) return;
          __docStub.holdResult = new Promise(resolve => { window.releaseResult = resolve; });
          const events = __docStub.flow.draft.events;
          for (const item of events) item.after = 0;
          events.find(e => e.event.rev === 2).hold = new Promise(resolve => { window.nextView = resolve; });
          events.find(e => e.event.stage === "rendering").hold = new Promise(resolve => { window.render = resolve; });
        },paced);
      }
      if (direct) await click("#ask-yes");
      else await confirm();
      if (name === "retry") {
        await complete(1);
        await page.evaluate(data => { __docStub.warm = data; },flows.report.draft.views[0].data);
        continue;
      }
      const blank = await front();
      assert.equal(await blank.$(".andomi-idle"),null);
      await page.evaluate(() => resumeDraft());
      if (name === "fast") await complete(1);
      else {
        await page.waitForFunction(() => liveSession()?.first === false && !liveSession().running);
        await page.evaluate(() => nextView());
        const last = flow.draft.events.filter(e => e.event.kind === "rev").at(-1).event.rev;
        await page.waitForFunction(last => liveSession()?.after === last && !liveSession().running, {}, last);
        await page.evaluate(() => render());
        if (name === "long") {
          await page.mouse.move(450,280);
          for (let i = 0; i < 6; i++) {
            const current = await front();
            const top = (await geometry(current))[4];
            await page.mouse.wheel({deltaY:45});
            await current.waitForFunction(top => document.querySelector("#scroll-container").scrollTop > top, {}, top);
          }
        }
        await page.waitForFunction(() => document.querySelector("#ai-progress").textContent.includes("한글 문서로 만드는 중"));
        const prior = await front();
        if (name === "long") {
          const track = await (await prior.$("#scroll-container")).boundingBox();
          const fraction = await prior.$eval("#scroll-container",box =>
            (box.scrollTop + box.clientHeight/2) / box.scrollHeight);
          const x = track.x+track.width-6, y = track.y+track.height*fraction;
          await page.mouse.move(x,y);
          await prior.evaluate(() => addEventListener("pointerdown", () => { window.dragStarted = true; }, {capture:true,once:true}));
          const dragTop = (await geometry(prior))[4];
          await page.mouse.down();
          await page.mouse.move(x,y+10,{steps:4});
          // Native scrollbar movement reaches the renderer after pointerdown.
          // Sample the held drag only once the viewport has actually moved and settled.
          await prior.waitForFunction(start => {
            const top = document.querySelector("#scroll-container").scrollTop;
            const stable = top === window.lastDragTop;
            window.lastDragTop = top;
            return window.dragStarted && top > start && stable;
          }, {}, dragTop);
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
          await prior.waitForFunction(() => window.settling);
          assert(await front() === prior,"drag defers the final swap");
          await page.mouse.up();
        }
        const done = await complete(name === "long" ? null : name === "yoji" ? 1 : 2);
        assert.deepEqual(await geometry(done),before);
        assert(views > 1);
        assert(Buffer.from(pixels).equals(Buffer.from(await captureBody(done))),
          name+" changed previously painted pixels");
      }
    }
    await click("#ai-reset");
    assert.equal(await page.evaluate(() => leaked),false);
    await summary(flows.yoji);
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
      await page.evaluate(() => { resumeDraft(); return window.lastAI; });
      await page.waitForSelector(".live-front,.live-back",{hidden:true});
      assert(await page.evaluate(() => previous.isConnected),outcome);
      if (outcome !== "clear") await visible("#turn .primary:enabled");
    }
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
  await page.waitForFunction(() => !document.body.inert);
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
  await page.waitForFunction(() => requests.lastIndexOf("reminder_status") > requests.indexOf("reminder_test") && requests.includes("reminder_test"));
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
  await dump(e).catch(x => console.log("dump failed",x));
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
  server.close();
  await browser.close();
}
