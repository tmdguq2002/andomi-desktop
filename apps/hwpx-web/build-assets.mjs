import {cp, mkdir, rm, readFile, readdir, writeFile} from "node:fs/promises";
import {fileURLToPath} from "node:url";
import {resolve} from "node:path";

const root = fileURLToPath(new URL("../../", import.meta.url));
const desktop = resolve(root, "spikes/s1s2");
const web = resolve(root, "apps/hwpx-web/ui");
const output = resolve(root, "target/hwpx-web");
const read = path => readFile(path, "utf8");
function replace(source, from, to, count = 1) {
  if (source.split(from).length !== count + 1) throw Error("Unexpected occurrence count: " + from);
  return source.replaceAll(from, () => to);
}

let init = await read(desktop + "/src-tauri/src/docs_helper/studio-init.js");
init = replace(init, "http://studio.localhost", "__HWPX_ORIGIN__", 2);
init = replace(init, "http://tauri.localhost", "__HWPX_ORIGIN__");
init = replace(init, "↖ 안도미", "↖ AI");
// Following can resume at the bottom. Remember explicit input separately,
// carrying it across the alternating preview frames until the final swap.
init = replace(init, "let peer, animation,", "let manualScroll = false; let peer, animation,");
init = replace(init, "following = false;", "manualScroll = true; following = false;", 3);
init = replace(init, "following,ink};", "manualScroll,following,ink};");
init = replace(init, "following = previous.following;", "manualScroll = previous.manualScroll; following = previous.following;");
init = replace(init, "locked = true;", "manualScroll = false; locked = true;");
init = replace(init, 'case "end":', `case "finish":
        if (!manualScroll) scrollBox().scrollTo({top:0,behavior:"instant"});
        // Fall through to the normal unlock sequence.
      case "end":`);
const live = replace(await read(desktop + "/ui/live-editor.js"),
  'signal(back,live+"end",1000)', 'signal(back,live+"finish",1000)');
const css = replace(await read(desktop + "/ui/docpanel.css"), "↖ 안도미", "↖ AI");

// The desktop panel also knows about other API keys. Keep only the two
// OpenAI login modes and their limits in the assembled web module.
let panelJS = await read(desktop + "/ui/docpanel.js");
// The fallback opens a new frame without a live preview.
panelJS = replace(panelJS, 'await prepareView(frame, message, start ? 6000 : 1000);',
  'await prepareView(frame, message, start ? 6000 : 1000);\n      await prepareView(frame, "andomi-live-finish", 1000);');
const providers = panelJS.match(/const provider = \{([^{}]+)\}\[status\.provider\];/);
if (!providers) throw Error("Missing panel provider labels");
const labels = providers[1].split(",");
const supported = labels.filter(label => /^(openai|chatgpt):/.test(label));
if (supported.length !== 2) throw Error("Missing OpenAI labels");
panelJS = replace(panelJS, providers[1], supported.join(","));
for (const label of labels) {
  if (supported.includes(label)) continue;
  const name = label.split(":")[0];
  if (!/^[a-z]+$/.test(name)) throw Error("Unexpected provider name");
  const limits = panelJS.matchAll(new RegExp(`^  (${name}_\\w*limit): .*,$`, "gm"));
  for (const [line, code] of limits) {
    panelJS = replace(panelJS, line + "\n", "");
    panelJS = panelJS.replaceAll(`,"${code}"`, "").replaceAll(`"${code}",`, "");
  }
  if (panelJS.toLowerCase().includes(name)) throw Error("Unfiltered desktop provider");
}

// Adapt the shared consent checkbox only in the web output.
const panel = await read(desktop + "/ui/docpanel.html");
const dialogs = panel.match(/<dialog id="compare">[\s\S]*?<dialog id="ask"[^>]*>[\s\S]*?<\/dialog>/);
if (!dialogs) throw Error("Missing panel dialogs");
const webDialogs = replace(dialogs[0], "개인정보·내부 문서·인증 정보가 포함되지 않았음을 확인합니다.",
  "회사 규정이 허용한 문서만 사용하며 개인정보·인증 정보가 없음을 확인합니다.");
const app = replace(await read(web + "/app.html"), "<!-- shared dialogs -->", webDialogs);

await rm(output, {recursive:true, force:true});
await mkdir(output + "/ui", {recursive:true});
await writeFile(output + "/ui/docpanel.js", panelJS);
await writeFile(output + "/ui/live-editor.js", live);
for (const name of ["studio-host.js", "progress.css", "editor"]) {
  await cp(desktop + "/ui/" + name, output + "/ui/" + name, {recursive:true});
}
await cp(desktop + "/ui/studio", output + "/studio", {recursive:true});
// The embedded Studio also ships unused provider and billing translations.
// Strip them only from the web copy, leaving the installed bundle intact.
const assets = output + "/studio/assets";
for (const file of await readdir(assets)) {
  if (!/^index-[\w-]+\.js$/.test(file)) continue;
  const source = await read(assets + "/" + file);
  const translations = /"ai\.(?:provider|error\.billing)\.(?!openai")[a-z]+":`[^`]*`,/g;
  await writeFile(assets + "/" + file, source.replace(translations, ""));
}
await writeFile(output + "/studio/studio-init.js", init);
const wasm = (await readdir(assets)).filter(name => /^rhwp_bg-[\w-]{8}\.wasm$/.test(name));
if (wasm.length !== 1) throw Error("Expected one rhwp WASM asset");
for (const [name, dir] of [["app.js", "ui"], ["web-init.js", "studio"]]) {
  const source = replace(await read(web + "/" + name), "__RHWP_WASM__", wasm[0]);
  await writeFile(output + "/" + dir + "/" + name, source);
}
await writeFile(output + "/ui/docpanel.css", css);
await writeFile(output + "/app.html", app);
await cp(web + "/login.html", output + "/login.html");
for (const name of ["app.css", "host.js", "login.js"]) {
  await cp(web + "/" + name, output + "/ui/" + name);
}
