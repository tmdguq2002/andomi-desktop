// The sheet owns only the preview. Studio always receives the complete HWPX.
const segmenter = new Intl.Segmenter("ko", {granularity:"grapheme"});
const colors = ["#7533eb","#1865ce","#d34b20","#008272","#b42d73"];
const symbols = {circle:"○ ", square:"□ ", dash:"− ", bullet:"· ", note:"※ ", receiver:"수신  ", attachment:"붙임  "};
const element = tag => document.createElement(tag);
const motion = document.getElementById("chat-motion");
let sheet, paper, frame, timer, resolveFinish, last, follow, remaining, deadline;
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
  frame = last = null;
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
  const elapsed = now - (last ?? now);
  last = now;
  const limit = innerWidth < 1300 ? 4 : 5;
  while (queue.length && lanes.length < limit) {
    idle.pop()?.remove();
    const job = queue.shift();
    job.pen = element("i");
    job.pen.className = "draft-pen";
    job.color = colors.find(c => !lanes.some(l => l.color === c));
    job.pen.style.color = job.color;
    job.cell.append(job.pen);
    job.credit = 1;
    lanes.push(job);
  }
  const speed = remaining > 200 ? 45 : 30;
  const rate = resolveFinish ? Math.max(speed, remaining * 1000 / Math.max(1,deadline-now)) : speed;
  for (const job of lanes) {
    job.credit += elapsed * rate / 1000;
    draw(job, Math.floor(job.credit));
    job.credit %= 1;
  }
  if (follow && lanes.length) {
    const bottom = Math.max(...lanes.map(j => j.pen.getBoundingClientRect().bottom));
    sheet.scrollTop += Math.max(0, bottom + 32 - sheet.getBoundingClientRect().bottom);
  }
  for (const job of [...lanes]) {
    if (job.shown !== job.size) continue;
    lanes.splice(lanes.indexOf(job),1);
    job.pen.classList.add("idle");
    idle.push(job.pen);
    if (idle.length > 2) idle.shift().remove();
  }
  if (!remaining) {
    last = null;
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
    const job = {cell,parts,size,index:0,shown:0};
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
export function open(summary) {
  close();
  remaining = 0;
  follow = true;
  sheet = element("section");
  sheet.id = "draft-sheet";
  sheet.className = "surface with-chat";
  sheet.setAttribute("aria-hidden","true");
  for (const event of ["wheel","touchstart","pointerdown"]) sheet.addEventListener(event, () => { follow = false; });
  paper = element("article");
  sheet.append(paper);
  document.getElementById("workspace").append(sheet);
  document.addEventListener("visibilitychange",schedule);
  motion.addEventListener("change",schedule);
  if (!summary) return;
  paper.className = [summary.type,summary.style].join(" ");
  function seed(path,role,value) {
    if (value) block({path,role,runs:[[value,false]]});
  }
  seed(["title"],"title",summary.title);
  seed(["receiver"],"receiver",summary.receiver);
  seed(["sender"],"sender",summary.sender);
  summary.items.forEach(({heading},i) => seed(["sections",i,"title"],"heading",heading));
  summary.attachments.forEach((name,i) => seed(["attachments",i],"attachment",name));
}
export function finish() {
  if (!remaining) return Promise.resolve();
  return new Promise(resolve => {
    resolveFinish = resolve;
    deadline = performance.now() + 1150;
    timer = setTimeout(flush,1200);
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
