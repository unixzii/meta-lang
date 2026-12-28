const grays = Array.from({ length: 256 }, (_, i) => `rgb(${i} ${i} ${i})`);
const color = gray => grays[Math.round(gray * 255)];
const snap = v => Math.round(v * devicePixelRatio) / devicePixelRatio;

function createSurface(ctx) {
  const style = getComputedStyle(ctx.canvas);
  const monoFont = style.getPropertyValue("--font-mono") || "Menlo, monospace";
  const sansFont = style.getPropertyValue("--font-sans") || "Helvetica, sans-serif";
  return {
    rect(x, y, w, h, gray) {
      ctx.fillStyle = color(gray);
      ctx.fillRect(snap(x), snap(y), snap(x + w) - snap(x), snap(y + h) - snap(y));
    },
    line(x, y, x2, y2, width, gray) {
      ctx.strokeStyle = color(gray);
      ctx.lineWidth = width;
      ctx.beginPath();
      ctx.moveTo(x, y);
      ctx.lineTo(x2, y2);
      ctx.stroke();
    },
    circle(x, y, radius, gray) {
      ctx.fillStyle = color(gray);
      ctx.beginPath();
      ctx.arc(x, y, radius, 0, Math.PI * 2);
      ctx.fill();
    },
    text(value, x, y, size, mono, anchor, gray) {
      ctx.fillStyle = color(gray);
      ctx.font = mono ? `500 ${size}px ${monoFont}` : `700 ${size}px ${sansFont}`;
      ctx.letterSpacing = mono ? "0.07em" : "-0.045em";
      ctx.textAlign = anchor === 0 ? "left" : anchor === 1 ? "right" : "center";
      ctx.textBaseline = "middle";
      ctx.fillText(value, x, y);
    },
  };
}

export function mountRasterizer(canvas, scene) {
  const ctx = canvas.getContext("2d", { alpha: false });
  const surface = createSurface(ctx);
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) scene.togglePause();

  // Defer touch taps until release so scrolling through the demo never
  // changes a glyph or resolution. Only a drag on a point owns the gesture.
  canvas.onpointerdown = e => {
    if (!e.isPrimary || e.button !== 0) return;
    canvas.setPointerCapture(e.pointerId);
    scene.onPointerMove(e.offsetX, e.offsetY);
    if (e.pointerType !== "touch" || scene.cursor() === "grab") {
      scene.onPointerDown(e.offsetX, e.offsetY);
    }
  };
  canvas.addEventListener("touchstart", e => {
    if (scene.cursor() === "grabbing" && e.cancelable) e.preventDefault();
  }, { passive: false });
  canvas.onpointermove = e => {
    if (e.isPrimary) scene.onPointerMove(e.offsetX, e.offsetY);
  };
  canvas.onpointerup = e => {
    if (!e.isPrimary || e.button !== 0) return;
    if (e.pointerType === "touch" && scene.cursor() !== "grabbing") {
      scene.onPointerDown(e.offsetX, e.offsetY);
    }
    scene.onPointerUp(e.offsetX, e.offsetY);
  };
  canvas.onpointercancel = e => {
    if (e.isPrimary) scene.onPointerCancel();
  };
  canvas.onpointerleave = e => {
    if (e.isPrimary) scene.onPointerLeave();
  };
  canvas.ondblclick = e => scene.onDoubleClick(e.offsetX, e.offsetY);

  let last, frameId;
  function frame(now) {
    const w = canvas.clientWidth, h = canvas.clientHeight;
    const dpr = devicePixelRatio;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.lineCap = "round";
    }
    scene.step((now - last) / 1000);
    last = now;
    scene.render(surface, w, h);
    canvas.style.cursor = scene.cursor();
    frameId = requestAnimationFrame(frame);
  }

  new IntersectionObserver(([entry]) => {
    cancelAnimationFrame(frameId);
    if (entry.isIntersecting) {
      last = performance.now();
      frameId = requestAnimationFrame(frame);
    }
  }).observe(canvas);
}
