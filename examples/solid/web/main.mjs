// Minimal Web Canvas host (~45 lines). Zero UI chrome; 100% logic lives in Meta.

import { SolidScene } from "./gen/Solid.mjs";

const canvas = document.getElementById("stage");
const ctx = canvas.getContext("2d");
const scene = new SolidScene();

let width = 1;
let height = 1;

function resize() {
  width = window.innerWidth;
  height = window.innerHeight;
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
}
window.addEventListener("resize", resize);
resize();

const surface = {
  clear() {
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, width, height);
    ctx.fillStyle = "#0a0a0a";
  },
  fillRect(x, y, w, h) {
    ctx.fillRect(x, y, w, h);
  },
};

canvas.addEventListener("pointermove", (e) => scene.onPointerMove(e.clientX, e.clientY));
canvas.addEventListener("pointerdown", (e) => {
  canvas.setPointerCapture(e.pointerId);
  scene.onPointerDown(e.clientX, e.clientY);
});
canvas.addEventListener("pointerup", (e) => scene.onPointerUp(e.clientX, e.clientY));
canvas.addEventListener("pointerleave", () => scene.onPointerLeave());

let last = performance.now();
function tick(now) {
  scene.step((now - last) / 1000);
  last = now;
  scene.render(surface, width, height);
  requestAnimationFrame(tick);
}
requestAnimationFrame(tick);
