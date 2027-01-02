// The field of `ripple.js`: how high each clover is, and where it leans.
import { cloverGap, maxClovers } from "./shaders.js";

// The wind, which every clover answers a little differently.
const wind = { lean: 4, length: 420, speed: 0.7 };
const flutter = { lean: 1.6, speed: 1.5 };
// What jumps out shakes those around it.
const rustle = { lean: 5, width: 42, speed: 11, fades: 2.6 };
const cloverHeight = { least: 24, more: 46 };
// One clover in so many has four leaves.
const luckyEvery = 37;
const luckyPlace = 30;
const maxByte = 255;
const halfByte = 128;
const secondMs = 1000;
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
export function growClovers(pushes, fieldWidth, seconds) {
  const gap = Math.max(cloverGap, fieldWidth / (maxClovers - 2));
  const shaken = pushes.map(({ place, born, strength }) => {
    const age = Math.max(seconds - born / secondMs, 0);
    const force = strength * Math.exp(-rustle.fades * age) * Math.sin(rustle.speed * age);
    return { from: place * fieldWidth, force };
  });
  const clovers = new Uint8Array(maxClovers * channels);
  for (let index = 0; index < maxClovers; index += 1) {
    const x = (index + 1 / 2) * gap;
    const chance = chanceOf(index);
    const height = cloverHeight.least + chance * cloverHeight.more;
    let lean =
      wind.lean * (1 + Math.sin(x / wind.length - seconds * wind.speed)) +
      flutter.lean * Math.sin(seconds * flutter.speed + chance * Math.PI * 2);
    for (const { from, force } of shaken) {
      lean += rustle.lean * force * Math.exp(-(((x - from) / rustle.width) ** 2));
    }
    let leaf = ((chance * seed.leaf) % 1) * usualLeaf;
    if (index % luckyEvery === luckyPlace) {
      leaf = 1;
    }
    clovers.set(
      [height, halfByte + lean * 2, leaf * maxByte, maxByte].map((value) => toByte(value)),
      index * channels,
    );
  }
  return { gap, clovers };
}
