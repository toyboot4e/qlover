// The shaders of `meadow.js`, and what they share with it.
import { guestPictures } from "./moves.js";

// The distance of the dots of the guests.
const guestCell = 2.5;
export const maxSources = 32;
// The most clovers in a row, and how far they are apart at least.
export const maxClovers = 128;
export const cloverGap = 24;
// How finely a lean of a pixel is told.
export const leanSteps = 8;
export const maxGuests = 18;
export const lifeSeconds = 1.5;
export const wordSeconds = 5.8;
export const sinkSeconds = 1.6;
// The distance of the dots.
export const cell = 7;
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
// The pictures of the guests, side by side.
uniform sampler2D sheet;
// The middle, the angle and the picture of each guest, or a negative picture.
uniform vec4 guests[${maxGuests}];
uniform float guestSizes[${maxGuests}];
uniform sampler2D lastWord;
// The clovers from the left: their height, their lean, and their size, which is the
// largest for those with four leaves.
uniform sampler2D clovers;
uniform float gap;
uniform vec3 sources[${maxSources}];

const float cell = ${cell.toFixed(1)};
const float wordCell = ${wordCell.toFixed(1)};
const float speed = 190.0;
const float reach = 280.0;
const float waveLength = 38.0;

// The color of the guests at a place, in dots.
vec4 visit(vec2 place) {
  vec2 middle = (floor(place / ${guestCell.toFixed(1)}) + 0.5) * ${guestCell.toFixed(1)};
  for (int i = 0; i < ${maxGuests}; i++) {
    if (guests[i].w < 0.0) {
      continue;
    }
    float picture = floor(guests[i].w);
    float turn = guests[i].z;
    vec2 aside = mat2(cos(turn), -sin(turn), sin(turn), cos(turn)) * (middle - guests[i].xy) / guestSizes[i];
    // The pictures look to the left. A half tells to look to the right.
    aside.x *= 1.0 - 4.0 * fract(guests[i].w);
    vec2 texel = aside + 0.5;
    if (min(texel.x, texel.y) > 0.0 && max(texel.x, texel.y) < 1.0) {
      vec4 found = texture2D(sheet, vec2((picture + texel.x) / ${guestPictures.length.toFixed(1)}, texel.y));
      if (found.a > 0.3) {
        // The darker, the bigger the dot, as in print.
        float light = dot(found.rgb / found.a, vec3(0.3, 0.6, 0.1));
        float radius = ${guestCell.toFixed(1)} * mix(0.62, 0.4, light);
        float ink = 1.0 - smoothstep(radius - 0.4, radius + 0.4, distance(place, middle));
        return vec4(found.rgb / found.a * ink, ink);
      }
    }
  }
  return vec4(0.0);
}

// How dark the clovers are at a place, in dots, and whether that is a lucky one.
vec2 grow(vec2 place) {
  vec2 middle = (floor(place / wordCell) + 0.5) * wordCell;
  float above = size.y - middle.y;
  if (above > 290.0) {
    return vec2(0.0);
  }
  float ink = 0.75 * (1.0 - smoothstep(0.0, 26.0, above));
  float lucky = 0.0;
  for (int i = -3; i <= 3; i++) {
    float index = floor(middle.x / gap) + float(i);
    if (index < 0.0) {
      continue;
    }
    vec4 clover = texture2D(clovers, vec2((index + 0.5) / ${maxClovers.toFixed(1)}, 0.5));
    float height = clover.r * 255.0;
    float lean = (clover.g * 255.0 - 128.0) / ${leanSteps.toFixed(1)};
    float luck = step(0.9, clover.b);
    float leaf = mix(13.0 + 9.0 * clover.b, 22.0, luck);
    // Every other one stands behind.
    float near = mix(1.0, 0.55, mod(index, 2.0));
    float root = (index + 0.5) * gap;
    float bent = above / max(height, 1.0);
    if (above < height) {
      float stem = 1.0 - smoothstep(1.0, 4.0, abs(middle.x - root - lean * bent * bent));
      ink = max(ink, 0.6 * near * stem);
    }
    vec2 aside = vec2(middle.x - root - lean, above - height);
    // Three leaves, or four.
    float leaves = mix(1.5, 2.0, luck);
    float edge = leaf * (0.35 + 0.65 * sqrt(abs(cos(leaves * (atan(aside.x, aside.y) + 0.7854 * luck)))));
    // Its dots get smaller at the edge, so that it moves by less than a dot.
    float cover = near * (1.0 - smoothstep(edge - 2.5, edge + 2.0, length(aside)));
    if (cover > ink) {
      ink = cover;
      lucky = luck;
    }
  }
  float radius = wordCell * 0.52 * ink;
  float dots = 1.0 - smoothstep(radius - 0.4, radius + 0.4, distance(place, middle));
  return vec2(dots * ink, lucky);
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
    float packet = exp(-pow((behind - 28.0) / 32.0, 2.0));
    float fade = 1.0 - smoothstep(0.3, ${lifeSeconds.toFixed(1)}, age);
    height += sin(behind * 6.2832 / waveLength) * packet * fade * (1.0 - smoothstep(0.35 * reach, reach, away));
  }
  float radius = clamp(height * 2.2, 0.0, cell * 0.42);
  float dot = 1.0 - smoothstep(radius - 0.6, radius + 0.6, distance(place, middle));
  float alpha = dot * min(radius, 1.0) * 0.26;
  alpha = max(alpha, written(place - view.xy) * 0.85);
  vec2 field = grow(place);
  vec4 ground = vec4(color * alpha, alpha);
  float green = field.x * mix(0.42, 0.95, field.y);
  ground = mix(ground, vec4(mix(color, vec3(0.45, 0.78, 0.2), field.y), 1.0), green);
  vec4 guest = visit(place);
  gl_FragColor = guest + ground * (1.0 - guest.a);
}`;
