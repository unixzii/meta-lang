import { Rasterizer } from "./generated/Rasterizer.mjs";
import { mountRasterizer } from "./generated/canvas.mjs";

const scene = new Rasterizer();
const playback = document.getElementById("demo-playback");
mountRasterizer(document.getElementById("demo-stage"), scene);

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

// Font loading can change the height of the stacked code panes above the demo.
if (location.hash === "#demo" && matchMedia("(max-width: 820px)").matches) {
  document.fonts.ready.then(() => {
    if (location.hash === "#demo" && !navigator.userActivation.hasBeenActive) {
      document.getElementById("demo").scrollIntoView({ behavior: "instant" });
    }
  });
}
