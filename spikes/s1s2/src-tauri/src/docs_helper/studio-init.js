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
