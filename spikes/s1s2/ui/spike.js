// S1/S2 spike page. Plain script (no bundler); Tauri API comes from withGlobalTauri.
"use strict";

const T = window.__TAURI__;
const invoke = T.core.invoke;
const listen = T.event.listen;
const $ = (id) => document.getElementById(id);

const root = $("root");
const cards = [...document.querySelectorAll(".card")];
let hotCard = null;
let lastLoggedCard = undefined;

function fmt(n) {
  return Number.isFinite(n) ? n.toFixed(1) : "-";
}

function log(tag, msg) {
  invoke("spike_log", { tag, msg }).catch(() => {});
}

function rectOf(el) {
  const r = el.getBoundingClientRect();
  return { x: r.left, y: r.top, w: r.width, h: r.height };
}

// Report panel/card rectangles (logical px) so the core keeps them clickable.
function sendRegions() {
  const expanded = root.classList.contains("expanded");
  const rects = expanded ? [rectOf($("panel")), ...cards.map(rectOf)] : [];
  invoke("spike_regions", { rects }).catch(() => {});
}

function setExpanded(on) {
  root.classList.toggle("expanded", on);
  root.classList.toggle("collapsed", !on);
  if (!on) setHot(null);
  requestAnimationFrame(() => requestAnimationFrame(sendRegions));
}

function setHot(card) {
  if (hotCard === card) return;
  if (hotCard) hotCard.classList.remove("hot");
  hotCard = card;
  if (card) card.classList.add("hot");
}

function cardAt(x, y) {
  const el = document.elementFromPoint(x, y);
  return el ? el.closest(".card") : null;
}

function showScale(scale) {
  $("scale").textContent = Number(scale).toFixed(2);
  $("dpr").textContent = window.devicePixelRatio.toFixed(2);
}

listen("spike://mode", (e) => setExpanded(!!e.payload.expanded));
listen("spike://scale", (e) => showScale(e.payload));

listen("spike://status", (e) => {
  const p = e.payload;
  $("l-pos").textContent =
    `커서: 화면(${p.screenX}, ${p.screenY})px → 창 논리(${fmt(p.x)}, ${fmt(p.y)})`;
  $("l-hit").textContent =
    `클릭 통과: ${p.passthrough ? "켜짐(아래로 통과)" : "꺼짐(이 창이 받음)"} · 캐릭터 위: ${p.onSprite ? "예" : "아니오"}`;
  showScale(p.scale);
});

listen("spike://drag", (e) => {
  const p = e.payload;
  if (p.phase === "leave") {
    setHot(null);
    $("l-phase").textContent = "드래그가 창 밖으로 나갔습니다";
    lastLoggedCard = undefined;
    return;
  }
  const card = cardAt(p.x, p.y);
  setHot(card);
  const cardName = card ? card.dataset.name : "카드 밖";
  const files = p.files ? ` · 파일 ${p.files.length}개` : "";
  $("l-phase").textContent = `드래그 ${p.phase}: ${cardName}${files}`;
  $("l-pos").textContent =
    `이벤트 논리(${fmt(p.x)}, ${fmt(p.y)}) 물리(${fmt(p.physX)}, ${fmt(p.physY)}) · 커서 논리(${fmt(p.cursorX)}, ${fmt(p.cursorY)})`;
  showScale(p.scale);

  const id = card ? card.dataset.card : null;
  if (p.phase !== "over" || id !== lastLoggedCard) {
    log("card", `${p.phase} logical=(${fmt(p.x)},${fmt(p.y)}) card=${id || "none"} dpr=${window.devicePixelRatio}`);
    lastLoggedCard = id;
  }

  if (p.phase === "drop") {
    lastLoggedCard = undefined;
    if (card) {
      card.classList.add("dropped");
      setTimeout(() => card.classList.remove("dropped"), 1500);
      $("l-phase").textContent =
        `놓음: ${cardName} 카드에 ${p.files ? p.files.length : 0}개 (${(p.files || []).slice(0, 2).join(", ")})`;
    } else {
      $("l-phase").textContent = "카드 위에 놓아 주세요 (카드 밖에 놓음)";
    }
    setHot(null);
  }
});

// Drag the character to move the window (S2).
$("pet").addEventListener("mousedown", (e) => {
  if (e.button !== 0) return;
  T.window.getCurrentWindow().startDragging().catch((err) => log("error", `startDragging: ${err}`));
});

cards.forEach((c) =>
  c.addEventListener("click", () => {
    $("l-phase").textContent = `${c.dataset.name} 카드 클릭`;
    log("card", `click card=${c.dataset.card}`);
  })
);

window.addEventListener("resize", () => requestAnimationFrame(sendRegions));

invoke("spike_info").then((info) => {
  $("ver").textContent = `v${info.version}`;
  showScale(info.scale);
  setExpanded(!!info.expanded);
  log("info", `page ready dpr=${window.devicePixelRatio} webview2=${info.webview2} log=${info.logPath}`);
});
