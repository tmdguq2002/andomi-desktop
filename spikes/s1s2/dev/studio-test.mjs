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
  const samples = process.env.ANDOMI_HWPDOC_SAMPLES;
  if (samples) {
    await page.evaluateOnNewDocument(read(ui + "../dev/docpanel-stub.js", "utf8"));
    await page.goto(host + "/docpanel.html");
    await page.evaluate((fixture) => Object.assign(window.__docStub, fixture), {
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
    await visible(".surface:not(.staging) iframe");
    const child = page.frames().find((f) => f.url().startsWith(studio));
    await child.evaluate(() => window.focus());
    await new Promise((resolve) => setTimeout(resolve, 350));
    await page.keyboard.down("Control");
    await page.keyboard.press("End");
    await page.keyboard.up("Control");
    const metrics = await page.metrics();
    const heap = "Chromium host JS heap bytes " + metrics.JSHeapUsedSize;
    console.log(heap);
    if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, heap + "\n");
    await menu("polish");
    await visible("#confirm[open]");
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
    await shot("r7compare");
    await click("#apply");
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
    const blankFrame = page.frames().find((f) => f.url().startsWith(studio));
    await blankFrame.evaluate(() => window.focus());
    await new Promise((resolve) => setTimeout(resolve, 350));
    await shot("r7blank");
    await page.mouse.click(360, 356);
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
    for (const i of [0, 1, 2]) await page.type("#ai-f-" + i, "test");
    await shot("r7form");
    await click("#ai-preview");
    await click("#confirm-send");
    await visible("#md[open]");
    await click("#md-save:enabled");
    await click("#ask-yes");
    await page.waitForFunction(() => !document.querySelector("#md").open);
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
