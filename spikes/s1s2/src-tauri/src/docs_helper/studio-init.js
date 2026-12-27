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
    layer.style.cssText = `position:fixed;pointer-events:none;z-index:2147483646;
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
  let safety;
  function capture() {
    if (proto.fillText !== fillText && proto.fillText !== paint) return;
    if (proto.clearRect !== clearRect && proto.clearRect !== clear) return;
    proto.fillText = paint;
    proto.clearRect = clear;
    clearTimeout(safety);
    safety = setTimeout(release, 15000);
  }
  function release() {
    if (proto.fillText === paint) proto.fillText = fillText;
    if (proto.clearRect === clear) proto.clearRect = clearRect;
  }
  capture();

  // Split at line breaks and cell gaps. Leave table rules, fills and
  // pictures in place. Work in backing pixels until positioning the caret.
  function runsFor(page, r, viewport) {
    const sx = r.width / page.width, sy = r.height / page.height;
    const runs = [];
    for (const box of boxes.get(page) ?? []) {
      if (r.left + box.left*sx < viewport.left || r.left + box.right*sx > viewport.right ||
          r.top + box.top*sy < viewport.top || r.top + box.bottom*sy > viewport.bottom) continue;
      const prev = runs.at(-1)?.at(-1);
      if (!prev || Math.abs(box.baseline-prev.baseline)*sy > 2 ||
          box.left < prev.left || box.left-prev.right > Math.max(12/sx,box.bottom-box.top)) {
        runs.push([]);
      }
      runs.at(-1).push(box);
    }
    return runs;
  }

  function writing(port, bodyPage) {
    let tries = 0, stopped = false, mask, shownAt;
    const events = ["scroll","resize","pointerdown","keydown","wheel","beforeinput","compositionstart"];
    const opened = performance.now();
    function stop(event) {
      if (["scroll","resize"].includes(event?.type) && performance.now() - (shownAt ?? opened) < 300) return;
      if (stopped) return;
      if (shownAt != null) console.info("stage=motion ms=" + Math.round(performance.now() - shownAt));
      if (!mask) port.postMessage(false);
      stopped = true;
      release();
      mask?.remove();
      for (const name of events) removeEventListener(name, stop, true);
    }
    function start() {
      if (stopped) return;
      try {
        const viewport = document.querySelector("#scroll-container")?.getBoundingClientRect();
        const page = bodyPage ?? document.querySelector(".document-page-canvas");
        const r = page?.getBoundingClientRect();
        const runs = r?.width && viewport ? runsFor(page,r,viewport) : [];
        if (!runs.length) {
          if (++tries < 15) requestAnimationFrame(start);
          else stop();
          return;
        }
        release();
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
        mask = document.createElement("div");
        mask.className = "andomi-writing";
        mask.style.cssText = `position:fixed;pointer-events:none;z-index:2147483646;
          left:${r.left+left*sx}px;top:${r.top+top*sy}px;width:${w*sx}px;height:${h*sy}px`;
        const cover = document.createElement("canvas");
        cover.width = w;
        cover.height = h;
        cover.style.cssText = "display:block;width:100%;height:100%";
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
        // Balance whole runs across simultaneous carets.
        const lanes = Array.from({length:Math.min(runs.length,Math.min(6,Math.max(3,Math.ceil(glyphs.length/45))))}, (_, index) => {
          const pen = document.createElement("span");
          pen.style.cssText = "position:absolute;width:2px;background:#7533eb;pointer-events:none";
          const arrow = document.createElement("i");
          const color = ["#1865ce","#d34b20","#008272","#b42d73","#956500","#404aad"][index];
          arrow.style.cssText = `position:absolute;left:2px;top:85%;width:13px;height:17px;background:${color};
            clip-path:polygon(0 0,100% 60%,57% 63%,82% 94%,62% 100%,38% 69%,6% 92%)`;
          pen.append(arrow);
          mask.append(pen);
          return {pen, letters:[], shown:0};
        });
        for (const run of runs) {
          const lane = lanes.reduce((a,b) => a.letters.length <= b.letters.length ? a : b);
          lane.letters.push(...run);
        }
        const longest = Math.max(...lanes.map(l => l.letters.length));
        const duration = Math.min(3600,Math.max(2200,longest*24));
        let begin;
        function draw(now) {
          if (stopped) return;
          begin ??= now;
          const elapsed = now-begin;
          if (elapsed >= duration+100) return stop();
          for (const lane of lanes) {
            const {letters,pen} = lane;
            const count = Math.min(letters.length,1+Math.floor(elapsed*letters.length/duration));
            while (lane.shown < count) {
              const g = letters[lane.shown++];
              ctx.clearRect(g.left-left,g.top-top,g.right-g.left,g.bottom-g.top);
            }
            const g = letters[count-1];
            pen.style.left = (g.inkRight-left)*sx+"px";
            pen.style.top = (g.top-top)*sy+"px";
            pen.style.height = Math.max(3,(g.bottom-g.top)*sy)+"px";
          }
          requestAnimationFrame(draw);
        }
        document.body.append(mask);
        shownAt = performance.now();
        setTimeout(stop,duration+700);
        requestAnimationFrame(draw);
        port.postMessage(true);
      } catch { stop(); }
    }
    for (const name of events) addEventListener(name, stop, true);
    requestAnimationFrame(start);
  }

  // Generated documents use a uniform A4 layout. Studio recycles canvases.
  const pages = () => [...document.querySelectorAll(".document-page-canvas")];
  const pageIndex = p => Math.round(p.offsetTop / p.offsetHeight);
  let savedView = null;
  let pending = null;
  let expiry;
  addEventListener("message", event => {
    if (event.source !== parent || event.origin !== "http://tauri.localhost") return;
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
      // Ask Studio to rerasterize at the available width. CSS scaling would
      // stretch the old bitmap and leave the editor's caret at the old zoom.
      const port = event.ports[0];
      const fit = document.querySelector("#sb-zoom-fit-width");
      if (!fit) return port.postMessage(false);
      const box = document.querySelector("#scroll-container");
      const refit = event.data === "andomi-refit-width";
      // A long draft can outlive the initial 15s hook while the editor is blank.
      if (!refit) capture();
      const anchor = refit && savedView;
      savedView = null;
      fit.click();
      const deadline = performance.now() + 1200;
      let stable = 0;
      function ready() {
        const page = anchor ? pages().find(p => pageIndex(p) === anchor.index) : pages()[0];
        if (box && !refit) box.scrollTop = 0;
        if (box && anchor && page) box.scrollTop = page.offsetTop + anchor.fraction * page.offsetHeight;
        const zoom = parseInt(document.querySelector("#sb-zoom-val")?.textContent, 10);
        const painted = page?.width && Math.round(Number(page.dataset.rhwpRenderedZoom) * 100) === zoom;
        stable = painted ? stable + 1 : 0;
        if (stable >= 3 || performance.now() >= deadline) return port.postMessage(!!painted);
        requestAnimationFrame(ready);
      }
      requestAnimationFrame(ready);
    } else if (event.data === "andomi-writing" && event.ports[0]) {
      writing(event.ports[0]);
    } else if (["andomi-writing-body", "andomi-show-body"].includes(event.data) && event.ports[0]) {
      // focusTarget brings the body into view but can leave part of the cover above it.
      const port = event.ports[0];
      const deadline = performance.now() + 4500;
      let stable = 0;
      function alignBody() {
        if (performance.now() >= deadline) return port.postMessage(false);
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
              boxes.get(body)?.length) {
            if (++stable >= 3) {
              if (event.data === "andomi-writing-body") writing(port, body);
              else port.postMessage(true);
              return;
            }
            return requestAnimationFrame(alignBody);
          }
        }
        stable = 0;
        requestAnimationFrame(alignBody);
      }
      requestAnimationFrame(alignBody);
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
