// Run from the repository root after building hwpx-web and its assets.
// Installation and browser requirements are in ../deploy/README.md.
import assert from "node:assert/strict";
import {execFileSync} from "node:child_process";
import {mkdtempSync, rmSync, existsSync, readFileSync, writeFileSync, readdirSync} from "node:fs";
import {join, resolve} from "node:path";
import {setTimeout as delay} from "node:timers/promises";
import {fakeOpenAI, keys} from "./fake-openai.mjs";
import {startSite} from "./proxy.mjs";

const work = mkdtempSync(resolve("target/hwpx-e2e-"));
process.env.TMPDIR = work;
const cleanup = [], logs = [], errors = [];
const marker = /KEY_MARK|ACCESS_MARK|CODE_MARK/;
let browser, ai, serial = 0;

async function page(root, cache = false) {
  const context = await browser.newContext({viewport: {width: 1366, height: 850}});
  // Never let a test leak a request to a real provider or another site.
  const origins = [ai.issuer, new URL(root).origin];
  // Playwright routing disables the browser cache. In the cache test the
  // browser proxy blocks non-loopback requests before they reach the network.
  if (cache) context.on("request", request => {
    const url = new URL(request.url());
    if (url.protocol.startsWith("http") && !origins.includes(url.origin)) errors.push("external request");
  });
  else await context.route("**/*", route => {
    const url = new URL(route.request().url());
    if (url.protocol.startsWith("http") && !origins.includes(url.origin)) {
      errors.push("external request");
      return route.abort();
    }
    return route.continue();
  });
  context.on("page", p => {
    p.setDefaultTimeout(25000);
    p.on("pageerror", () => errors.push("unhandled page exception"));
    p.on("console", msg => {
      if (marker.test(msg.text())) errors.push("credential in console");
      if (msg.type() !== "error") return;
      // Intentional negative probes, plus Studio's known sandbox Worker denial.
      if (/Failed to load resource.*\b(400|401)\b|\/accounts\/guard|Worker.*(denied|blocked|sandbox)/i.test(msg.text())) return;
      errors.push("unexpected console error in " + new URL(p.url()).pathname);
    });
    p.on("response", r => {
      const path = new URL(r.url()).pathname;
      if (r.status() < 400 ||
          (r.status() === 400 && path.endsWith("/auth/key")) ||
          (r.status() === 401 && /\/(warm|chat)$/.test(path))) return;
      errors.push("unexpected HTTP " + r.status() + " " + path);
    });
  });
  const p = await context.newPage();
  await p.goto(root);
  await p.waitForSelector("#api-key:enabled");
  return p;
}

async function clean(p) {
  const safe = await p.evaluate(() =>
    !/KEY_MARK|ACCESS_MARK|CODE_MARK/.test(JSON.stringify([
      document.body.innerText, location.href, localStorage, sessionStorage,
      document.querySelector("#api-key")?.value,
    ])));
  assert(safe, "credential in browser state");
}

async function keyLogin(p, name) {
  await p.fill("#api-key", keys[name]);
  await p.click("form button");
  await p.waitForSelector("body:not([inert]) #document-format:enabled");
  await clean(p);
}

async function menu(p, action) {
  const button = p.locator('nav [data-action="' + action + '"]');
  if (!await button.isVisible()) await button.locator("xpath=ancestor::details/summary").click();
  await button.click();
}

async function frame(p) {
  const element = await p.waitForSelector(".surface:not(.staging) iframe");
  const child = await element.contentFrame();
  await child.waitForSelector(".document-page-canvas");
  return child;
}

async function open(p, path, home = false) {
  const chooser = p.waitForEvent("filechooser");
  if (home) await p.click("#home [data-action=open]");
  else await menu(p, "open");
  await (await chooser).setFiles(path);
  await p.waitForFunction(name => document.querySelector("#filename").textContent === name, path.split("/").at(-1));
  return frame(p);
}

// Read the saved HWPX itself. The second export verifies what Studio actually reopened.
async function save(p, expected, auc = false) {
  const pending = p.waitForEvent("download");
  await menu(p, "save");
  const file = join(work, "saved-" + ++serial + ".hwpx");
  await (await pending).saveAs(file);
  const sections = JSON.parse(execFileSync("python3", ["-c", `
import json, sys, zipfile, xml.etree.ElementTree as ET
with zipfile.ZipFile(sys.argv[1]) as z:
    print(json.dumps(["".join(ET.fromstring(z.read(n)).itertext())
                      for n in sorted(z.namelist())
                      if n.startswith("Contents/section") and n.endswith(".xml")]))
`, file]));
  const text = sections.join("");
  for (const item of expected) assert(text.includes(item), "missing document text: " + item);
  if (auc) {
    assert(sections[0].includes("결재일자") && sections[0].includes(expected[0]));
    assert(sections[1].includes(expected[1]));
  }
  for (const name of ["Alpha", "Beta", "Gamma"]) {
    if (!expected[0].includes(name)) assert(!text.includes(name), "mixed documents");
  }
  await p.waitForFunction(() => document.querySelector("#feedback").innerText.includes("다운로드"));
  return file;
}

async function consent(p) {
  await p.waitForSelector("#ai-safe");
  const message = await p.innerText("#ask-text");
  assert(message.includes("OpenAI") && message.includes("회사") && message.includes("규정"));
  const label = await p.innerText("#ai-consent");
  assert(label.includes("회사 규정이 허용한 문서만") && label.includes("개인정보·인증 정보"));
  assert(await p.isDisabled("#ask-yes"));
  await p.check("#ai-safe");
  await p.click("#ask-yes");
}

async function chat(p, name, home = false) {
  if (home) await p.click("#home [data-action=ai]");
  else await menu(p, "ai");
  await p.fill("#chat-input", name + " 시설 점검계획 작성");
  await p.click("#chat-send");
  await consent(p);
  await p.waitForSelector("#turn .primary:enabled");
  assert((await p.innerText("#chat-log")).includes(name));
}

async function draft(p, manual = false) {
  const preview = manual && p.waitForEvent("console", msg => msg.text().includes("stage=live_first"));
  await p.click("#turn .primary");
  if (manual) {
    await preview;
    const visible = await p.waitForSelector(".live-front iframe");
    const f = await visible.contentFrame();
    await f.locator("#scroll-container").hover();
    await p.mouse.wheel(0, 800);
    await f.waitForFunction(() => document.querySelector("#scroll-container").scrollTop > 100);
    ai.releaseScroll();
  }
  await p.waitForSelector('#filename:has-text("● 새 문서")', {timeout: 40000});
  await p.waitForSelector("#ai[open] #chat-send:enabled");
  const note = await p.innerText("#ai-key-note + .note");
  if (!note.includes("회사 규정이 허용한 문서만") || !note.includes("개인정보·인증 정보는 입력하지 마세요")) errors.push("document policy");
  const format = await p.inputValue("#chat-format");
  assert.equal((await p.textContent("#feedback")).includes("문서번호"), format === "auc");
  await p.click("#ai [data-cancel]");
  await p.waitForSelector("#ai", {state: "hidden"});
  const editor = await frame(p);
  await delay(500);
  const top = await editor.evaluate(() => document.querySelector("#scroll-container").scrollTop);
  if (manual ? top < 100 : top > 1) errors.push("draft scroll " + format + " " + top);
}

async function roundTrip(p, name, auc = false) {
  const expected = [name + " 점검계획", name + " 현장 확인"];
  const file = await save(p, expected, auc);
  await open(p, file);
  await save(p, expected, auc);
  await clean(p);
}

async function isolated(f, top = false) {
  const result = await f.evaluate(async () => {
    let parentBlocked = false, cookieBlocked = false, siblingBlocked = false;
    try { void parent.document.body; } catch (e) { parentBlocked = e.name === "SecurityError"; }
    try { void document.cookie; } catch (e) { cookieBlocked = e.name === "SecurityError"; }
    try { await fetch("/accounts/guard"); } catch { siblingBlocked = true; }
    return {parentBlocked, cookieBlocked, siblingBlocked};
  });
  assert(result.cookieBlocked && result.siblingBlocked && (top || result.parentBlocked));
}

async function edit(p) {
  const f = await open(p, join(work, "editor.hwpx"), true);
  await f.focus('[aria-label="문서 편집 입력"]');
  await p.keyboard.press("Control+End");
  await p.keyboard.type("Edited123");
  const file = await save(p, ["Edited123"]);
  await open(p, file);
  await save(p, ["Edited123"]);
}

async function polish(p) {
  const f = await open(p, join(work, "editor.hwpx"), true);
  await isolated(f);
  await p.click("#check-open");
  await p.waitForSelector("#check-results h2");
  await p.click("#check-close");
  await f.focus('[aria-label="문서 편집 입력"]');
  await p.keyboard.press("Control+End");
  await menu(p, "polish");
  await consent(p);
  await p.waitForSelector("#compare[open]");
  assert.equal(await p.innerText("#after"), "시설을 점검합니다.");
  await p.click("#apply");
  await p.waitForFunction(() => !document.querySelector("#undo").disabled);
  await save(p, ["시설을 점검합니다."]);
  await menu(p, "undo");
  await p.waitForFunction(() => document.querySelector("#feedback").innerText.includes("되돌렸"));
  await save(p, ["시설 점검을 실시합니다."]);
}

// End the server session without navigating the editing tab. No test-only auth bypass.
async function reconnect(p, name, expected) {
  assert(await p.evaluate(async () => {
    const {csrf} = await (await fetch("./api/session")).json();
    return (await fetch("./auth/logout", {method: "POST", headers: {"X-Hwpx-Csrf": csrf}})).ok;
  }));
  await menu(p, "ai");
  await p.fill("#chat-input", name + " 점검 보고서");
  await p.click("#chat-send");
  await p.waitForSelector("#ai-key-note a");
  const popup = p.context().waitForEvent("page");
  await p.click("#ai-key-note a");
  const tab = await popup;
  if (keys[name]) {
    await tab.fill("#api-key", keys[name]);
    await tab.click("form button");
  }
  await tab.waitForSelector("text=이 탭을 닫고 돌아가세요.");
  await p.waitForSelector("#chat-send:enabled");
  await clean(tab);
  await tab.close();
  await p.bringToFront();
  await p.click("#ai [data-cancel]");
  await save(p, expected);
}

async function view(p, id) {
  return p.evaluate(async id => {
    const {csrf} = await (await fetch("./api/session")).json();
    const r = await fetch("./api/ai/drafts/" + id + "/view?after=0", {headers: {"X-Hwpx-Csrf": csrf}});
    if (!r.ok) throw Error("draft view failed");
    return (await r.json())?.rev ?? null;
  }, id);
}

async function parallel(a, b) {
  const requests = [a, b].map(p => p.waitForRequest(r => r.url().endsWith("/api/ai/draft")));
  const completed = Promise.all([draft(a), draft(b)]);
  const inspect = async () => {
    const [first, second] = (await Promise.all(requests)).map(r => r.postDataJSON().id);
    assert.notEqual(first, second);
    for (let attempt = 0; attempt < 80; attempt++) {
      const [x, y] = await Promise.all([view(a, first), view(b, second)]);
      if (x && y) {
        assert.equal(await view(b, first), null);
        assert.equal(await view(a, second), null);
        return;
      }
      await delay(100);
    }
    throw Error("missing draft previews");
  };
  await Promise.all([completed, inspect().finally(ai.release)]);
  assert(!(await a.textContent("#chat-log")).includes("Beta"));
  assert(!(await b.textContent("#chat-log")).includes("Alpha"));
}

// All requests reach Caddy from the same loopback peer. A caller-supplied
// address must not give the caller a separate key verification allowance.
async function checkClientAddress(root) {
  const origin = new URL(root).origin;
  const previous = ai.checks();
  assert(previous > 0 && previous < 20);
  // Only the initial invalid login used the failure budget.
  for (let i = 1; i <= 20; i++) {
    const r = await fetch(root + "auth/key", {
      method: "POST",
      headers: {origin, "content-type": "application/json", "X-Hwpx-Client-IP": "192.0.2." + i},
      body: JSON.stringify({provider: "openai", key: "KEY_MARK_invalid_123456789"}),
    });
    assert.equal(r.status, i === 20 ? 429 : 400);
    assert.equal((await r.json()).error, i === 20 ? "rate_limit" : "invalid_key");
  }
  assert.equal(ai.checks(), previous + 19);
}

async function keyFlow(site) {
  const {root} = site;
  const wasm = readdirSync("target/hwpx-web/studio/assets").find(n => n.startsWith("rhwp_bg-"));
  const cached = await fetch(root + "studio/assets/" + wasm);
  if (cached.headers.get("cache-control") !== "public, max-age=31536000, immutable") errors.push("WASM cache");
  await cached.body.cancel();
  const js = await fetch(root + "ui/app.js");
  const etag = js.headers.get("etag");
  if (js.headers.get("cache-control") !== "no-cache" || !etag ||
      (await fetch(root + "ui/app.js", {headers: {"If-None-Match": etag}})).status !== 304) errors.push("ETag");
  const a = await page(root);
  const b = await page(root);
  assert(!await a.isVisible("[data-oai-siwc-button]"));
  const status = await a.evaluate(async () => (await fetch("./auth/key", {
    method: "POST", headers: {"Content-Type": "application/json"},
    body: JSON.stringify({provider: "gemini", key: "disallowed-provider-test-key"}),
  })).status);
  assert.equal(status, 400);
  assert.equal(ai.checks(), 0);
  await a.fill("#api-key", "KEY_MARK_invalid_123456789");
  await a.click("form button");
  await a.waitForSelector('[role=status]:has-text("유효하지")');
  assert.equal(await a.inputValue("#api-key"), "");
  await clean(a);
  await Promise.all([keyLogin(a, "Alpha"), keyLogin(b, "Beta")]);
  await a.selectOption("#document-format", "general");
  await b.selectOption("#document-format", "auc");
  await edit(a);
  await polish(b);
  await reconnect(b, "Beta", ["시설 점검을 실시합니다."]);
  await Promise.all([chat(a, "Alpha"), chat(b, "Beta")]);
  await parallel(a, b);
  await Promise.all([roundTrip(a, "Alpha"), roundTrip(b, "Beta", true)]);
  const direct = await a.context().newPage();
  await direct.goto(root + "studio/index.html");
  await isolated(direct, true);
  await direct.close();
  await a.context().close();
  await b.context().close();
  await checkClientAddress(root);
  site.check();
  assert(ai.calls.some(c => c.kind === "draft" && c.name === "Beta" && c.auc));
  assert(ai.calls.some(c => c.kind === "draft" && c.name === "Alpha" && !c.auc));
  console.log("PASS Caddy, client IP overwrite, keys, editing, checks, polish/undo, reconnect, concurrent drafts, isolation, both HWPX formats");
}

async function gptFlow(site) {
  const p = await page(site.root, true);
  await p.click("[data-oai-siwc-button]");
  await p.waitForSelector("body:not([inert]) #document-format");
  await p.click("#home [data-action=new]");
  await frame(p);
  await chat(p, "Gamma");
  await draft(p, true);
  if (site.wasmHits() !== 1) errors.push("WASM downloads " + site.wasmHits());
  await roundTrip(p, "Gamma");
  await reconnect(p, "Gamma", ["Gamma 현장 확인"]);
  await p.context().close();
  site.check();
  assert(ai.calls.some(c => c.name === "Gamma" && c.kind === "draft"));
  console.log("PASS signed GPT login, draft, save, reopen and reconnect");
}

try {
  const stale = "target/hwpx-web/stale-test.js";
  if (!existsSync("target/hwpx-web")) execFileSync("node", ["apps/hwpx-web/build-assets.mjs"]);
  writeFileSync(stale, "");
  execFileSync("node", ["apps/hwpx-web/build-assets.mjs"]);
  if (existsSync(stale)) errors.push("stale asset");
  const guard = readFileSync(".github/workflows/ci.yml", "utf8").split("\n").find(line => line.includes("native_webfonts"));
  if (!guard?.includes("apps/hwpx-web/src")) errors.push("CI font guard");
  const {chromium} = await import("playwright-core");
  execFileSync("cargo", ["test", "--offline", "--locked", "-p", "andomi-hwpdoc", "--lib", "studio_round_trip_fixtures"],
    {env: {...process.env, ANDOMI_HWPDOC_SAMPLES: work}, stdio: "inherit"});
  ai = await fakeOpenAI(cleanup);
  browser = await chromium.launch({executablePath: process.env.CHROME,
    args: ["--proxy-server=http://127.0.0.1:1", "--proxy-bypass-list=127.0.0.1"]});
  const options = {issuer: ai.issuer, work, cleanup, logs};
  await keyFlow(await startSite({...options, caddy: true}));
  if (!Buffer.concat(logs).toString().includes("request_id=req_Alpha")) errors.push("API key request ID");
  await gptFlow(await startSite({...options, caddy: false}));
  assert.deepEqual(errors, []);
} finally {
  ai?.release();
  ai?.releaseScroll();
  await browser?.close();
  for (const stop of cleanup.reverse()) await stop();
  rmSync(work, {recursive: true, force: true});
  ai?.check();
  assert(!marker.test(Buffer.concat(logs).toString()), "credential in server logs");
}
console.log("PASS no external requests, unexpected browser errors or credential leaks");
