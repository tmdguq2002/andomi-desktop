// S1/S2 spike page. Plain script (no bundler); Tauri API comes from withGlobalTauri.
// The core decides positions and which card is hit; the page draws them.
"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const root = $("root");
const cards = [...document.querySelectorAll(".card")];

const fmt = (n) => (Number.isFinite(n) ? n.toFixed(1) : "-");

function log(tag, msg) {
  invoke("spike_log", { tag, msg }).catch(() => {});
}

function setHot(id) {
  cards.forEach((c) => c.classList.toggle("hot", c.dataset.card === id));
}

function showScale(scale) {
  $("scale").textContent = Number(scale).toFixed(2);
  $("dpr").textContent = window.devicePixelRatio.toFixed(2);
}

function moveTo(el, p) {
  el.style.left = `${p.x}px`;
  el.style.top = `${p.y}px`;
}

// offset* ignores the CSS transform of a highlighted card.
function reportLayout() {
  const box = (el, dx = 0, dy = 0) => ({
    x: el.offsetLeft + dx, y: el.offsetTop + dy, w: el.offsetWidth, h: el.offsetHeight,
  });
  const row = $("cards");
  const rects = [box($("panel")), ...cards.map((c) => box(c, row.offsetLeft, row.offsetTop))];
  invoke("spike_layout", { rects }).catch((e) => log("error", `spike_layout: ${e}`));
}

function applyLayout(l) {
  root.classList.toggle("expanded", l.expanded);
  moveTo($("pet"), l.sprite);
  showScale(l.scale);
  if (l.expanded) {
    moveTo($("menu"), l.menu);
    requestAnimationFrame(reportLayout);
  } else {
    setHot(null);
  }
}

listen("spike://mode", (e) => applyLayout(e.payload));
listen("spike://session", (e) => root.classList.toggle("session", e.payload));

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
    return;
  }
  const card = cards.find((c) => c.dataset.card === p.card);
  const name = card ? card.dataset.name : "카드 밖";
  setHot(p.card);
  $("l-phase").textContent = card ? `드래그 ${p.phase}: ${name}` : "카드 위에 놓아 주세요";
  $("l-pos").textContent =
    `드래그: 화면(${p.screenX}, ${p.screenY})px → 창 논리(${fmt(p.x)}, ${fmt(p.y)})`;
  showScale(p.scale);

  if (p.phase === "drop" || p.phase === "refused") {
    setHot(null);
    if (card) {
      card.classList.add("dropped");
      setTimeout(() => card.classList.remove("dropped"), 1500);
      $("l-phase").textContent =
        `놓음: ${name} 카드에 ${p.count}개 (${p.files.slice(0, 2).join(", ")})`;
    } else {
      $("l-phase").textContent = "카드 위에 놓아 주세요 (아무 일도 하지 않았습니다)";
    }
  }
});

// Drag the character to move the window (S2).
$("pet").addEventListener("mousedown", (e) => {
  if (e.button === 0) invoke("spike_begin_move").catch((err) => log("error", `begin_move: ${err}`));
});

cards.forEach((c) =>
  c.addEventListener("click", () => {
    $("l-phase").textContent = `${c.dataset.name} 카드 클릭`;
    log("card", `click card=${c.dataset.card}`);
  })
);

invoke("spike_info").then((info) => {
  $("ver").textContent = `v${info.version}`;
  applyLayout(info.layout);
  log("info", `page ready dpr=${window.devicePixelRatio}`);
});
