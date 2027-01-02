// The pictures of the guests of `meadow.js`.
import { guestPictures } from "./moves.js";

const texels = 64;
// How much of its place a picture takes.
const picturePart = 0.9;

// The pictures side by side, of which the shader shows one for each guest.
export function drawPictures() {
  const context = document.createElement("canvas").getContext("2d");
  context.canvas.width = texels * guestPictures.length;
  context.canvas.height = texels;
  context.font = `${texels * picturePart}px system-ui, sans-serif`;
  context.textAlign = "center";
  context.textBaseline = "middle";
  for (const [index, picture] of guestPictures.entries()) {
    context.fillText(picture, (index + 1 / 2) * texels, texels / 2);
  }
  return context.canvas;
}
