(() => {
  // Keep direct Studio navigation and every other fetch unchanged.
  if (parent !== self) {
    const nativeFetch = window.fetch;
    const asset = new URL("./assets/__RHWP_WASM__", location.href);
    window.fetch = async (input, options) => {
      if (!(input instanceof URL) || input.href !== asset.href || options)
        return nativeFetch(input, options);
      const {port1, port2} = new MessageChannel();
      const blob = await new Promise(resolve => {
        const timer = setTimeout(() => resolve(null), 30000);
        port1.onmessage = event => {
          clearTimeout(timer);
          resolve(event.data);
        };
        parent.postMessage("hwpx-wasm", asset.origin, [port2]);
      });
      port1.close();
      return blob ? new Response(blob) : nativeFetch(input);
    };
  }
  // Opaque sandbox origins have no persistent Web Storage.
  for (const name of ["localStorage", "sessionStorage"]) {
    const items = new Map();
    Object.defineProperty(window, name, {value: {
      get length() { return items.size; },
      key: index => [...items.keys()][index] ?? null,
      getItem: key => items.get(String(key)) ?? null,
      setItem: (key, value) => items.set(String(key), String(value)),
      removeItem: key => items.delete(String(key)),
      clear: () => items.clear(),
    }});
  }
  const style = document.createElement("style");
  style.textContent = '[data-menu="file"], [data-cmd^="file:"]:not([data-cmd="file:page-setup"]) {display:none!important}';
  document.head.append(style);
  addEventListener("keydown", event => {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    const key = event.key.toLowerCase();
    if (!["s","o","p","n"].includes(key)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (key === "s" && !event.repeat && parent !== self)
      parent.postMessage("hwpx-save", location.origin);
  }, true);
})();
