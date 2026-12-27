// The sheet owns only the preview. Studio always receives the complete HWPX.
const segmenter = new Intl.Segmenter("ko", {granularity:"grapheme"});
const colors = ["#7533eb","#1865ce","#d34b20","#008272","#b42d73","#956500"];
const symbols = {circle:"○ ", square:"□ ", dash:"− ", bullet:"· ", note:"※ ", receiver:"수신  ", attachment:"붙임  "};
const element = tag => document.createElement(tag);
const motion = document.getElementById("chat-motion");
let sheet, paper, frame, timer, resolveFinish, follow, remaining;
const blocks = new Map();
const queue = [], lanes = [], idle = [];

function draw(job, count) {
  const end = Math.min(job.size, job.shown + count);
  while (job.shown < end) {
    const part = job.parts[job.index];
    const take = Math.min(end - job.shown, part.chars.length - part.offset);
    part.node.textContent += part.chars.slice(part.offset, part.offset + take).join("");
    part.offset += take;
    job.shown += take;
    remaining -= take;
    if (part.offset === part.chars.length) job.index++;
  }
}
function flush() {
  cancelAnimationFrame(frame);
  clearTimeout(timer);
  frame = null;
  for (const job of [...lanes,...queue]) {
    draw(job, job.size);
    job.pen?.remove();
  }
  for (const pen of idle) pen.remove();
  lanes.length = queue.length = idle.length = 0;
  resolveFinish?.();
  resolveFinish = null;
}
function schedule() {
  if (document.hidden || !motion.checked) {
    flush();
    if (follow && paper.lastElementChild) sheet.scrollTop = paper.lastElementChild.offsetTop + paper.lastElementChild.offsetHeight - sheet.clientHeight + 32;
    return;
  }
  if (!frame && remaining) frame = requestAnimationFrame(tick);
}
function tick(now) {
  frame = null;
  while (queue.length && lanes.length < 6) {
    const job = queue.shift();
    job.pen = element("i");
    job.pen.className = "draft-pen";
    job.color = colors.find(c => !lanes.some(l => l.color === c));
    job.pen.style.color = job.color;
    job.cell.append(job.pen);
    lanes.push(job);
  }
  for (const job of lanes) {
    const fraction = (now-job.start)/(job.end-job.start);
    draw(job, Math.max(1,Math.ceil(fraction*job.size))-job.shown);
  }
  // Large tables can have more cells than pens. Never delay their deadline.
  while (queue.length && queue[0].end <= now) {
    const job = queue.shift();
    draw(job,job.size);
  }
  if (follow && lanes.length) {
    const bottom = Math.max(...lanes.map(j => j.pen.getBoundingClientRect().bottom));
    sheet.scrollTop += Math.max(0, bottom + 32 - sheet.getBoundingClientRect().bottom);
  }
  for (const job of [...lanes]) {
    if (job.shown !== job.size) continue;
    lanes.splice(lanes.indexOf(job),1);
    job.pen.remove();
  }
  if (!remaining) {
    if (resolveFinish) flush();
  } else schedule();
}

// JSON keys can arrive in any order, and nested body items finish before their parent.
const order = ["title","subtitle","receiver","summary","purpose","sections","blocks","body","attachments","sender"];
function precedes(a,b) {
  for (let i = 0; i < Math.min(a.length,b.length); i++) {
    if (a[i] === b[i]) continue;
    return typeof a[i] === "number" ? a[i] < b[i] : order.indexOf(a[i]) < order.indexOf(b[i]);
  }
  return a.length < b.length;
}

export function block({path,role,runs,header,rows,level}) {
  if (!sheet) return;
  const start = performance.now();
  for (const pen of idle.splice(0)) pen.remove();
  const key = JSON.stringify(path);
  const signature = JSON.stringify([role,runs,header,rows,level]);
  const old = blocks.get(key);
  if (old?.signature === signature) return;
  const node = element("div");
  node.className = role;
  if (old) {
    old.node.replaceWith(node);
    for (const list of [queue, lanes]) {
      for (const job of [...list]) if (old.node.contains(job.cell)) {
        remaining -= job.size - job.shown;
        list.splice(list.indexOf(job),1);
      }
    }
  } else {
    let tail = paper.lastElementChild;
    while (tail && precedes(path,tail.blockPath)) tail = tail.previousElementSibling;
    tail = tail ? tail.nextElementSibling : paper.firstElementChild;
    paper.insertBefore(node,tail);
  }
  node.blockPath = path;
  blocks.set(key,{node,signature});
  function write(cell, values) {
    const parts = values.map(([value,bold]) => {
      const node = element(bold ? "strong" : "span");
      cell.append(node);
      return {node, chars:Array.from(segmenter.segment(value), s => s.segment), offset:0};
    });
    const size = parts.reduce((n,p) => n+p.chars.length,0);
    if (!size) return;
    const job = {cell,parts,size,index:0,shown:0,start,end:start+820};
    remaining += size;
    if (old) draw(job,size);
    else queue.push(job);
  }
  if (role === "table") {
    const table = element("table");
    node.append(table);
    for (const row of [header,...rows]) {
      const tr = table.insertRow();
      for (const value of row) {
        const cell = element(row === header ? "th" : "td");
        tr.append(cell);
        write(cell,[[value]]);
      }
    }
  } else {
    node.textContent = role === "num" ? (path.at(-1)+1) + ". " : symbols[role] || "";
    if (level) node.style.paddingLeft = level * 1.5 + "em";
    write(node,runs);
  }
  schedule();
}
export function restart() {
  // Keep visible text. Replayed paths are compared in block().
  flush();
}
export function open(kind) {
  close();
  remaining = 0;
  follow = true;
  sheet = element("section");
  sheet.id = "draft-sheet";
  sheet.className = "surface with-chat";
  sheet.setAttribute("aria-hidden","true");
  for (const event of ["wheel","touchstart","pointerdown"]) sheet.addEventListener(event, () => { follow = false; });
  sheet.addEventListener("scroll", () => {
    if (sheet.scrollHeight - sheet.clientHeight - sheet.scrollTop <= 2) follow = true;
  });
  paper = element("article");
  sheet.append(paper);
  document.getElementById("workspace").append(sheet);
  document.addEventListener("visibilitychange",schedule);
  motion.addEventListener("change",schedule);
  if (kind) paper.className = kind;
  if (!document.hidden && motion.checked) {
    for (const color of colors.slice(0,3)) {
      const pen = element("i");
      pen.className = "draft-pen idle";
      pen.style.color = color;
      paper.append(pen);
      idle.push(pen);
    }
  }
}
export function finish() {
  if (!remaining) { flush(); return Promise.resolve(); }
  return new Promise(resolve => {
    resolveFinish = resolve;
    const end = performance.now()+400;
    for (const job of [...lanes,...queue]) job.end = Math.min(job.end,end);
    timer = setTimeout(flush,450);
  });
}
export function close() {
  document.removeEventListener("visibilitychange",schedule);
  motion.removeEventListener("change",schedule);
  sheet?.remove();
  sheet = paper = null;
  blocks.clear();
  queue.length = lanes.length = idle.length = 0;
  flush();
}
