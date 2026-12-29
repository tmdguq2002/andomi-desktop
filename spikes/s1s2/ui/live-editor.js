import {studio} from "./host.js";
import {connectStudio} from "./studio-host.js";

// Only the current session owns its temporary surfaces. An awaited reply
// from a discarded conversation must never promote a detached editor.
let session;
const live = "andomi-live-";
function timeout(work, ms) {
  let timer;
  return Promise.race([work, new Promise((_, reject) => {
    timer = setTimeout(() => reject(Error("studio timeout")), ms);
  })]).finally(() => clearTimeout(timer));
}

async function signal(slot, name, ms = 1500, peer) {
  const {port1, port2} = new MessageChannel();
  try {
    const answer = new Promise(resolve => { port1.onmessage = e => resolve(e.data === true); });
    slot.surface.querySelector("iframe").contentWindow.postMessage(name,
      studio.target, peer ? [port2, peer] : [port2]);
    if (!await timeout(answer, ms)) throw Error("studio view");
  } finally { port1.close(); }
}

function remove(slot) {
  slot.editor?.destroy();
  slot.surface.remove();
}

export function dispose() {
  const s = session;
  if (!s) return;
  session = null;
  window.removeEventListener("resize",s.resize);
  document.removeEventListener("focusin",s.trackFocus);
  for (const slot of s.slots) remove(slot);
  if (s.original) {
    s.original.surface.style.visibility = "";
    if (s.revise && s.id) {
      s.original.surface.classList.remove("live-front","live-back");
      signal(s.original, live+"end",1000).catch(() => {});
    }
  }
}

function current(s) {
  if (session !== s) throw Error("cancelled");
}

async function create(s) {
  const surface = document.createElement("div");
  surface.className = "surface with-chat live-back";
  surface.inert = true;
  document.querySelector("#workspace").append(surface);
  const slot = {surface};
  s.slots.push(slot);
  slot.editor = await connectStudio(surface);
  if (session !== s) slot.editor.destroy();
  current(s);
  await signal(slot,live+"start");
  return slot;
}

async function open(s,slot,data,active,deferFit = false) {
  current(s);
  try {
    // A new loadFile supersedes the previous one in Studio. Never let a
    // delayed partial request start or position a load after the final one.
    if (active) {
      await signal(slot,live+"loading");
      if (!active()) return;
    }
    await slot.editor.loadFile(s.decode(data),"새 문서.hwpx",{skipUnsavedGuard:true});
    current(s);
    if (active && !active()) return;
    // After the first swap, check fit alongside the front's final frame.
    if (!deferFit) await signal(slot,"andomi-fit-width");
  } finally {
    // Studio restores its caret after load, including in a background iframe.
    if (s.focused?.closest("dialog[open]") && slot.surface.contains(document.activeElement))
      s.focused.focus({preventScroll:true});
  }
}

async function warm(s) {
  const [front,back,data] = await Promise.all([
    s.revise ? s.original : create(s), create(s), s.invoke("docs_live_warm")
  ]);
  s.front = front;
  s.back = back;
  await Promise.all(s.slots.map(slot => open(s,slot,data)));
  s.skeleton = data;
  if (!s.revise) {
    const blank = await s.invoke("docs_create");
    s.resized = false; // Both surfaces will fit at their current size before the swap.
    await open(s,front,blank);
  }
}

export function prepare(options) {
  if (session) return;
  const s = session = {...options,slots:[],after:0,latest:0,first:true};
  s.focused = document.activeElement;
  s.trackFocus = e => {
    if (!e.target.closest(".live-back")) s.focused = e.target;
  };
  document.addEventListener("focusin",s.trackFocus);
  let width = innerWidth, height = innerHeight;
  s.resize = () => {
    if (innerWidth !== width || innerHeight !== height) s.resized = true;
    width = innerWidth;
    height = innerHeight;
  };
  window.addEventListener("resize",s.resize);
  s.ready = timeout(warm(s),9000).then(() => true, () => {
    if (session === s) dispose();
    return false;
  });
}

function show(slot,visible) {
  slot.surface.classList.toggle("live-back",!visible);
  slot.surface.classList.toggle("live-front",visible);
  slot.surface.inert = !visible;
}

export function begin(id) {
  const s = session;
  if (!s) return;
  s.id = id;
  s.started = performance.now();
  s.ready = s.ready.then(async ok => {
    if (!ok) return false;
    current(s);
    const channel = new MessageChannel();
    if (s.revise) await signal(s.front,live+"start");
    if (s.resized) {
      s.resized = false;
      await signal(s.front,"andomi-refit-width");
    }
    await Promise.all([signal(s.front,live+"pair",1500,channel.port1),
      signal(s.back,live+"pair",1500,channel.port2)]);
    current(s);
    if (!s.revise) {
      if (s.motion()) await signal(s.front,live+"idle");
      current(s);
      if (s.original) s.original.surface.style.visibility = "hidden";
    }
    show(s.front,true);
    return true;
  }).catch(() => false);
}

function elapsed(stage,start) {
  console.info("stage=live_"+stage+" ms="+Math.round(performance.now()-start));
}

async function step(s,{data,start},final) {
  const {front,back} = s;
  const active = () => session === s && (final || !s.stopped);
  // Partial steps already started settling before requesting the draft.
  if (final && !s.first) signal(front,live+"accelerate").catch(() => {});
  // A report's first revision can be exactly the skeleton already open.
  // The final document always goes through loadFile, even for identical bytes.
  if (!final && s.first && data === s.skeleton) await signal(back,"andomi-fit-width");
  else await timeout(open(s,back,data,active,!s.first && !final),final ? 9000 : 1500);
  if (!active()) return false;
  if (s.first && !s.revise && start) {
    if (final) await back.editor.focusTarget({kind:"body_paragraph",...start,charOffset:0,length:0}).catch(() => {});
    if (!active()) return false;
    await signal(back,"andomi-show-body",4600);
  }
  // A resize can invalidate both the ink coordinates and the scroll anchor.
  do {
    if (!active()) return false;
    const width = front.surface.clientWidth;
    const height = front.surface.clientHeight;
    if (s.resized) {
      s.resized = false;
      await Promise.all([front,back].map(slot => signal(slot,"andomi-refit-width")));
    }
    if (!active()) return false;
    try {
      // Keep the new iframe in the compositor without visibly changing
      // the current page. An opaque surface above it can suppress paints.
      back.surface.classList.add("staging");
      back.surface.style.zIndex = "2";
      try {
        // A fresh channel keeps a cancelled step's snapshot out of the next one.
        const view = new MessageChannel();
        await Promise.all([
          signal(front,live+"settle",5500,view.port1),
          signal(back,live+"prepare",7500,view.port2)
        ]);
      } finally {
        back.surface.style.zIndex = "";
        back.surface.classList.remove("staging");
      }
    } catch (error) {
      if (!s.resized) throw error;
    }
    if (width !== front.surface.clientWidth || height !== front.surface.clientHeight) s.resized = true;
  } while (s.resized);
  current(s);
  if (!active()) return false;
  // Once final rendering starts, keep the visible draft stable. A late
  // partial swap would start another smooth scroll just before finish().
  if (!final && !s.first && s.rendering) return false;
  show(front,false);
  show(back,true);
  s.front = back;
  s.back = front;
  const first = s.first;
  s.first = false;
  const action = final ? "play-final" : "play";
  const play = signal(back,live+(s.motion() ? action : "still"),final ? 1000 : 1500);
  if (final) await Promise.all([play,signal(back,live+"end",1000)]);
  else await play;
  if (first) elapsed("first",s.started);
  return true;
}

async function drain(s) {
  if (!await s.ready) return;
  while (session === s && !s.stopped && !s.rendering && s.latest > s.after) {
    const started = performance.now();
    const requested = s.latest;
    // Overlap the previous typing tail with both draft generation and load.
    if (!s.first) signal(s.front,live+"accelerate").catch(() => {});
    const view = await timeout(s.invoke("docs_draft_view",{id:s.id,after:s.after}),1500);
    if (s.stopped || s.rendering || session !== s) return;
    s.after = Math.max(requested,view?.rev ?? 0);
    if (!view) continue;
    if (!await step(s,view,false)) return;
    elapsed("step",started);
    if (performance.now()-started > 1500) s.stopped = true;
  }
}

export function revision(rev) {
  const s = session;
  if (!s || s.revise || s.stopped) return;
  // A retry can resume after the failed attempt reached rendering.
  if (rev === 0) { s.rendering = false; return; }
  if (s.rendering) return;
  if (rev == null) { s.rendering = true; return; }
  s.latest = Math.max(s.latest,rev);
  if (!s.running) s.running = drain(s).catch(() => { s.stopped = true; })
    .finally(() => { s.running = null; });
}

export async function finish(data,start) {
  const s = session;
  if (!s) return null;
  const started = performance.now();
  s.stopped = true;
  try {
    if (!await s.ready) return null;
    // A pending view may never arrive. Invalidate it and use the warm
    // back surface immediately, leaving the visible surface in place.
    current(s);
    await step(s,{data,start},true);
    current(s);
    s.front.surface.classList.remove("live-front");
    s.slots = s.slots.filter(slot => slot !== s.front);
    elapsed("final",started);
    dispose();
    return s.front;
  } catch {
    // The caller keeps the front until its fallback is ready or cancelled.
    return null;
  }
}
