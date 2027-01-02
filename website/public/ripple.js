// Draws waves from the keys of each stroke behind the top page, which cross each other: every word
// has a pattern of its own.
const maxSources = 32;
const lifeSeconds = 3;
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
uniform vec3 sources[${maxSources}];

const float cell = 11.0;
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
  float radius = clamp(height * 2.2, 0.0, cell * 0.42);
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
    this.uniforms = Object.fromEntries(
      ["size", "ratio", "color", "sources"].map((name) => [
        name,
        gl.getUniformLocation(program, name),
      ]),
    );
  }

  stroke({ keys, isOwn }) {
    if (calm.matches || document.hidden) {
      return;
    }
    const born = performance.now();
    if (!isOwn && born - this.last < calmMs) {
      return;
    }
    this.last = born;
    for (const key of keys) {
      const { left, top, width, height } = key.getBoundingClientRect();
      this.sources.push({ x: left + width / 2, y: top + height / 2, born });
    }
    this.sources = this.sources.slice(-maxSources);
    this.resize();
    this.frame ??= requestAnimationFrame((now) => this.draw(now));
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

  draw(now) {
    this.sources = this.sources.filter(({ born }) => now - born < lifeSeconds * secondMs);
    const data = new Float32Array(maxSources * components).fill(-1);
    for (const [index, { x, y, born }] of this.sources.entries()) {
      data.set([x, y, Math.max(now - born, 0) / secondMs], index * components);
    }
    this.gl.uniform3fv(this.uniforms.sources, data);
    this.gl.drawArrays(this.gl.TRIANGLE_STRIP, 0, corners.length / 2);
    this.frame = undefined;
    if (this.sources.length > 0) {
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
