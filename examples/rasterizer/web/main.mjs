import { Rasterizer } from "./gen/Rasterizer.mjs";
import { mountRasterizer } from "./canvas.mjs";

const scene = new Rasterizer();
mountRasterizer(document.querySelector("canvas"), scene);

window.onkeydown = e => {
  if (e.code === "Space" && !e.repeat) scene.togglePause();
  if (e.code === "KeyR") scene.reset();
};
