// The field of `meadow.js`: how high each clover is, and where it leans.
import { cloverGap, leanSteps, maxClovers } from "./shaders.js";

// The wind, which every clover answers a little differently.
const wind = { lean: 2.8, length: 420, speed: 0.55 };
const flutter = { lean: 0.9, speed: 1.1 };
const cloverHeight = { least: 24, more: 46 };
// One clover in so many has four leaves.
const luckyEvery = 37;
const luckyPlace = 30;
const maxByte = 255;
const halfByte = 128;
const channels = 4;
const usualLeaf = 0.8;
// As good as random, but the same in every frame.
const seed = { angle: 127.1, size: 43_758.5, leaf: 7 };

function chanceOf(index) {
  return Math.abs(Math.sin((index + 1) * seed.angle) * seed.size) % 1;
}

function toByte(value) {
  return Math.round(Math.min(Math.max(value, 0), maxByte));
}

// Returns a pixel for each clover, as the shader reads them, and how far they are apart.
export function growClovers(fieldWidth, seconds) {
  const gap = Math.max(cloverGap, fieldWidth / (maxClovers - 2));
  const clovers = new Uint8Array(maxClovers * channels);
  for (let index = 0; index < maxClovers; index += 1) {
    const x = (index + 1 / 2) * gap;
    const chance = chanceOf(index);
    const height = cloverHeight.least + chance * cloverHeight.more;
    const lean =
      wind.lean * (1 + Math.sin(x / wind.length - seconds * wind.speed)) +
      flutter.lean * Math.sin(seconds * flutter.speed + chance * Math.PI * 2);
    let leaf = ((chance * seed.leaf) % 1) * usualLeaf;
    if (index % luckyEvery === luckyPlace) {
      leaf = 1;
    }
    clovers.set(
      [height, halfByte + lean * leanSteps, leaf * maxByte, maxByte].map((value) => toByte(value)),
      index * channels,
    );
  }
  return { gap, clovers };
}
