import { Rasterizer } from "./generated/Rasterizer.mjs";
import { mountRasterizer } from "./generated/canvas.mjs";
import { StreamParser } from "./generated/Streamark.mjs";
import { mountStreamark } from "./generated/player.mjs";

const scene = new Rasterizer();
const playback = document.getElementById("demo-playback");
const canvas = document.getElementById("demo-stage");
mountRasterizer(canvas, scene);

function updatePlayback() {
  const paused = scene.isPaused();
  playback.classList.toggle("is-paused", paused);
  playback.querySelector("span").textContent = paused ? "PLAY" : "PAUSE";
}

playback.addEventListener("click", () => {
  scene.togglePause();
  updatePlayback();
});
document.getElementById("demo-reset").addEventListener("click", () => scene.reset());
updatePlayback();

const runway = document.getElementById("demo");
const stage = runway.querySelector(".demo");
const topbar = document.querySelector(".topbar");
const stream = document.getElementById("stream-stage");
const rasterControls = document.getElementById("raster-controls");
const streamControls = document.getElementById("stream-controls");
const jumps = runway.querySelectorAll(".demo-jump");
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
let player;
let selected;
let onScreen = false;

function updateDemo() {
  // Keep the pinned stage at each endpoint, with the same upward wipe as Output.
  const top = topbar.offsetHeight;
  const distance = runway.offsetHeight - stage.offsetHeight;
  const progress = (top - runway.getBoundingClientRect().top) / distance;
  const next = progress >= 0.5;
  const wipe = reducedMotion.matches ? Number(next) : Math.max(0, Math.min(1, (progress - 0.38) / 0.24));
  stream.style.clipPath = `inset(${(1 - wipe) * 100}% 0 0)`;
  if (canvas.hidden !== (wipe === 1)) canvas.hidden = wipe === 1;

  if (next !== selected) {
    selected = next;
    canvas.inert = selected;
    stream.inert = !selected;
    rasterControls.hidden = selected;
    streamControls.hidden = !selected;
    const [current, other] = selected ? [jumps[1], jumps[0]] : jumps;
    current.setAttribute("aria-current", "step");
    other.removeAttribute("aria-current");
    player?.setVisible(selected && onScreen);
  }
}

new IntersectionObserver(([entry]) => {
  onScreen = entry.intersectionRatio >= 0.25;
  player?.setVisible(selected && onScreen);
}, { threshold: 0.25 }).observe(stage);

window.addEventListener("scroll", updateDemo, { passive: true });
window.addEventListener("resize", updateDemo);
reducedMotion.addEventListener("change", updateDemo);
updateDemo();

// Font loading can change the height of the stacked code panes above the demo.
if (["#demo", "#streamark"].includes(location.hash)) {
  const anchor = document.getElementById(location.hash.slice(1));
  document.fonts.ready.then(() => {
    if (location.hash === "#" + anchor.id && !navigator.userActivation?.hasBeenActive) {
      anchor.scrollIntoView({ behavior: "instant" });
    }
  });
}

try {
  const tour = await fetch("./generated/language-tour.md");
  if (!tour.ok) throw new Error(tour.statusText);
  player = mountStreamark(stream, streamControls, StreamParser, await tour.text());
  player.setVisible(selected && onScreen);
} catch (error) {
  stream.textContent = "Unable to load the language tour.";
  streamControls.inert = true;
  console.error(error);
}
