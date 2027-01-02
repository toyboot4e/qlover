// Draws waves from the keys of each stroke behind the top page, which cross each other: every word
// has a pattern of its own. Also writes the word of each stroke in large dots.
const maxSources = 32;
const lifeSeconds = 3;
const wordSeconds = 5.8;
const sinkSeconds = 1.6;
// The distance of the dots.
const cell = 9;
// The smallest word that its dots can tell, and the largest.
const minFont = 90;
const maxFont = 260;
// How much of the free height the letters take.
const fontPart = 0.85;
const secondMs = 1000;
const maxRatio = 1.5;
const maxChannel = 255;
// Of a source and of a color.
const components = 3;
// How long the strokes that the page prints by itself leave the water calm.
const calmMs = 5000;
// Two triangles that cover the canvas.
const corners = new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]);
const calm = matchMedia("(prefers-reduced-motion: reduce)");

const vertexShader = `
attribute vec2 corner;
void main() {
  gl_Position = vec4(corner, 0.0, 1.0);
}`;

// Dots, whose size is the height of the water there. A source is its place, and its age in seconds.
const fragmentShader = `
precision highp float;
uniform vec2 size;
uniform float ratio;
uniform vec3 color;
uniform vec2 grid;
uniform vec3 origin;
uniform float lastInk;
uniform sampler2D word;
uniform sampler2D lastWord;
uniform vec3 sources[${maxSources}];

const float cell = ${cell.toFixed(1)};
const float speed = 230.0;
const float reach = 560.0;
const float waveLength = 62.0;

void main() {
  vec2 place = vec2(gl_FragCoord.x, size.y * ratio - gl_FragCoord.y) / ratio;
  vec2 middle = (floor(place / cell) + 0.5) * cell;
  float height = 0.0;
  for (int i = 0; i < ${maxSources}; i++) {
    float age = sources[i].z;
    if (age < 0.0) {
      continue;
    }
    float away = distance(middle, sources[i].xy);
    float behind = speed * age - away;
    float packet = exp(-pow((behind - 70.0) / 90.0, 2.0));
    float fade = 1.0 - smoothstep(0.4, ${lifeSeconds.toFixed(1)}, age);
    height += sin(behind * 6.2832 / waveLength) * packet * fade * (1.0 - smoothstep(0.35 * reach, reach, away));
  }
  // Uncovers the word from its start, over the one before.
  vec2 texel = (floor(place / cell) + 0.5) / grid;
  float uncovered = smoothstep(0.0, 140.0, 2800.0 * origin.z - distance(middle, origin.xy));
  float sunk = smoothstep(${(wordSeconds - sinkSeconds).toFixed(1)}, ${wordSeconds.toFixed(1)}, origin.z);
  float ink = mix(texture2D(lastWord, texel).a * lastInk, texture2D(word, texel).a * (1.0 - sunk), uncovered);
  float radius = clamp(height * 2.2, 0.0, cell * 0.42);
  radius = max(radius, ink * cell * 0.46);
  float dot = 1.0 - smoothstep(radius - 0.6, radius + 0.6, distance(place, middle));
  float alpha = dot * min(radius, 1.0) * 0.26;
  gl_FragColor = vec4(color * alpha, alpha);
}`;

function compile(gl, type, source) {
  const shader = gl.createShader(type);
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  return shader;
}

class Ripples {
  constructor(canvas, gl) {
    this.canvas = canvas;
    this.gl = gl;
    this.sources = [];
    this.frame = undefined;
    this.last = Number.NEGATIVE_INFINITY;
    this.origin = { x: 0, y: 0, born: Number.NEGATIVE_INFINITY };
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
      ["size", "ratio", "color", "sources", "grid", "origin", "lastInk", "word", "lastWord"].map(
        (name) => [name, gl.getUniformLocation(program, name)],
      ),
    );
  }

  stroke({ keys, isOwn, text }) {
    if (calm.matches || document.hidden) {
      return;
    }
    const born = performance.now();
    if (isOwn || born - this.last > calmMs) {
      this.last = born;
      this.wave(keys, born);
    }
    this.resize();
    this.write(text, born);
    this.frame ??= requestAnimationFrame((now) => this.draw(now));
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

  // Draws a word with a pixel for each dot, into the space that the page leaves at the bottom.
  write(text, born) {
    const { gl, word, uniforms, canvas } = this;
    const { clientWidth, clientHeight } = canvas;
    const [columns, rows] = [Math.ceil(clientWidth / cell), Math.ceil(clientHeight / cell)];
    word.canvas.width = columns;
    word.canvas.height = rows;
    const page = document.querySelector("[data-page]").getBoundingClientRect();
    const room = clientHeight - page.bottom;
    const fontOf = (height) => `800 ${height}px system-ui, sans-serif`;
    let size = Math.min(room * fontPart, maxFont);
    word.font = fontOf(size);
    const tape = document.querySelector("[data-tape]").getBoundingClientRect();
    size *= Math.min(1, (tape.left - page.left) / word.measureText(text).width);
    if (size >= minFont) {
      word.scale(1 / cell, 1 / cell);
      word.font = fontOf(size);
      word.textBaseline = "middle";
      word.fillText(text, page.left, page.bottom + room / 2);
    }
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
    gl.uniform2f(uniforms.grid, columns, rows);
    // What the last word still has, if it has not sunk yet.
    const left = wordSeconds - (born - this.origin.born) / secondMs;
    gl.uniform1f(uniforms.lastInk, Math.min(Math.max(left / sinkSeconds, 0), 1));
    this.origin = { x: page.left, y: page.bottom + room / 2, born };
  }

  draw(now) {
    this.sources = this.sources.filter(({ born }) => now - born < lifeSeconds * secondMs);
    const data = new Float32Array(maxSources * components).fill(-1);
    for (const [index, { x, y, born }] of this.sources.entries()) {
      data.set([x, y, Math.max(now - born, 0) / secondMs], index * components);
    }
    this.gl.uniform3fv(this.uniforms.sources, data);
    const { x: left, y: top, born: written } = this.origin;
    const age = Math.max(now - written, 0) / secondMs;
    this.gl.uniform3f(this.uniforms.origin, left, top, age);
    this.gl.drawArrays(this.gl.TRIANGLE_STRIP, 0, corners.length / 2);
    this.frame = undefined;
    if (age < wordSeconds) {
      this.frame = requestAnimationFrame((next) => this.draw(next));
    }
  }
}

const surface = document.querySelector("[data-ripples]");
const context = surface.getContext("webgl", { antialias: false, powerPreference: "low-power" });
if (context !== null) {
  const ripples = new Ripples(surface, context);
  if (ripples.works) {
    document.addEventListener("stroke", ({ detail }) => ripples.stroke(detail));
  }
}
