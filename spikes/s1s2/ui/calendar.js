"use strict";

// 안도미 바탕화면 달력 (CAL-01). Schedule data lives only in memory; the
// encrypted store in Rust is the source of truth and the final validator.
const $ = id => document.getElementById(id);
const invoke = (name, args) => window.__TAURI__.core.invoke(name, args);
const bytes = value => new TextEncoder().encode(value).length;
const dialog = document.querySelector("dialog");
const errors = {
  invalid_input: "제목(512바이트 이하)과 시각을 확인하세요.",
  locked: "일정이 잠겨 있어요. 말풍선의 내 일정에서 잠금을 해제하세요.",
  invalid_key: "개인 API 키가 없어 일정을 열 수 없어요. 말풍선에서 키를 등록하세요.",
  busy: "다른 작업을 처리 중이에요. 잠시 후 다시 시도하세요.",
  storage_error: "저장소에 접근할 수 없어요. 잠시 후 다시 시도하세요."
};
const WEEKDAYS = ["일요일","월요일","화요일","수요일","목요일","금요일","토요일"];
const pad = n => String(n).padStart(2, "0");
const dayKey = (y, m, d) => y + "-" + pad(m) + "-" + pad(d);

const seoulFormat = new Intl.DateTimeFormat("en-CA", {
  timeZone: "Asia/Seoul", year: "numeric", month: "2-digit", day: "2-digit",
  hour: "2-digit", minute: "2-digit", hourCycle: "h23"
});
// Seoul wall-clock parts for an instant, independent of the PC timezone.
function seoul(date) {
  const p = {};
  for (const {type, value} of seoulFormat.formatToParts(date)) p[type] = value;
  return {y: +p.year, m: +p.month, d: +p.day, key: p.year + "-" + p.month + "-" + p.day, time: p.hour + ":" + p.minute};
}

let today = seoul(new Date());
let view = {y: today.y, m: today.m};
let selected = null;           // "YYYY-MM-DD" of the open day
let items = [];                // [{id,title,day,time,startAt}] ascending
let loaded = false;
let locked = false;            // once true, no late result may repopulate
let saving = false;
let issued = 0;                // sequence of status/add requests
let applied = 0;               // highest sequence whose list was shown
let retryTimer;
let capacity = 3;              // schedule lines that fit in a date cell
let showingSave = false;

function status(text = "", reload = false) {
  showingSave = false;
  $("status").textContent = text;
  $("reload").hidden = !reload;
}
function feedback(text = "") { $("feedback").textContent = text; }
function message(error) {
  return typeof error === "string" && Object.hasOwn(errors, error)
    ? errors[error] : "요청을 처리할 수 없어요. 달력을 닫고 다시 열어 주세요.";
}

// Normalise one backend item; anything malformed is dropped.
function normalise(item) {
  if (!item || typeof item.title !== "string" || typeof item.startAt !== "string") return null;
  let day, time;
  const m = /^(\d{4}-\d\d-\d\d)T(\d\d:\d\d)(?::\d\d)?\+09:00$/.exec(item.startAt);
  if (m) [, day, time] = m;
  else {
    const at = new Date(item.startAt);
    if (Number.isNaN(at.getTime())) return null;
    ({key: day, time} = seoul(at));
  }
  return {completed: !!item.completed, id: item.id, title: item.title, day, time, startAt: item.startAt};
}

function accept(data) {
  if (!data || data.state !== "unlocked" || !Array.isArray(data.items)) {
    throw data && data.state === "locked" ? "locked" : "storage_error";
  }
  return data.items.map(normalise).filter(Boolean)
    .sort((a, b) => (a.day + a.time).localeCompare(b.day + b.time));
}

// Apply a list only if it is newer than what is shown and not locked.
function show(seq, data) {
  if (locked || seq <= applied) return false;
  const next = accept(data);
  applied = seq;
  items = next;
  loaded = true;
  render();
  return true;
}

function forget(text) {
  locked = true;
  issued++;
  clearTimeout(retryTimer);
  items = [];
  $("entries").replaceChildren();
  loaded = false;
  $("title").value = "";
  feedback();
  if (dialog.open) dialog.close();
  selected = null;
  render();
  status(text);
}

function fail(error, reload = true) {
  if (error === "locked" || error === "invalid_key") return forget(message(error));
  status(message(error), reload);
}

async function refresh(background = false) {
  if (locked) return;
  clearTimeout(retryTimer);
  const seq = ++issued;
  try {
    const data = await invoke("calendar_status");
    if (show(seq, data) && !saving && (!background || !showingSave || !items.length)) {
      status(items.length ? "" : "날짜를 눌러 일정을 추가하세요.");
    }
  } catch (error) {
    if (locked || seq !== issued) return;
    if (error === "busy") retryTimer = setTimeout(() => refresh(background), 350);
    else fail(error);
  }
}

function itemsOn(key) { return items.filter(item => item.day === key); }

function entry(item, tag = "span", cls = "entry") {
  const el = document.createElement(tag);
  if (cls) el.className = cls;
  const time = document.createElement("time");
  time.dateTime = item.startAt;
  time.textContent = item.time;
  const title = document.createElement("span");
  title.textContent = item.title;
  el.append(time, title);
  if (item.completed) title.style.textDecoration = "line-through";
  if (tag === "li") {
    const toggle = document.createElement("button");
    toggle.type = "button";
    toggle.textContent = item.completed ? "복원" : "완료";
    toggle.disabled = saving;
    toggle.onclick = async () => {
      toggle.disabled = true;
      try {
        await invoke("schedule_complete", {id:item.id, completed:!item.completed});
        await refresh(true);
      } catch (error) { fail(error); }
      finally { toggle.disabled = false; }
    };
    el.append(toggle);
  }
  el.title = item.time + " " + item.title;
  return el;
}

function measure() {
  const cell = document.querySelector(".date");
  if (!cell) return capacity;
  const style = getComputedStyle(cell);
  const stamp = cell.querySelector(".stamp");
  const free = cell.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom)
    - (stamp ? stamp.offsetHeight + 3 : 26);
  return Math.max(0, Math.floor(free / 20));
}

function fill(cell, list) {
  for (const el of cell.querySelectorAll(".entry,.more")) el.remove();
  const shown = list.length > capacity ? Math.max(0, capacity - 1) : list.length;
  for (const item of list.slice(0, shown)) cell.append(entry(item));
  if (list.length > shown) {
    const more = document.createElement("span");
    more.className = "more";
    more.textContent = "+" + (list.length - shown) + "건 더";
    cell.append(more);
  }
}

function render() {
  today = seoul(new Date());
  const {y, m} = view;
  $("month").textContent = y + "년 " + m + "월";
  const first = new Date(Date.UTC(y, m - 1, 1)).getUTCDay();
  const length = new Date(Date.UTC(y, m, 0)).getUTCDate();
  const before = new Date(Date.UTC(y, m - 1, 0)).getUTCDate();
  const weeks = Math.ceil((first + length) / 7);
  const prefix = dayKey(y, m, 1).slice(0, 8);
  const monthly = loaded ? items.filter(item => item.day.startsWith(prefix)) : [];
  $("count").textContent = loaded ? "이번 달 " + monthly.length + "건" : "";
  const rows = document.createDocumentFragment();
  for (let w = 0; w < weeks; w++) {
    const row = document.createElement("div");
    row.className = "week";
    const number = document.createElement("span");
    number.className = "number";
    number.textContent = String(w + 1);
    number.setAttribute("aria-hidden", "true");
    row.append(number);
    for (let c = 0; c < 7; c++) {
      const d = w * 7 + c - first + 1;
      if (d < 1 || d > length) {
        const out = document.createElement("span");
        out.className = "outside";
        out.textContent = String(d < 1 ? before + d : d - length);
        out.setAttribute("aria-hidden", "true");
        row.append(out);
        continue;
      }
      const key = dayKey(y, m, d);
      const list = monthly.filter(item => item.day === key);
      const cell = document.createElement("button");
      cell.type = "button";
      cell.className = "date";
      cell.dataset.day = key;
      cell.classList.toggle("weekend", c === 0 || c === 6);
      cell.classList.toggle("current", key === today.key);
      cell.classList.toggle("selected", key === selected);
      if (key === today.key) cell.setAttribute("aria-current", "date");
      cell.setAttribute("aria-label", m + "월 " + d + "일 " + WEEKDAYS[c]
        + (key === today.key ? ", 오늘" : "") + (list.length ? ", 일정 " + list.length + "건" : ""));
      const stamp = document.createElement("span");
      stamp.className = "stamp";
      stamp.textContent = String(d);
      if (key === today.key) {
        const small = document.createElement("small");
        small.textContent = "오늘";
        stamp.append(small);
      }
      cell.append(stamp);
      cell.disabled = locked;
      cell.onclick = () => open(key);
      cell._list = list;
      row.append(cell);
    }
    rows.append(row);
  }
  const focused = document.activeElement && document.activeElement.dataset && document.activeElement.dataset.day;
  $("weeks").replaceChildren(rows);
  capacity = measure();
  for (const cell of document.querySelectorAll(".date")) fill(cell, cell._list);
  if (focused && !dialog.open) {
    const again = document.querySelector('.date[data-day="' + focused + '"]');
    if (again) again.focus({preventScroll: true});
  }
  for (const id of ["prev","today","next"]) $(id).disabled = false;
  $("lock").disabled = locked;
  renderDay();
}

function renderDay() {
  if (!dialog.open || !selected) return;
  const [y, m, d] = selected.split("-").map(Number);
  const weekday = WEEKDAYS[new Date(Date.UTC(y, m - 1, d)).getUTCDay()];
  $("day").textContent = y + "년 " + m + "월 " + d + "일 " + weekday + (selected === today.key ? " · 오늘" : "");
  const list = itemsOn(selected);
  $("summary").textContent = list.length ? "이날 일정 " + list.length + "건" : "이날은 아직 일정이 없어요.";
  $("entries").replaceChildren(...list.map(item => entry(item, "li", "")));
  $("save").disabled = saving || locked;
  $("title").readOnly = $("time").readOnly = saving;
  $("save").textContent = saving ? "저장 중…" : "일정 저장";
}

function open(key) {
  if (locked) return;
  const changed = selected !== key;
  selected = key;
  if (changed && !saving) feedback();
  if (!dialog.open) dialog.showModal();
  render();
  $("title").focus();
}

function close() {
  // Cancel never saves; an in-flight save still finishes and refreshes the list.
  $("title").value = "";
  feedback();
  if (dialog.open) dialog.close();
}

function move(delta) {
  let m = view.m + delta, y = view.y;
  if (m < 1) { m = 12; y--; }
  if (m > 12) { m = 1; y++; }
  if (y < 1000 || y > 9999) return;
  view = {y, m};
  render();
}

async function save() {
  if (saving || locked || !selected) return;
  const title = $("title").value.trim();
  const time = $("time").value;
  if (!title) { feedback("일정 제목을 입력하세요."); return $("title").focus(); }
  if (bytes(title) > 512) { feedback("제목이 너무 길어요. 512바이트(한글 약 170자) 이하로 줄여 주세요."); return $("title").focus(); }
  if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(time)) { feedback("시작 시각을 올바르게 입력하세요."); return $("time").focus(); }
  const day = selected;
  saving = true;
  feedback("저장하고 있어요…");
  renderDay();
  const seq = ++issued;
  clearTimeout(retryTimer);
  try {
    const data = await invoke("calendar_add", {title, startAt: day + "T" + time + ":00+09:00"});
    if (locked) return;
    accept(data);
    if (!show(seq, data)) refresh(true);
    if ($("title").value.trim() === title) $("title").value = "";
    feedback("");
    status("일정을 저장했어요. (" + day + " " + time + ")");
    showingSave = true;
  } catch (error) {
    if (locked) return;
    if (error === "locked" || error === "invalid_key") return forget(message(error));
    feedback(message(error) + " 입력은 그대로 남아 있어요.");
  } finally {
    saving = false;
    if (!locked) renderDay();
    if (!locked && dialog.open) $("title").focus();
  }
}

// Enter that confirms Hangul composition must not submit.
let composing = false, composedAt = -Infinity;
const imeActive = () => composing || performance.now() - composedAt < 30;
$("editor").addEventListener("compositionstart", () => { composing = true; });
$("editor").addEventListener("compositionend", () => {
  composing = false;
  composedAt = performance.now();
});
$("editor").addEventListener("keydown", e => {
  if (e.key === "Escape" && (imeActive() || e.isComposing || e.keyCode === 229)) {
    e.preventDefault();
    return;
  }
  if (e.key !== "Enter") return;
  if (e.isComposing || e.keyCode === 229 || imeActive()) {
    e.preventDefault();
    return;
  }
  if (e.target instanceof HTMLInputElement) {
    e.preventDefault();
    save();
  }
});
$("editor").addEventListener("submit", e => { e.preventDefault(); save(); });
$("cancel").onclick = close;
dialog.addEventListener("cancel", e => { e.preventDefault(); if (!imeActive()) close(); });
dialog.addEventListener("close", () => {
  const day = selected;
  selected = null;
  render();
  const cell = day && document.querySelector('.date[data-day="' + day + '"]');
  if (cell) cell.focus({preventScroll: true});
});
dialog.addEventListener("click", e => { if (e.target === dialog) close(); });

$("prev").onclick = () => move(-1);
$("next").onclick = () => move(1);
$("today").onclick = () => { today = seoul(new Date()); view = {y: today.y, m: today.m}; render(); };
$("reload").onclick = () => { status("일정을 다시 불러오고 있어요."); refresh(); };
$("lock").onclick = async () => {
  if (locked) return;
  forget("일정을 잠그고 있어요…");
  try {
    if (await invoke("calendar_lock") !== "ok") throw "storage_error";
    status("일정을 잠갔어요. 이 창을 닫아도 돼요.");
  } catch (error) {
    status(error === "locked" ? "이미 잠겨 있어요." : "잠금 요청이 실패했어요. 말풍선에서 잠그거나 안도미를 종료하세요.");
  }
};

let resizeFrame;
new ResizeObserver(() => {
  cancelAnimationFrame(resizeFrame);
  resizeFrame = requestAnimationFrame(() => {
    const next = measure();
    if (next === capacity) return;
    capacity = next;
    for (const cell of document.querySelectorAll(".date")) fill(cell, cell._list);
  });
}).observe($("weeks"));

// Keep the "today" marker right across midnight (Seoul).
setInterval(() => { if (seoul(new Date()).key !== today.key) render(); }, 60000);
window.addEventListener("pagehide", () => forget(""));

render();
Promise.allSettled([
  window.__TAURI__.event.listen("calendar://changed", () => refresh(true),
    {target: {kind: "WebviewWindow", label: "calendar"}})
]).then(() => refresh());
