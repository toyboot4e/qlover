import { describe, expect, it } from "bun:test";
import { keyRows } from "./chords.ts";
import { keysOf, machine, stenoOrder, tape, tapeRow } from "./tape.ts";

const blanks = / /gu;
const signs = /-/gu;

describe.each([...tape])("$text", ({ outline }) => {
  it("prints the letters of its outline in their columns", () => {
    const row = tapeRow(keysOf(outline));
    expect(row).toHaveLength(stenoOrder.length);
    expect(row.replace(blanks, "")).toBe(outline.replace(signs, ""));
  });
});

it("tells the sides of the keyboard apart", () => {
  expect([...keysOf("S-S")]).toEqual(["S-", "-S"]);
  expect([...keysOf("-T")]).toEqual(["-T"]);
  expect([...keysOf("T*")]).toEqual(["T-", "*"]);
});

it("rejects what is not one stroke", () => {
  expect(() => keysOf("HEL/HRO")).toThrow("HEL/HRO");
});

it("draws every key that an ordinary keyboard presses once", () => {
  const pressed = keyRows.flat().flatMap(({ steno }) => steno ?? []);
  expect(new Set(machine).size).toBe(machine.length);
  expect(new Set<string>(machine)).toEqual(new Set(pressed));
});
