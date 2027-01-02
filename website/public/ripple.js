// Draws waves from the keys of each stroke behind the top page, which cross each other: every word
// has a pattern of its own. Also writes the word of each stroke in
// large dots, and lets its letters splash in the sea at the bottom, where brains live.
const maxSources = 32;
const maxSplashes = 48;
const splashSeconds = 3.2;
// The brains that jump out of the sea, in pixels and seconds.
const maxBrains = 8;
const brainSize = 76;
const brainTexels = 64;
const gravity = 900;
const jumpSpeed = { least: 520, more: 220 };
const driftSpeed = 150;
const turnSpeed = 2.4;
// Of the strokes that the page prints by itself, one in so many makes one jump.
const strokesPerBrain = 4;
const burst = 6;
const lifeSeconds = 3;
const wordSeconds = 5.8;
const sinkSeconds = 1.6;
// The distance of the dots.
const cell = 9;
// That of the finer dots of the word.
const wordCell = 4;
// How much of the height of its place the letters take.
const fontPart = 0.95;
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
uniform vec4 view;
uniform float wordAge;
uniform float lastInk;
uniform sampler2D word;
uniform sampler2D brain;
// Their middles, sizes and angles.
uniform vec4 brains[${maxBrains}];
uniform sampler2D lastWord;
// The place of a letter on the tape, and its age in seconds.
uniform vec2 splashes[${maxSplashes}];
uniform float now;
uniform vec3 sources[${maxSources}];

const float cell = ${cell.toFixed(1)};
const float wordCell = ${wordCell.toFixed(1)};
const float speed = 230.0;
const float reach = 560.0;
const float waveLength = 62.0;

// The color of the brains at a place, in dots.
vec4 think(vec2 place) {
  vec2 middle = (floor(place / wordCell) + 0.5) * wordCell;
  for (int i = 0; i < ${maxBrains}; i++) {
    vec2 aside = middle - brains[i].xy;
    float turn = brains[i].w;
    vec2 texel = mat2(cos(turn), -sin(turn), sin(turn), cos(turn)) * aside / brains[i].z + 0.5;
    if (brains[i].z > 0.0 && min(texel.x, texel.y) > 0.0 && max(texel.x, texel.y) < 1.0) {
      vec4 found = texture2D(brain, texel);
      if (found.a > 0.3) {
        // The darker, the bigger the dot, as in print.
        float light = dot(found.rgb / found.a, vec3(0.3, 0.6, 0.1));
        float radius = wordCell * mix(0.62, 0.4, light);
        float ink = 1.0 - smoothstep(radius - 0.4, radius + 0.4, distance(place, middle));
        return vec4(found.rgb / found.a * ink, ink);
      }
    }
  }
  return vec4(0.0);
}

// How big a dot of the sea is, whose letters are across the screen as on the tape.
float sea(vec2 middle) {
  float above = size.y - middle.y;
  if (above > 230.0) {
    return 0.0;
  }
  float surface = min(0.085 * size.y, 80.0);
  surface += 7.0 * sin(middle.x / 95.0 + now * 0.9) + 5.0 * sin(middle.x / 41.0 - now * 1.3);
  for (int i = 0; i < ${maxSplashes}; i++) {
    float age = splashes[i].y;
    if (age < 0.0) {
      continue;
    }
    float aside = abs(middle.x - (splashes[i].x + 0.5 / 23.0) * size.x);
    float width = 20.0 + 26.0 * age;
    float crest = exp(-pow((aside - 150.0 * age) / width, 2.0));
    surface += 78.0 * crest * smoothstep(0.0, 0.12, age) * exp(-1.7 * age);
  }
  return cell * 0.46 * smoothstep(0.0, 95.0, surface - above);
}

// How dark the word is at a place in its view.
float written(vec2 place) {
  if (min(place.x, place.y) < 0.0 || place.x >= view.z || place.y >= view.w) {
    return 0.0;
  }
  vec2 dot = floor(place / wordCell) + 0.5;
  vec2 texel = dot / ceil(view.zw / wordCell);
  // Uncovers the word from its start, over the one before.
  float uncovered = smoothstep(0.0, 70.0, 1500.0 * wordAge - place.x);
  float sunk = smoothstep(${(wordSeconds - sinkSeconds).toFixed(1)}, ${wordSeconds.toFixed(1)}, wordAge);
  float ink = mix(texture2D(lastWord, texel).a * lastInk, texture2D(word, texel).a * (1.0 - sunk), uncovered);
  float radius = ink * wordCell * 0.5;
  return (1.0 - smoothstep(radius - 0.4, radius + 0.4, distance(place, dot * wordCell))) * min(radius, 1.0);
}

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
  float radius = clamp(height * 2.2, 0.0, cell * 0.42);
  radius = max(radius, sea(middle));
  float dot = 1.0 - smoothstep(radius - 0.6, radius + 0.6, distance(place, middle));
  float alpha = dot * min(radius, 1.0) * 0.26;
  alpha = max(alpha, written(place - view.xy) * 0.85);
  vec4 thought = think(place);
  gl_FragColor = thought + vec4(color * alpha, alpha) * (1.0 - thought.a);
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
    this.splashes = [];
    this.brains = [];
    this.strokes = 0;
    this.frame = undefined;
    this.last = Number.NEGATIVE_INFINITY;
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
        "brain",
        "brains",
        "splashes",
        "now",
        "wordAge",
        "lastInk",
        "word",
        "lastWord",
      ].map((name) => [name, gl.getUniformLocation(program, name)]),
    );
  }

  // Draws the brain once, which every jump shows.
  grow() {
    const { gl, uniforms } = this;
    const brain = document.createElement("canvas").getContext("2d");
    brain.canvas.width = brainTexels;
    brain.canvas.height = brainTexels;
    brain.font = `${brainTexels * fontPart * fontPart}px system-ui, sans-serif`;
    brain.textAlign = "center";
    brain.textBaseline = "middle";
    brain.fillText("🧠", brainTexels / 2, brainTexels / 2);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, brain.canvas);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.uniform1i(uniforms.brain, 2);
  }

  stroke({ keys, isOwn, text, places }) {
    if (calm.matches || document.hidden) {
      return;
    }
    const born = performance.now();
    if (isOwn || born - this.last > calmMs) {
      this.last = born;
      this.wave(keys, born);
    }
    this.splashes = [...this.splashes, ...places.map((place) => ({ place, born }))].slice(
      -maxSplashes,
    );
    this.strokes += 1;
    if (isOwn || this.strokes % strokesPerBrain === 0) {
      this.jump(places[Math.floor(Math.random() * places.length)], born);
    }
    this.resize();
    this.write(text, born);
    this.frame ??= requestAnimationFrame((now) => this.draw(now));
  }

  // Lets a brain jump out of the sea at a place from its left, 0, to its right, 1.
  jump(place, born) {
    const speed = jumpSpeed.least + Math.random() * jumpSpeed.more;
    const side = Math.random() * 2 - 1;
    this.brains.push({ place, born, speed, side });
    this.brains = this.brains.slice(-maxBrains);
  }

  // Many at once.
  think() {
    if (calm.matches) {
      return;
    }
    const born = performance.now();
    for (let index = 0; index < burst; index += 1) {
      this.jump((index + Math.random()) / burst, born);
    }
    this.resize();
    this.frame ??= requestAnimationFrame((now) => this.draw(now));
  }

  // Moves the brains, and splashes where they fall back into the sea.
  swim(now) {
    const { clientWidth, clientHeight } = this.canvas;
    const data = new Float32Array(maxBrains * (components + 1));
    const swimming = [];
    for (const brain of this.brains) {
      const age = Math.max(now - brain.born, 0) / secondMs;
      const x = brain.place * clientWidth + brain.side * driftSpeed * age;
      const height = brain.speed * age - (gravity * age * age) / 2;
      if (height < 0) {
        this.splashes = [...this.splashes, { place: x / clientWidth, born: now }].slice(
          -maxSplashes,
        );
      } else {
        const turn = brain.side * turnSpeed * age;
        data.set([x, clientHeight - height, brainSize, turn], swimming.length * (components + 1));
        swimming.push(brain);
      }
    }
    this.brains = swimming;
    this.gl.uniform4fv(this.uniforms.brains, data);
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
    this.splashes = this.splashes.filter(({ born }) => now - born < splashSeconds * secondMs);
    const splashes = new Float32Array(maxSplashes * 2).fill(-1);
    for (const [index, { place, born }] of this.splashes.entries()) {
      splashes.set([place, Math.max(now - born, 0) / secondMs], index * 2);
    }
    this.gl.uniform2fv(this.uniforms.splashes, splashes);
    this.gl.uniform1f(this.uniforms.now, now / secondMs);
    // Touch screens scroll the page over the canvas.
    const { left, top, width, height } = this.view.getBoundingClientRect();
    this.gl.uniform4f(this.uniforms.view, left, top, width, height);
    const age = Math.max(now - this.written, 0) / secondMs;
    this.gl.uniform1f(this.uniforms.wordAge, age);
    this.gl.drawArrays(this.gl.TRIANGLE_STRIP, 0, corners.length / 2);
    this.frame = undefined;
    if (age < wordSeconds || this.brains.length > 0 || this.splashes.length > 0) {
      this.frame = requestAnimationFrame((next) => this.draw(next));
    }
  }
}

const surface = document.querySelector("[data-ripples]");
const context = surface.getContext("webgl", { antialias: false, powerPreference: "low-power" });
if (context !== null) {
  const ripples = new Ripples(surface, context);
  if (ripples.works) {
    ripples.grow();
    document.addEventListener("stroke", ({ detail }) => ripples.stroke(detail));
    document.querySelector("[data-think]").addEventListener("click", () => ripples.think());
  }
}
