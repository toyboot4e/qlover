// Draws waves from the keys of each stroke behind the top page, which cross each other: every word
// has a pattern of its own. Also writes the word of each stroke in
// large dots, and lets its keys jump out of the clovers at the bottom, where all sorts live.
import { growClovers } from "./clovers.js";
import { drawPictures, invite, pictures } from "./leapers.js";
import {
  fragmentShader,
  lifeSeconds,
  maxClovers,
  maxLeaps,
  maxSources,
  sinkSeconds,
  vertexShader,
  wordCell,
  wordSeconds,
} from "./shaders.js";

// How much of the height of its place the letters take.
const fontPart = 0.95;
// Of a guest with a stroke of the page.
const guestChance = 0.6;
const maxPushes = 64;
const pushSeconds = 2.6;
// What jumps out of the clovers, in pixels and seconds.
const gravity = 900;
// Most jumps are low, and a few leave the screen.
const jumpSpeed = { least: 430, more: 950, rarity: 3 };
// The speed of a jump whose push is as high as that of a letter.
const pushSpeed = 480;
const driftSpeed = 150;
const turnSpeed = 1.8;
const burst = 12;
const secondMs = 1000;
// Where the textures are, after those of the words.
const units = { sheet: 2, clovers: 3 };
const maxRatio = 1.5;
const maxChannel = 255;
// Of a source and a color.
const components = 3;
// Two triangles that cover the canvas.
const corners = new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]);
const calm = matchMedia("(prefers-reduced-motion: reduce)");

function compile(gl, type, source) {
  const shader = gl.createShader(type);
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    console.error(gl.getShaderInfoLog(shader));
  }
  return shader;
}

class Ripples {
  constructor(canvas, gl) {
    this.canvas = canvas;
    this.gl = gl;
    this.sources = [];
    this.pushes = [];
    this.leaps = [];
    this.frame = undefined;
    this.written = Number.NEGATIVE_INFINITY;
    this.view = document.querySelector("[data-view]");
    const program = gl.createProgram();
    gl.attachShader(program, compile(gl, gl.VERTEX_SHADER, vertexShader));
    gl.attachShader(program, compile(gl, gl.FRAGMENT_SHADER, fragmentShader));
    gl.linkProgram(program);
    this.works = gl.getProgramParameter(program, gl.LINK_STATUS);
    if (!this.works) {
      return;
    }
    gl.useProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, corners, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(gl.getAttribLocation(program, "corner"));
    gl.vertexAttribPointer(gl.getAttribLocation(program, "corner"), 2, gl.FLOAT, false, 0, 0);
    this.word = document.createElement("canvas").getContext("2d");
    this.textures = [gl.createTexture(), gl.createTexture()];
    this.uniforms = Object.fromEntries(
      [
        "size",
        "ratio",
        "color",
        "sources",
        "view",
        "sheet",
        "leaps",
        "clovers",
        "gap",
        "wordAge",
        "lastInk",
        "word",
        "lastWord",
      ].map((name) => [name, gl.getUniformLocation(program, name)]),
    );
  }

  // Draws the pictures once, which every jump shows.
  load() {
    const { gl, uniforms } = this;
    const sheet = drawPictures();
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, sheet);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.uniform1i(uniforms.sheet, units.sheet);
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.uniform1i(uniforms.clovers, units.clovers);
  }

  stroke({ keys, isOwn, text, places }) {
    if (calm.matches || document.hidden) {
      return;
    }
    const born = performance.now();
    this.wave(keys, born);
    for (const place of places) {
      this.push(place, born, 1);
    }
    this.leapFrom({ keys, places, isOwn, born });
    this.resize();
    this.write(text, born);
    this.frame ??= requestAnimationFrame((now) => this.draw(now));
  }

  push(place, born, strength) {
    this.pushes = [...this.pushes, { place, born, strength }].slice(-maxPushes);
  }

  // Lets the keys of a stroke jump out where their letters are, all of them for the visitor.
  leapFrom({ keys, places, isOwn, born }) {
    const pressed = [...keys].map(({ dataset }, index) => ({
      picture: pictures.indexOf(dataset.steno.replace("-", "")),
      place: places[index],
    }));
    const chosen = Math.floor(Math.random() * pressed.length);
    for (const { picture, place } of pressed.filter((_, index) => isOwn || index === chosen)) {
      this.jump(place, born, picture);
    }
    if (Math.random() < guestChance) {
      this.jump(Math.random(), born, invite());
    }
  }

  // Lets something jump out of the clovers at a place from its left, 0, to its right, 1.
  jump(place, born, picture) {
    const speed = jumpSpeed.least + Math.random() ** jumpSpeed.rarity * jumpSpeed.more;
    const side = Math.random() * 2 - 1;
    this.leaps = [...this.leaps, { place, born, speed, side, picture }].slice(-maxLeaps);
    this.push(place, born, speed / pushSpeed);
  }

  // Many at once.
  think() {
    if (calm.matches) {
      return;
    }
    const born = performance.now();
    for (let index = 0; index < burst; index += 1) {
      this.jump((index + Math.random()) / burst, born, invite());
    }
    this.resize();
    this.frame ??= requestAnimationFrame((now) => this.draw(now));
  }

  // Moves what jumps, and pushes where they fall back into them.
  swim(now) {
    const { clientWidth, clientHeight } = this.canvas;
    const data = new Float32Array(maxLeaps * (components + 1)).fill(-1);
    const flying = [];
    for (const leap of this.leaps) {
      const age = Math.max(now - leap.born, 0) / secondMs;
      const x = leap.place * clientWidth + leap.side * driftSpeed * age;
      const height = leap.speed * age - (gravity * age * age) / 2;
      if (height < 0) {
        this.push(x / clientWidth, now, leap.speed / pushSpeed);
      } else {
        const turn = leap.side * turnSpeed * age;
        data.set([x, clientHeight - height, turn, leap.picture], flying.length * (components + 1));
        flying.push(leap);
      }
    }
    this.leaps = flying;
    this.gl.uniform4fv(this.uniforms.leaps, data);
  }

  grow(now) {
    const { gl, uniforms, canvas } = this;
    this.pushes = this.pushes.filter(({ born }) => now - born < pushSeconds * secondMs);
    const { gap, clovers } = growClovers(this.pushes, canvas.clientWidth, now / secondMs);
    gl.activeTexture(gl.TEXTURE3);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, maxClovers, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, clovers);
    gl.uniform1f(uniforms.gap, gap);
  }

  wave(keys, born) {
    for (const key of keys) {
      const { left, top, width, height } = key.getBoundingClientRect();
      this.sources.push({ x: left + width / 2, y: top + height / 2, born });
    }
    this.sources = this.sources.slice(-maxSources);
  }

  // The size and the theme change rarely, so a stroke is often enough.
  resize() {
    const { gl, canvas, uniforms } = this;
    const ratio = Math.min(devicePixelRatio, maxRatio);
    const { clientWidth, clientHeight } = canvas;
    const [width, height] = [Math.round(clientWidth * ratio), Math.round(clientHeight * ratio)];
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
      gl.viewport(0, 0, width, height);
    }
    gl.uniform2f(uniforms.size, clientWidth, height / ratio);
    gl.uniform1f(uniforms.ratio, ratio);
    const color = getComputedStyle(canvas)
      .color.match(/[\d.]+/gu)
      .slice(0, components);
    gl.uniform3fv(
      uniforms.color,
      color.map((channel) => Number(channel) / maxChannel),
    );
  }

  // Draws a word with a pixel for each dot.
  write(text, born) {
    const { gl, word, uniforms } = this;
    const { width, height } = this.view.getBoundingClientRect();
    word.canvas.width = Math.ceil(width / wordCell);
    word.canvas.height = Math.ceil(height / wordCell);
    const fontOf = (pixels) => `800 ${pixels}px system-ui, sans-serif`;
    const size = height * fontPart;
    word.font = fontOf(size);
    const fitting = Math.min(1, width / word.measureText(text).width);
    word.scale(1 / wordCell, 1 / wordCell);
    word.font = fontOf(size * fitting);
    word.textBaseline = "middle";
    word.fillText(text, 0, height / 2);
    this.textures.reverse();
    for (const [unit, name] of ["word", "lastWord"].entries()) {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, this.textures[unit]);
      gl.uniform1i(uniforms[name], unit);
    }
    gl.activeTexture(gl.TEXTURE0);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, word.canvas);
    for (const [name, value] of [
      [gl.TEXTURE_MIN_FILTER, gl.NEAREST],
      [gl.TEXTURE_MAG_FILTER, gl.NEAREST],
      [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE],
      [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
    ]) {
      gl.texParameteri(gl.TEXTURE_2D, name, value);
    }
    // What the last word still has, if it has not sunk yet.
    const left = wordSeconds - (born - this.written) / secondMs;
    gl.uniform1f(uniforms.lastInk, Math.min(Math.max(left / sinkSeconds, 0), 1));
    this.written = born;
  }

  draw(now) {
    this.sources = this.sources.filter(({ born }) => now - born < lifeSeconds * secondMs);
    const data = new Float32Array(maxSources * components).fill(-1);
    for (const [index, { x, y, born }] of this.sources.entries()) {
      data.set([x, y, Math.max(now - born, 0) / secondMs], index * components);
    }
    this.gl.uniform3fv(this.uniforms.sources, data);
    this.swim(now);
    this.grow(now);
    // Touch screens scroll the page over the canvas.
    const { left, top, width, height } = this.view.getBoundingClientRect();
    this.gl.uniform4f(this.uniforms.view, left, top, width, height);
    const age = Math.max(now - this.written, 0) / secondMs;
    this.gl.uniform1f(this.uniforms.wordAge, age);
    this.gl.drawArrays(this.gl.TRIANGLE_STRIP, 0, corners.length / 2);
    this.frame = undefined;
    if (age < wordSeconds || this.leaps.length > 0 || this.pushes.length > 0) {
      this.frame = requestAnimationFrame((next) => this.draw(next));
    }
  }
}

const surface = document.querySelector("[data-ripples]");
const context = surface.getContext("webgl", { antialias: false, powerPreference: "low-power" });
if (context !== null) {
  const ripples = new Ripples(surface, context);
  if (ripples.works) {
    ripples.load();
    document.addEventListener("stroke", ({ detail }) => ripples.stroke(detail));
    document.querySelector("[data-think]").addEventListener("click", () => ripples.think());
  }
}
