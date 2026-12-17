"use strict";
const pet = document.getElementById("pet");
const {invoke} = window.__TAURI__.core;
let press;
function release() { press = undefined; }
function moved(e) {
  return Math.hypot(e.clientX - press.x, e.clientY - press.y) > 5;
}
pet.onpointerdown = e => {
  if (e.button || !e.isPrimary) return;
  press = {id:e.pointerId, x:e.clientX, y:e.clientY};
  pet.setPointerCapture(e.pointerId);
};
pet.onpointermove = e => {
  if (press?.id !== e.pointerId || !moved(e)) return;
  release();
  pet.releasePointerCapture(e.pointerId);
  if (e.buttons & 1) invoke("spike_begin_move").catch(release);
};
pet.onpointerup = e => {
  if (press?.id !== e.pointerId) return;
  if (!e.button && !moved(e)) invoke("trial_show").catch(release);
  release();
};
pet.onpointercancel = pet.onlostpointercapture = window.onblur = release;
// Keyboard and assistive activation has no pointer press.
pet.onclick = e => {
  if (!e.detail && !e.pointerType) invoke("trial_show").catch(release);
};
