// rhwp's recovery store uses a per-frame Map when IndexedDB is unavailable.
// Never persist a plaintext recovery copy in the WebView2 profile.
if (self !== top && location.origin === "http://studio.localhost") {
  Object.defineProperty(window, "indexedDB", { value: undefined });
  // Canvas2D synthesizes some bold faces with fill + stroke. Rasterize
  // at least twice per CSS pixel so thin outlines survive downsampling.
  // Read the live native ratio for monitor changes and higher DPI.
  const ratio = Object.getOwnPropertyDescriptor(window, "devicePixelRatio");
  if (ratio?.configurable && ratio.get) {
    Object.defineProperty(window, "devicePixelRatio", {
      ...ratio,
      get: () => Math.max(2, ratio.get.call(window)),
    });
  }
}

// Measure only the visible page pixels. The private port carries a success
// signal, never document contents, coordinates or editor commands.
if (self !== top && location.origin === "http://studio.localhost") {
  function snapshot() {
    const canvas = document.createElement("canvas");
    canvas.width = Math.min(innerWidth, 2560);
    canvas.height = Math.min(innerHeight, 1600);
    const ctx = canvas.getContext("2d", {willReadFrequently:true});
    for (const page of document.querySelectorAll(".document-page-canvas")) {
      const r = page.getBoundingClientRect();
      if (r.bottom > 0 && r.top < canvas.height && page.width && page.height)
        ctx.drawImage(page, r.left, r.top, r.width, r.height);
    }
    return ctx.getImageData(0, 0, canvas.width, canvas.height);
  }

  function highlight(before) {
    const {width, height, data} = snapshot();
    if (width !== before.width || height !== before.height) return true;
    let left = width, right = 0, top = height, bottom = 0;
    for (let y = 0; y < height && y < top + 100; ++y) {
      for (let x = 0; x < width; ++x) {
        const i = 4 * (y * width + x);
        if (Math.abs(data[i] - before.data[i]) < 32) continue;
        left = Math.min(left, x);
        right = Math.max(right, x);
        top = Math.min(top, y);
        bottom = y;
      }
    }
    if (left >= right) return false;
    const layer = document.createElement("div");
    layer.className = "andomi-applied";
    layer.style.cssText = `position:absolute;pointer-events:none;z-index:2147483646;
      left:${left-4}px;top:${top-4}px;width:${right-left+9}px;height:${bottom-top+9}px;
      background:#9964ff38;border-bottom:2px solid #7243c9;border-radius:4px`;
    const cursor = document.createElement("span");
    cursor.textContent = "↖ 안도미";
    cursor.style.cssText = "position:absolute;white-space:nowrap;background:#6235b6;color:white;border-radius:8px;padding:4px 8px;font:bold 13px sans-serif";
    cursor.style[top < 45 ? "top" : "bottom"] = "100%";
    layer.append(cursor);
    document.body.append(layer);
    const remove = () => {
      layer.remove();
      removeEventListener("scroll", remove, true);
    };
    addEventListener("scroll", remove, true);
    setTimeout(remove, 1850);
    if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
      const dx = Math.min(right-left, width-left-85);
      cursor.animate([{transform:"translate(55px,45px)"},{transform:"translate(0,0)",offset:.28},
        {transform:"translateX("+dx+"px)"}], {duration:1100,fill:"forwards",easing:"ease-in-out"});
      // Reveal the actual new glyphs behind a shrinking strip of old pixels.
      const strip = document.createElement("canvas");
      strip.width = right - left + 1;
      strip.height = bottom - top + 1;
      strip.style.cssText = "position:absolute;left:4px;top:4px";
      strip.getContext("2d").putImageData(before, -left, -top);
      layer.prepend(strip);
      strip.animate([{clipPath:"inset(0)"}, {clipPath:"inset(0 0 0 100%)"}],
        {delay:300,duration:800,easing:"ease-in-out",fill:"forwards"});
    }
    layer.animate([{opacity:1},{opacity:0}], {delay:1400,duration:400,fill:"forwards"});
    return true;
  }

  // Studio paints individual glyphs with a translated/scaled Canvas2D
  // context. Keep only their ink boxes, never text or editor state.
  const boxes = new WeakMap();
  const proto = CanvasRenderingContext2D.prototype;
  const {fillText, clearRect} = proto;
  function clear(...args) {
    boxes.delete(this.canvas);
    return clearRect.apply(this, args);
  }
  function paint(text, x, y, ...rest) {
    const result = fillText.call(this, text, x, y, ...rest);
    if (!this.canvas.classList.contains("document-page-canvas")) return result;
    const t = this.getTransform();
    if (t.b || t.c || t.a <= 0 || t.d <= 0) return result;
    const m = this.measureText(text);
    if (m.actualBoundingBoxRight + m.actualBoundingBoxLeft <= 0) return result;
    if (!boxes.has(this.canvas)) boxes.set(this.canvas, []);
    boxes.get(this.canvas).push({
      left: Math.floor(t.e + t.a * (x - m.actualBoundingBoxLeft)) - 1,
      right: Math.ceil(t.e + t.a * (x + m.actualBoundingBoxRight)) + 1,
      top: Math.floor(t.f + t.d * (y - m.actualBoundingBoxAscent)) - 1,
      bottom: Math.ceil(t.f + t.d * (y + m.actualBoundingBoxDescent)) + 1,
      baseline: t.f + t.d * y
    });
    return result;
  }
  let safety, locked = false;
  function capture() {
    if (proto.fillText !== fillText && proto.fillText !== paint) return;
    if (proto.clearRect !== clearRect && proto.clearRect !== clear) return;
    proto.fillText = paint;
    proto.clearRect = clear;
    clearTimeout(safety);
    if (!locked) safety = setTimeout(release, 15000);
  }
  function release() {
    if (proto.fillText === paint) proto.fillText = fillText;
    if (proto.clearRect === clear) proto.clearRect = clearRect;
  }
  capture();

  // Split at line breaks and cell gaps. Leave table rules, fills and
  // pictures in place. Work in backing pixels until positioning the caret.
  function runsFor(page, r) {
    const sx = r.width / page.width, sy = r.height / page.height;
    const runs = [];
    for (const box of boxes.get(page) ?? []) {
      if (box.left < 0 || box.top < 0 || box.right > page.width || box.bottom > page.height) continue;
      const prev = runs.at(-1)?.at(-1);
      if (!prev || Math.abs(box.baseline-prev.baseline)*sy > 2 ||
          box.left < prev.left || box.left-prev.right > Math.max(12/sx,box.bottom-box.top)) {
        runs.push([]);
      }
      runs.at(-1).push(box);
    }
    return runs;
  }

  function pageMask(page, r, runs) {
    const sx = r.width / page.width, sy = r.height / page.height;
    const glyphs = runs.flat();
    const left = Math.min(...glyphs.map(g => g.left));
    const top = Math.min(...glyphs.map(g => g.top));
    const w = Math.max(...glyphs.map(g => g.right)) - left;
    const h = Math.max(...glyphs.map(g => g.bottom)) - top;
    const pixels = page.getContext("2d").getImageData(left,top,w,h).data;
    // Studio can paint the body on a transparent layer over white paper.
    // Composite before sampling background colours and glyph contrast.
    for (let i = 0; i < pixels.length; i += 4) {
      if (pixels[i+3] === 255) continue;
      const alpha = pixels[i+3] / 255;
      for (let j = i; j < i+3; ++j) pixels[j] = pixels[j]*alpha + 255*(1-alpha);
    }
    const mask = document.createElement("div");
    mask.className = "andomi-writing";
    // Fit-width centers pages with left:50% and translateX(-50%).
    // offsetLeft excludes that translation, including on the second page.
    const transform = getComputedStyle(page).transform;
    const dx = transform === "none" ? 0 : new DOMMatrixReadOnly(transform).m41;
    mask.style.cssText = `position:absolute;pointer-events:none;z-index:2147483646;
      left:${page.offsetLeft+dx+left*sx}px;top:${page.offsetTop+top*sy}px;width:${w*sx}px;height:${h*sy}px`;
    const cover = document.createElement("canvas");
    cover.width = w;
    cover.height = h;
    cover.style.cssText = "display:block;width:100%;height:100%";
    cover.style.setProperty("background","transparent","important");
    mask.append(cover);
    const ctx = cover.getContext("2d");
    // Mask bounds include padding and font-dependent metric overhang.
    // Anchor the caret to the raster instead, ignoring faint AA fringes.
    // Keep both coordinates in backing pixels until the final CSS scale.
    function inkRight(g, background) {
      let peak = 0, right = g.right - 1;
      for (let x = g.left; x < g.right; ++x) {
        let contrast = 0;
        for (let y = g.top; y < g.bottom; ++y) {
          const i = 4*((y-top)*w+x-left);
          contrast = Math.max(contrast,
            Math.abs(pixels[i]-pixels[background]),
            Math.abs(pixels[i+1]-pixels[background+1]),
            Math.abs(pixels[i+2]-pixels[background+2]));
        }
        peak = Math.max(peak, contrast);
        if (contrast && contrast >= peak/2) right = x+1;
      }
      return right;
    }
    for (const g of glyphs) {
      // The most frequent corner colour usually belongs to the cell.
      const corners = [g.top,g.bottom-1].flatMap(y =>
        [g.left,g.right-1].map(x => 4*((y-top)*w+x-left)));
      const colors = corners.map(i => "rgb("+pixels[i]+","+pixels[i+1]+","+pixels[i+2]+")");
      const bg = Math.max(0, colors.findIndex((c,i) => colors.indexOf(c) !== i));
      ctx.fillStyle = colors[bg];
      g.inkRight = inkRight(g, corners[bg]);
      ctx.fillRect(g.left-left,g.top-top,g.right-g.left,g.bottom-g.top);
    }
    return {mask,ctx,sx,sy,left,top,page,width:page.offsetWidth,height:page.offsetHeight};
  }

  // Chromium can throttle a nearly transparent staging iframe to 1 fps.
  // Keep checking layout while we wait for the host to reveal the editor.
  function prepareFrame(callback) {
    let pending = true;
    function run() {
      if (!pending) return;
      pending = false;
      cancelAnimationFrame(frame);
      clearTimeout(timer);
      callback();
    }
    const frame = requestAnimationFrame(run);
    // Occluded Studio frames may receive no animation ticks. Poll only
    // our own readiness checks at frame cadence during live writing.
    const timer = setTimeout(run,locked ? 16 : 80);
  }

  function writing(port, bodyPage, previous) {
    let tries = 0, stopped = false, shownAt, timer;
    const layers = [];
    const events = ["beforeinput","compositionstart","keydown","visibilitychange"];
    function interrupt(event) {
      if (event.type === "keydown") {
        const k = event.key;
        const shortcut = event.ctrlKey || event.metaKey;
        if (!(shortcut ? /^[vxzybiu]$/i.test(k) : k.length === 1) &&
            !["Backspace","Delete","Enter","Tab"].includes(k)) return;
      }
      stop();
    }
    function stop() {
      if (stopped) return;
      stopped = true;
      clearTimeout(timer);
      if (!locked) release();
      if (animation?.stop === stop) animation = null;
      for (const {mask} of layers) mask.remove();
      for (const name of events) removeEventListener(name, interrupt, true);
      if (shownAt == null) port.postMessage(false);
      else if (!previous) console.info("stage=motion ms=" + Math.round(performance.now() - shownAt));
    }
    function start() {
      if (stopped) return;
      try {
        const view = document.querySelector("#scroll-container").getBoundingClientRect();
        const painted = pages().filter(p => p.offsetParent && p.width && p.height).map(page => {
          const r = page.getBoundingClientRect();
          return {page,r,runs:r.width ? runsFor(page,r) : []};
        });
        if (!previous && !painted.some(p => (!bodyPage || p.page === bodyPage) && p.runs.length)) {
          if (++tries < 15) prepareFrame(start);
          else stop();
          return;
        }
        if (previous) keepNew(painted,previous);
        else release();
        const visible = [], outside = [];
        for (const {page,r,runs} of painted) {
          if (!runs.length) continue;
          const layer = pageMask(page,r,runs);
          layers.push(layer);
          for (const run of runs) {
            const inView = run.every(g =>
              r.left+g.left*layer.sx >= view.left && r.left+g.right*layer.sx <= view.right &&
              r.top+g.top*layer.sy >= view.top && r.top+g.bottom*layer.sy <= view.bottom);
            (inView ? visible : outside).push(run.map(g => ({g,layer})));
          }
        }
        const runs = visible.concat(outside);
        const total = runs.reduce((n,run) => n+run.length,0);
        if (!total) {
          shownAt = performance.now();
          stop();
          port.postMessage(true);
          return;
        }
        let lanes, duration, accelerated = 0;
        function allocate(partial) {
          const count = Math.min(runs.length,partial ? 6 : 10,Math.max(6,Math.ceil(total/90)));
          lanes = Array.from({length:count}, (_,index) => {
            const pen = document.createElement("span");
            pen.style.cssText = "position:absolute;width:2px;background:#7533eb;pointer-events:none";
            const arrow = document.createElement("i");
            const color = ["#1865ce","#d34b20","#008272","#b42d73","#956500","#404aad"][index%6];
            arrow.style.cssText = `position:absolute;left:2px;top:85%;width:13px;height:17px;background:${color};
              clip-path:polygon(0 0,100% 60%,57% 63%,82% 94%,62% 100%,38% 69%,6% 92%)`;
            pen.append(arrow);
            return {pen, letters:[], shown:0};
          });
          // Give visible lines dedicated pens so they never jump to the cover.
          const split = Math.min(visible.length,Math.max(4,count-outside.length));
          function assign(group,pool) {
            for (const run of group) {
              const lane = pool.reduce((a,b) => a.letters.length <= b.letters.length ? a : b);
              lane.letters.push(...run);
            }
          }
          assign(visible,lanes.slice(0,split));
          assign(outside,lanes.slice(split));
          const longest = Math.max(...lanes.map(l => l.letters.length));
          duration = Math.min(partial ? 700 : 1700,Math.max(partial ? 250 : 700,longest*12));
        }
        const zoom = document.querySelector("#sb-zoom-val");
        const initialZoom = zoom?.textContent;
        function draw() {
          if (stopped) return;
          try {
            const elapsed = performance.now()-shownAt+accelerated;
            if (elapsed >= duration || zoom?.textContent !== initialZoom) return stop();
            for (const {page,width,height} of layers) {
              if (page.isConnected && (page.offsetWidth !== width || page.offsetHeight !== height)) return stop();
            }
            for (const lane of lanes) {
              const {letters,pen} = lane;
              const count = Math.min(letters.length,1+Math.floor(elapsed*letters.length/duration));
              if (lane.shown === count) continue;
              while (lane.shown < count) {
                const {g,layer:{ctx,left,top}} = letters[lane.shown++];
                ctx.clearRect(g.left-left,g.top-top,g.right-g.left,g.bottom-g.top);
              }
              const {g,layer:{mask,left,top,sx,sy}} = letters[count-1];
              if (pen.parentNode !== mask) mask.append(pen);
              pen.style.left = (g.inkRight-left)*sx+"px";
              pen.style.top = (g.top-top)*sy+"px";
              pen.style.height = Math.max(3,(g.bottom-g.top)*sy)+"px";
            }
            requestAnimationFrame(draw);
          } catch { stop(); }
        }
        for (const {page,mask} of layers) page.offsetParent.append(mask);
        function play(partial = false) {
          shownAt = performance.now();
          // A frame can run before the separate end message unlocks the editor.
          function begin() {
            if (stopped || document.hidden) return stop();
            allocate(partial);
            timer = setTimeout(stop,(partial ? 950 : 1950)-(performance.now()-shownAt));
            if (partial && following) {
              const last = runs.flat().reduce((a,b) =>
                a.layer.page.offsetTop+a.g.bottom*a.layer.sy > b.layer.page.offsetTop+b.g.bottom*b.layer.sy ? a : b);
              const {page,sy} = last.layer;
              const delta = page.getBoundingClientRect().top + last.g.bottom*sy - view.bottom + 48;
              if (delta > 0) scrollBox().scrollBy({top:delta,behavior:"smooth"});
            }
            draw();
          }
          if (previous) prepareFrame(begin);
          else begin();
        }
        if (previous) animation = {stop,play,settle() {
          if (!duration) return stop();
          if (accelerated) return;
          accelerated = Math.max(0,duration-250-(performance.now()-shownAt));
          clearTimeout(timer);
          timer = setTimeout(stop,250);
        }};
        else play();
        port.postMessage(!stopped);
      } catch { stop(); }
    }
    for (const name of events) addEventListener(name, interrupt, true);
    if (previous) start();
    else prepareFrame(start);
  }

  // Generated documents use a uniform A4 layout. Studio recycles canvases.
  const pages = () => [...document.querySelectorAll(".document-page-canvas")];
  const pageIndex = p => Math.round(p.offsetTop / p.offsetHeight);
  let peer, animation, following = true, drag = false, wheelAt = -Infinity;
  const scrollBox = () => document.querySelector("#scroll-container");
  const frameTick = () => new Promise(prepareFrame);
  const idle = [];
  function clearIdle() {
    for (const pen of idle.splice(0)) pen.remove();
  }
  function lockInput(e) {
    if (!locked || !e.isTrusted) return;
    const box = scrollBox();
    if (e.type === "wheel" && !e.ctrlKey && !e.metaKey) {
      wheelAt = performance.now();
      following = false;
      return;
    }
    if (["pointerup","pointercancel","mouseup"].includes(e.type)) {
      drag = false;
      return;
    }
    if (e.type === "scroll") {
      if (drag || performance.now()-wheelAt < 200)
        following = box.scrollTop + box.clientHeight >= box.scrollHeight-2;
      return;
    }
    if (box && (e.type === "mousedown" || e.type === "pointerdown")) {
      const r = box.getBoundingClientRect();
      if (e.target === box && (e.clientX >= Math.min(r.right-12,r.left+box.clientWidth) || e.clientY >= Math.min(r.bottom-12,r.top+box.clientHeight))) {
        drag = true;
        following = false;
        return;
      }
    }
    e.preventDefault();
    e.stopImmediatePropagation();
    if (box && e.type === "keydown") {
      const distance = {ArrowUp:-40,ArrowDown:40,PageUp:-box.clientHeight,PageDown:box.clientHeight,
        Home:-box.scrollHeight,End:box.scrollHeight}[e.key];
      if (distance) {
        wheelAt = performance.now();
        following = false;
        box.scrollTop += distance;
      }
    }
  }
  const blockedEvents = ("wheel scroll keydown keypress keyup beforeinput input compositionstart paste cut " +
    "dragstart dragover drop pointerdown pointerup pointercancel mousedown mouseup click dblclick contextmenu").split(" ");
  for (const type of blockedEvents) addEventListener(type,lockInput,{capture:true,passive:false});

  const glyphKey = g => [g.left,g.right,g.baseline];
  function viewState() {
    const box = scrollBox();
    const painted = pages().filter(p => p.offsetHeight && p.width && p.dataset.rhwpRenderedZoom);
    const page = painted[0];
    if (!page) return null;
    const ink = painted.map(p => [pageIndex(p),runsFor(p,p.getBoundingClientRect()).flat().map(glyphKey)]);
    return {top:box.scrollTop,left:box.scrollLeft,zoom:page.dataset.rhwpRenderedZoom,
      width:page.offsetWidth, count:Math.round(box.scrollHeight/page.offsetHeight),
      following,ink};
  }
  function keepNew(painted,previous) {
    const old = new Map(previous.ink);
    // A table or renumbering can move an entire prefix, even across a
    // page break. Compare only pages rendered by both Studio instances.
    const moved = painted.some(({page,runs}) => {
      const before = old.get(pageIndex(page));
      if (!before?.length) return false;
      const after = new Set(runs.flat().map(g => String(glyphKey(g))));
      return before.some(key => !after.has(String(key)));
    });
    const lastPage = Math.max(...previous.ink.filter(([,ink]) => ink.length).map(([index]) => index));
    const last = old.get(lastPage)?.at(-1);
    for (const item of painted) {
      const index = pageIndex(item.page);
      const before = old.get(index);
      if (!before) {
        if (index < previous.count) item.runs = [];
        continue;
      }
      const keys = new Set(before.map(String));
      function added(g) {
        if (keys.has(String(glyphKey(g)))) return false;
        if (!moved || index > lastPage) return true;
        return index === lastPage && (g.baseline > last[2] ||
          (g.baseline === last[2] && g.left > last[0]));
      }
      item.runs = item.runs.map(run => run.filter(added)).filter(run => run.length);
    }
  }
  let nextTop = 0;
  function pair(port) {
    peer?.close();
    peer = port;
    port.onmessage = e => { nextTop = e.data; };
  }
  let loadVersion = 0, statusMessage, fitted, needsFit = false;
  // Studio resets to the cover just before drawing the initial viewport.
  // Redirect that reset only during a live load on the hidden surface.
  let restoreScroll;
  function startAt(top) {
    const box = scrollBox();
    const native = Object.getOwnPropertyDescriptor(Element.prototype,"scrollTop");
    if (!top || !box || !native?.set || Object.hasOwn(box,"scrollTop")) return;
    Object.defineProperty(box,"scrollTop",{
      configurable:true, get:native.get,
      set(value) {
        native.set.call(this,value === 0 ? top : value);
        // Studio caches scrollY in its scroll listener before choosing pages.
        if (value === 0 && this.scrollTop) this.dispatchEvent(new Event("scroll"));
      }
    });
    restoreScroll = () => { delete box.scrollTop; restoreScroll = null; };
  }
  function restoreStatus() {
    needsFit = false;
    restoreScroll?.();
    if (!statusMessage) return;
    statusMessage.id = "sb-message";
    statusMessage.textContent = "새 문서.hwpx";
    statusMessage = null;
  }
  async function prepareLive(port) {
    const version = loadVersion;
    animation?.stop();
    const box = scrollBox();
    const fit = needsFit ?
      new Promise(resolve => fitWidth({postMessage:resolve},false)) : true;
    const previous = await new Promise(resolve => {
      port.onmessage = e => resolve(e.data);
    });
    port.close();
    if (!await fit || !previous || version !== loadVersion) return false;
    const deadline = performance.now()+1400;
    let stable = 0;
    while (performance.now() < deadline) {
      if (version !== loadVersion) return false;
      following = previous.following;
      const empty = previous.ink.every(([,glyphs]) => !glyphs.length);
      const moved = !empty && (box.scrollTop !== previous.top || box.scrollLeft !== previous.left);
      if (moved) box.scrollTo(previous.left,previous.top);
      const view = box.getBoundingClientRect();
      const visible = pages().filter(p => {
        const r = p.getBoundingClientRect();
        return r.bottom > view.top && r.top < view.bottom;
      });
      const painted = visible.length && visible.every(p => p.width && p.offsetWidth === previous.width &&
        p.dataset.rhwpRenderedZoom === previous.zoom);
      const aligned = empty || (Math.abs(box.scrollTop-Math.min(previous.top,box.scrollHeight-box.clientHeight)) <= 1 &&
        Math.abs(box.scrollLeft-Math.min(previous.left,box.scrollWidth-box.clientWidth)) <= 1);
      stable = painted && aligned ? stable+1 : 0;
      if (stable >= 2) {
        return new Promise(resolve => writing({postMessage:resolve},null,previous));
      }
      await frameTick();
    }
    return false;
  }
  async function settleFront(port) {
    const start = performance.now();
    animation?.settle();
    while ((animation || drag || (performance.now()-wheelAt < 120 && performance.now()-start < 600))
      && performance.now()-start < 5000) await frameTick();
    clearIdle();
    // A smooth follow can outlive the typing mask. Freeze it at the
    // sampled position so both surfaces still agree at promotion.
    const box = scrollBox();
    if (following) box.scrollTo({top:box.scrollTop,behavior:"instant"});
    port.postMessage(viewState());
    port.close();
    return true;
  }
  async function liveMessage(action,port) {
    switch (action) {
      case "loading":
        if (!locked) return false;
        restoreScroll?.();
        ++loadVersion;
        startAt(nextTop);
        needsFit = true;
        nextTop = 0;
        animation?.stop();
        // Studio waits two frames per progress update when this optional
        // status field is present. Only the hidden editor skips those paints.
        statusMessage ??= document.getElementById("sb-message");
        statusMessage?.removeAttribute("id");
        return true;
      case "start":
        animation?.stop();
        locked = true;
        capture();
        clearTimeout(safety);
        return true;
      case "idle":
        for (const y of [18,30,42]) {
          const pen = document.createElement("span");
          pen.className = "andomi-idle";
          pen.style.cssText = "position:absolute;z-index:10;pointer-events:none;width:2px;height:22px;background:#7533eb;left:16%;top:"+y+"%";
          pen.animate([{opacity:1},{opacity:0}],{duration:550,iterations:Infinity,direction:"alternate"});
          scrollBox().append(pen);
          idle.push(pen);
        }
        return true;
      case "pair":
        pair(port);
        return true;
      case "prepare": {
        const version = loadVersion;
        if (!await prepareLive(port) || version !== loadVersion) return false;
        // Recorded transitions exposed text at three and four callbacks.
        // Keep the full compositor wait and overlap the preparation instead.
        for (let i = 0; i < 6; ++i) {
          await new Promise(requestAnimationFrame);
          if (version !== loadVersion) return false;
        }
        return true;
      }
      case "accelerate":
        // Send a hint while the host builds the draft. prepareLive still
        // checks the actual scroll position after typing settles.
        peer?.postMessage(scrollBox().scrollTop);
        animation?.settle();
        return true;
      case "settle": return settleFront(port);
      case "play": animation?.play(true); return true;
      case "play-final": animation?.play(false); return true;
      case "still": animation?.stop(); return true;
      case "end":
        restoreStatus();
        locked = false;
        clearIdle();
        peer?.close();
        peer = null;
        release();
        return true;
      default: return false;
    }
  }
  function fitWidth(port,refit) {
    // Ask Studio to rerasterize at the available width. CSS scaling would
    // stretch the old bitmap and leave the editor's caret at the old zoom.
    restoreStatus();
    const version = loadVersion;
    const fit = document.querySelector("#sb-zoom-fit-width");
    if (!fit) return port.postMessage(false);
    const box = document.querySelector("#scroll-container");
    // A long draft can outlive the initial 15s hook while the editor is blank.
    if (!refit) capture();
    const anchor = refit && savedView;
    savedView = null;
    // Studio normally retains fit-width across loadFile. Avoid rerasterizing
    // all pages if the new canvas already matches the last measured fit.
    // prepareLive still verifies every visible page against the front.
    if (locked && !refit && fitted && box?.clientWidth === fitted.viewport) {
      const page = pages()[0];
      if (page?.width && page.offsetWidth === fitted.width &&
          page.dataset.rhwpRenderedZoom === fitted.zoom) {
        return port.postMessage(true);
      }
    }
    fit.click();
    const deadline = performance.now() + 1200;
    let stable = 0;
    function ready() {
      if (version !== loadVersion) return port.postMessage(false);
      const page = anchor ? pages().find(p => pageIndex(p) === anchor.index) : pages()[0];
      if (box && !refit) box.scrollTop = 0;
      if (box && anchor && page) box.scrollTop = page.offsetTop + anchor.fraction * page.offsetHeight;
      const zoom = parseInt(document.querySelector("#sb-zoom-val")?.textContent, 10);
      const painted = page?.width && Math.round(Number(page.dataset.rhwpRenderedZoom) * 100) === zoom;
      stable = painted ? stable + 1 : 0;
      if (stable >= 3 || performance.now() >= deadline) {
        if (locked && painted && box) fitted = {viewport:box.clientWidth,
          width:page.offsetWidth,zoom:page.dataset.rhwpRenderedZoom};
        return port.postMessage(!!painted);
      }
      prepareFrame(ready);
    }
    prepareFrame(ready);
  }
  let savedView = null;
  let pending = null;
  let expiry;
  addEventListener("message", event => {
    if (event.source !== parent || event.origin !== "http://tauri.localhost") return;
    if (typeof event.data === "string" && event.data.startsWith("andomi-live-") && event.ports[0]) {
      event.stopImmediatePropagation();
      liveMessage(event.data.slice(12),event.ports[1]).catch(() => false)
        .then(ok => event.ports[0].postMessage(ok));
      return;
    }
    if (event.data === "andomi-remember-view" && event.ports[0]) {
      event.stopImmediatePropagation();
      const box = document.querySelector("#scroll-container");
      const page = box && pages().filter(p => p.offsetHeight &&
        p.offsetTop + p.offsetHeight > box.scrollTop).sort((a,b) => a.offsetTop - b.offsetTop)[0];
      savedView = page && {index:pageIndex(page), fraction:(box.scrollTop - page.offsetTop) / page.offsetHeight};
      return event.ports[0].postMessage(!!savedView);
    }
    // Keep private reply ports out of Studio’s editor handshake handler.
    if (["andomi-fit-width", "andomi-refit-width", "andomi-writing", "andomi-writing-body", "andomi-show-body"].includes(event.data)) {
      event.stopImmediatePropagation();
    }
    if (["andomi-fit-width", "andomi-refit-width"].includes(event.data) && event.ports[0]) {
      fitWidth(event.ports[0],event.data === "andomi-refit-width");
    } else if (event.data === "andomi-writing" && event.ports[0]) {
      writing(event.ports[0]);
    } else if (["andomi-writing-body", "andomi-show-body"].includes(event.data) && event.ports[0]) {
      // focusTarget brings the body into view but can leave part of the cover above it.
      const port = event.ports[0];
      const deadline = performance.now() + 4500;
      let stable = 0;
      const version = loadVersion;
      function alignBody() {
        if (version !== loadVersion || performance.now() >= deadline) return port.postMessage(false);
        const box = document.querySelector("#scroll-container");
        const pages = [...document.querySelectorAll(".document-page-canvas")];
        // Studio recycles canvases. Locate page two by its position in the
        // uniform A4 layout, even when the cover has already been unloaded.
        const body = pages.find(p => p.offsetHeight && p.offsetTop >= p.offsetHeight &&
          p.offsetTop < 2 * p.offsetHeight);
        if (box && !body) {
          // Virtualized pages are painted only near the viewport. A pending
          // focusTarget alone cannot make an unloaded page measurable.
          const cover = pages.find(p => p.offsetHeight && p.offsetTop < p.offsetHeight);
          if (cover) box.scrollTop = cover.offsetTop + cover.offsetHeight;
        }
        if (box && body) {
          const delta = body.getBoundingClientRect().top - box.getBoundingClientRect().top;
          const before = box.scrollTop;
          if (Math.abs(delta) > 1) box.scrollTop += delta;
          // At maximum scroll a tall window can leave a small gap above page two.
          if (before === box.scrollTop && (Math.abs(delta) <= 1 ||
              (delta > 0 && before + box.clientHeight >= box.scrollHeight - 1)) &&
              (locked ? body.dataset.rhwpRenderedZoom : boxes.get(body)?.length)) {
            if (++stable >= 3) {
              if (event.data === "andomi-writing-body") writing(port, body);
              else port.postMessage(true);
              return;
            }
            return prepareFrame(alignBody);
          }
        }
        stable = 0;
        prepareFrame(alignBody);
      }
      prepareFrame(alignBody);
    } else if (event.data === "andomi-before-apply") {
      try {
        clearTimeout(expiry);
        pending = snapshot();
        expiry = setTimeout(() => { pending = null; }, 10000);
      } catch { pending = null; }
      finally { event.ports[0]?.postMessage(true); }
    } else if (event.data === "andomi-applied" && pending) {
      clearTimeout(expiry);
      const before = pending;
      pending = null;
      let tries = 0;
      function paint() {
        try {
          if (!highlight(before) && ++tries < 8) setTimeout(paint, 70);
        } catch { /* Visual feedback is optional. */ }
      }
      requestAnimationFrame(() => requestAnimationFrame(paint));
    }
  });
}
