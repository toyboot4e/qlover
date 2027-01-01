#!/usr/bin/env bun

/** Packs PNGs of up to 256 pixels into an icon of Windows: `ico.ts OUT PNG...`. */

import { readFileSync, writeFileSync } from "node:fs";
import process from "node:process";

const HEADER = 6;
const ENTRY = 16;
const IS_ICON = 1;
const PLANES = 1;
const BITS = 32;
/** Where a PNG has its width, whose last byte is 0 for 256 as in the icon. */
const WIDTH_END = 19;
const HEIGHT_END = 23;

const [out = "", ...paths] = process.argv.slice(2);
const images = paths.map((path) => readFileSync(path));
let offset = HEADER + ENTRY * images.length;
const entries = images.map((image) => {
  const sizes = [image.readUInt8(WIDTH_END), image.readUInt8(HEIGHT_END), 0, 0];
  const entry = Buffer.concat([
    Buffer.from(sizes),
    Buffer.from(new Uint16Array([PLANES, BITS]).buffer),
    Buffer.from(new Uint32Array([image.length, offset]).buffer),
  ]);
  offset += image.length;
  return entry;
});
const header = Buffer.from(new Uint16Array([0, IS_ICON, images.length]).buffer);
writeFileSync(out, Buffer.concat([header, ...entries, ...images]));
