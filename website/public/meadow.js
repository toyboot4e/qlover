// Draws the clovers at the bottom of every page, and the guests in them.
// Where there is a tape, also writes the word of each stroke in large dots.
import { growClovers } from "./clovers.js";
import { guestAt, guestPictures, startCrowd, startGuest } from "./moves.js";
import { drawPictures } from "./pictures.js";
import {
  fragmentShader,
  maxClovers,
  maxGuests,
  sinkSeconds,
  vertexShader,
  wordCell,
  wordSeconds,
} from "./shaders.js";

// How much of the height of its place the letters take.
const fontPart = 0.95;
// How often a guest may come.
const guestMs = 900;
// How often the clovers alone move, which are slow.
const restMs = 50;
const crowd = 10;
// How high the clovers get.
const fieldHeight = 110;
const secondMs = 1000;
// Where the textures are, after those of the words.
const units = { sheet: 2, clovers: 3 };
const maxRatio = 1.5;
const maxChannel = 255;
// Of a color.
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

// The guests of the page before, which go on where they were.
function guestsBefore() {
  const guests = JSON.parse(sessionStorage.getItem("guests") ?? "[]");
  for (const guest of guests) {
    guest.born -= performance.timeOrigin;
  }
  // biome-ignore lint/nursery/noUnsafeReturn: only this script writes them
  return guests;
}

class Meadow {
  constructor(canvas, gl) {
    this.canvas = canvas;
    this.gl = gl;
    this.guests = guestsBefore();
    this.guestDue = 0;
    this.drawn = Number.NEGATIVE_INFINITY;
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
        "view",
        "sheet",
        "guests",
        "guestSizes",
        "clovers",
        "gap",
        "wordAge",
        "lastInk",
        "word",
        "lastWord",
      ].map((name) => [name, gl.getUniformLocation(program, name)]),
    );
  }

  // Draws the pictures once, of which each guest shows one.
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

  stroke({ text }) {
    if (calm.matches || document.hidden) {
      return;
    }
    const born = performance.now();
    this.write(text, born);
  }

  // Lets many come at once.
  think() {
    if (calm.matches) {
      return;
    }
    const born = performance.now();
    this.guests = [...this.guests, ...startCrowd(crowd, born)].slice(-maxGuests);
  }

  move(now) {
    if (!calm.matches && now > this.guestDue) {
      this.guestDue = now + guestMs;
      this.guests = [...this.guests, ...startGuest(this.guests, now)];
    }
    const { clientWidth: width, clientHeight: height } = this.canvas;
    const data = new Float32Array(maxGuests * (components + 1)).fill(-1);
    const sizes = new Float32Array(maxGuests).fill(1);
    const staying = [];
    for (const guest of this.guests) {
      const at = guestAt(guest, Math.max(now - guest.born, 0) / secondMs, width);
      if (at !== undefined) {
        // A half tells to mirror it.
        const picture = guestPictures.indexOf(guest.picture) + Number(at.isMirrored) / 2;
        data.set([at.x, height - at.height, at.turn, picture], staying.length * (components + 1));
        sizes[staying.length] = at.size;
        staying.push(guest);
      }
    }
    this.guests = staying;
    this.gl.uniform4fv(this.uniforms.guests, data);
    this.gl.uniform1fv(this.uniforms.guestSizes, sizes);
  }

  grow() {
    const { gl, uniforms, canvas } = this;
    // By the clock, so that the wind goes on from page to page.
    let seconds = Date.now() / secondMs;
    if (calm.matches) {
      seconds = 0;
    }
    const { gap, clovers } = growClovers(canvas.clientWidth, seconds);
    gl.activeTexture(gl.TEXTURE3);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, maxClovers, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, clovers);
    gl.uniform1f(uniforms.gap, gap);
  }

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

  // Keeps the guests, and a picture of the field, for the page that comes next.
  keep() {
    const guests = this.guests.map((guest) => ({
      ...guest,
      born: guest.born + performance.timeOrigin,
    }));
    sessionStorage.setItem("guests", JSON.stringify(guests));
    // `base.css` fades them in there.
    if (CSS.supports("-moz-appearance", "none")) {
      return;
    }
    // Without the word. The browser may come back to this page as it was.
    const { view } = this;
    this.view = null;
    this.gl.uniform4f(this.uniforms.view, 0, 0, 0, 0);
    this.draw(performance.now());
    this.view = view;
    const { canvas } = this;
    const strip = document.createElement("canvas");
    strip.width = canvas.width;
    strip.height = Math.round((fieldHeight * canvas.width) / canvas.clientWidth);
    strip.getContext("2d").drawImage(canvas, 0, strip.height - canvas.height);
    sessionStorage.setItem("field", strip.toDataURL());
  }

  // Draws in every frame while something moves fast.
  run(now) {
    const isBusy = this.guests.length > 0 || now - this.written < wordSeconds * secondMs;
    if (isBusy || now - this.drawn > restMs) {
      this.drawn = now;
      this.resize();
      this.draw(now);
    }
    requestAnimationFrame((next) => this.run(next));
  }

  draw(now) {
    this.move(now);
    this.grow();
    if (this.view !== null) {
      // Touch screens scroll the page over the canvas.
      const { left, top, width, height } = this.view.getBoundingClientRect();
      this.gl.uniform4f(this.uniforms.view, left, top, width, height);
      this.gl.uniform1f(this.uniforms.wordAge, Math.max(now - this.written, 0) / secondMs);
    }
    this.gl.drawArrays(this.gl.TRIANGLE_STRIP, 0, corners.length / 2);
  }
}

const surface = document.querySelector("[data-meadow]");
const context = surface.getContext("webgl", { antialias: false, powerPreference: "low-power" });
if (context !== null) {
  const meadow = new Meadow(surface, context);
  if (meadow.works) {
    meadow.load();
    meadow.run(performance.now());
    // Browsers show what is drawn a frame later, before which the picture must not go.
    requestAnimationFrame(() => document.documentElement.style.removeProperty("--field"));
    addEventListener("pagehide", () => meadow.keep());
    document.addEventListener("click", (event) => {
      const link = event.target.closest("a[href]");
      const isPlain = !(event.ctrlKey || event.metaKey || event.shiftKey || event.altKey);
      const isOther = link?.origin === location.origin && link.pathname !== location.pathname;
      surface.toggleAttribute("data-leaving", isPlain && isOther);
    });
    // The browser may come back to this page as it was.
    addEventListener("pageshow", () => surface.removeAttribute("data-leaving"));
    document.addEventListener("stroke", ({ detail }) => meadow.stroke(detail));
    document.querySelector("[data-think]")?.addEventListener("click", () => meadow.think());
  }
}
