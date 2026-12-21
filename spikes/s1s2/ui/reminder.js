"use strict";
const finish = open => window.__TAURI__.core.invoke("reminder_finish", {open});
const timer = setTimeout(() => finish(false), 8000);
document.querySelector("button").onclick = () => {
  clearTimeout(timer);
  finish(true);
};
