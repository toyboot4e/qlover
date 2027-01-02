// The shaders of `ripple.js`, and what they share with it.
import { pictures } from "./leapers.js";

export const maxSources = 32;
export const maxSplashes = 64;
export const maxLeaps = 18;
export const leaperSize = 76;
export const lifeSeconds = 1.5;
export const wordSeconds = 5.8;
export const sinkSeconds = 1.6;
// The distance of the dots.
export const cell = 9;
// That of the finer dots of the word.
export const wordCell = 4;

export const vertexShader = `
attribute vec2 corner;
void main() {
  gl_Position = vec4(corner, 0.0, 1.0);
}`;

// Dots, whose size is the height of the water there. A source is its place, and its age in seconds.
export const fragmentShader = `
precision highp float;
uniform vec2 size;
uniform float ratio;
uniform vec3 color;
uniform vec4 view;
uniform float wordAge;
uniform float lastInk;
uniform sampler2D word;
// The pictures of what jumps, side by side.
uniform sampler2D sheet;
// The middle, the angle and the picture of each jump, or a negative picture.
uniform vec4 leaps[${maxLeaps}];
uniform sampler2D lastWord;
// The place of a letter on the tape, its age in seconds and its strength.
uniform vec3 splashes[${maxSplashes}];
uniform float now;
uniform vec3 sources[${maxSources}];

const float cell = ${cell.toFixed(1)};
const float wordCell = ${wordCell.toFixed(1)};
const float speed = 300.0;
const float reach = 430.0;
const float waveLength = 54.0;

// The color of what jumps at a place, in dots.
vec4 leap(vec2 place) {
  vec2 middle = (floor(place / wordCell) + 0.5) * wordCell;
  for (int i = 0; i < ${maxLeaps}; i++) {
    vec2 aside = middle - leaps[i].xy;
    float turn = leaps[i].z;
    vec2 texel = mat2(cos(turn), -sin(turn), sin(turn), cos(turn)) * aside / ${leaperSize.toFixed(1)} + 0.5;
    if (leaps[i].w >= 0.0 && min(texel.x, texel.y) > 0.0 && max(texel.x, texel.y) < 1.0) {
      vec4 found = texture2D(sheet, vec2((leaps[i].w + texel.x) / ${pictures.length.toFixed(1)}, texel.y));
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
  if (above > 320.0) {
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
    surface += 70.0 * splashes[i].z * crest * smoothstep(0.0, 0.12, age) * exp(-1.7 * age);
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
    float packet = exp(-pow((behind - 40.0) / 46.0, 2.0));
    float fade = 1.0 - smoothstep(0.3, ${lifeSeconds.toFixed(1)}, age);
    height += sin(behind * 6.2832 / waveLength) * packet * fade * (1.0 - smoothstep(0.35 * reach, reach, away));
  }
  float radius = clamp(height * 2.2, 0.0, cell * 0.42);
  radius = max(radius, sea(middle));
  float dot = 1.0 - smoothstep(radius - 0.6, radius + 0.6, distance(place, middle));
  float alpha = dot * min(radius, 1.0) * 0.26;
  alpha = max(alpha, written(place - view.xy) * 0.85);
  vec4 leaper = leap(place);
  gl_FragColor = leaper + vec4(color * alpha, alpha) * (1.0 - leaper.a);
}`;
