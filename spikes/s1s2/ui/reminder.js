"use strict";
const finish = open => window.__TAURI__.core.invoke("reminder_finish", {open});
// Confirm the button has had a visible frame before recording delivery.
requestAnimationFrame(() => requestAnimationFrame(() => {
  if (!document.hidden && document.querySelector("button").getBoundingClientRect().width > 0)
    window.__TAURI__.core.invoke("reminder_ready");
}));
const timer = setTimeout(() => finish(false), 8000);
document.querySelector("button").onclick = () => {
  clearTimeout(timer);
  finish(true);
};
