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

  // Scan just the first visible page at CSS resolution. Horizontal ink
  // bands work for ordinary lines as well as covers and bordered tables.
  function writingLines(page, r, height) {
    const canvas = document.createElement("canvas");
    const w = canvas.width = Math.min(2560, Math.ceil(r.width));
    const h = canvas.height = Math.min(1600, Math.ceil(height));
    const ctx = canvas.getContext("2d");
    ctx.drawImage(page, 0, 0, r.width, r.height);
    const {data} = ctx.getImageData(0, 0, w, h);
    const lines = [];
    for (let y = 2; y < h; y++) {
      let left = w, right = 0, ink = 0;
      for (let x = 3; x < w - 3; x++) {
        const i = 4 * (y * w + x);
        if (data[i+3] > 80 && Math.min(data[i], data[i+1], data[i+2]) < 210) {
          ink++;
          left = Math.min(x, left);
          right = x;
        }
      }
      // Ignore isolated vertical borders between text rows.
      if (ink < 4 || right - left < 3) continue;
      const last = lines.at(-1);
      if (!last || y > last.end + 3 || y - last.y >= 30) {
        if (lines.length === 10) break;
        lines.push({left, right, y, end:y});
      } else {
        last.left = Math.min(left, last.left);
        last.right = Math.max(right, last.right);
        last.end = y;
      }
    }
    return lines;
  }

  function writing(port) {
    let tries = 0;
    function start() {
      try {
        const page = document.querySelector(".document-page-canvas");
        const r = page?.getBoundingClientRect();
        const viewport = document.querySelector("#scroll-container")?.getBoundingClientRect();
        const height = r ? Math.min(r.bottom, viewport?.bottom ?? innerHeight) - r.top : 0;
        const lines = r?.width && r.top >= 0 && height > 0
          ? writingLines(page, r, height) : [];
        if (!lines.length) {
          if (++tries < 12) requestAnimationFrame(start);
          return;
        }
        const mask = document.createElement("div");
        mask.className = "andomi-writing";
        mask.style.cssText = `position:fixed;pointer-events:none;z-index:2147483646;
          left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${height}px;background:white`;
        const pen = document.createElement("span");
        pen.textContent = "↖ 안도미";
        // Fall back to Studio's bundled face on systems without Korean fonts.
        document.fonts.add(new FontFace("AndomiLabel", "url(/fonts/Pretendard-Bold.woff2)", {weight:"700"}));
        pen.style.cssText = "position:fixed;pointer-events:none;z-index:2147483647;white-space:nowrap;background:#6235b6;color:white;border-radius:8px;padding:4px 8px;font:bold 13px 'Malgun Gothic',AndomiLabel,sans-serif";
        const events = ["scroll","resize","pointerdown","keydown","wheel"];
        const stop = () => {
          mask.remove();
          pen.remove();
          for (const name of events) removeEventListener(name, stop, true);
        };
        const duration = Math.min(2700, 950 + lines.length * 190);
        let begin;
        function draw(now) {
          if (!mask.isConnected) return;
          begin ??= now;
          const step = Math.max(0, now - begin - 120) * lines.length / duration;
          if (step >= lines.length) return stop();
          const {left,right,y,end} = lines[Math.floor(step)];
          const x = left + (right-left+2) * (step % 1);
          mask.style.clipPath = `polygon(${x}px ${y}px,100% ${y}px,100% 100%,0 100%,0 ${end+1}px,${x}px ${end+1}px)`;
          pen.style.left = Math.min(innerWidth-85, Math.max(0,r.left+x)) + "px";
          pen.style.top = Math.min(r.top+height-28,r.top+end+2) + "px";
          requestAnimationFrame(draw);
        }
        for (const name of events) addEventListener(name, stop, true);
        document.body.append(mask, pen);
        setTimeout(stop, duration + 700);
        requestAnimationFrame(draw);
        port.postMessage(true);
      } catch { /* The original canvas stays intact. */ }
    }
    requestAnimationFrame(start);
  }

  let pending = null;
  let expiry;
  addEventListener("message", event => {
    if (event.source !== parent || event.origin !== "http://tauri.localhost") return;
    if (event.data === "andomi-writing" && event.ports[0]) {
      writing(event.ports[0]);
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
