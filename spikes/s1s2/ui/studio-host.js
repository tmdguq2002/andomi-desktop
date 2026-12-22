// Only the host initiates requests. No window message is mapped to a Tauri command.
import { EditorTransport } from "./editor/transport.js";
import { RhwpEditor } from "./editor/index.js";

const methods = new Set([
  "ready",
  "loadFile",
  "exportHwpx",
  "exportHwp",
  "notifySaved",
  "getDocumentState",
  "getSelectionContext",
  "focusTarget",
  "applyTextCommand",
  "revertTextCommand",
]);

class StudioPort extends EditorTransport {
  _useLegacy() {
    this.destroy();
  }
  request(method, params) {
    if (!methods.has(method)) throw new Error("unsupported");
    return super.request(method, params);
  }
}

export async function connectStudio(container) {
  const url = "http://studio.localhost/index.html?chrome=embed&renderer=canvas2d";
  const frame = document.createElement("iframe");
  frame.title = "한글 문서 편집기";
  frame.sandbox = "allow-scripts allow-same-origin";
  // Studio restores the caret after host menu actions and document loads.
  frame.allow = "focus-without-user-activation http://studio.localhost";
  frame.src = url;
  const port = new StudioPort(frame, url, { handshakeTimeoutMs: 5000 });
  try {
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("studio_timeout")), 20000);
      frame.onload = () => {
        clearTimeout(timer);
        resolve();
      };
      container.append(frame);
    });
    await port.connect();
    const editor = new RhwpEditor(frame, port);
    await editor._waitReady();
    return editor;
  } catch (error) {
    port.destroy();
    frame.remove();
    throw error;
  }
}
