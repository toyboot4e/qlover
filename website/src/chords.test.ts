import { describe, expect, it } from "bun:test";
import { file } from "bun";
import { keyRows, sentence } from "./chords.ts";

const maxKeys = 4;
const digit = /\d/u;
const spaces = /\s+/u;
const keymapPattern = /## Keyboard\n[\s\S]*?```text\n(?<rows>[\s\S]*?)```/u;
// The vowels on the right, or else a hyphen, tell the right side from the left.
const sidePattern = /^(?<left>[STKPWHRAO]*)-?(?<right>[A-Z]*)$/u;

/** The steno key that each key of a US keyboard presses, by the keymap that the docs draw. */
async function readKeymap(): Promise<ReadonlyMap<string, string>> {
  const docs = await file(new URL("../../docs/keys.md", import.meta.url)).text();
  const { groups: { rows = "" } = {} } = keymapPattern.exec(docs) ?? {};
  const lines = rows
    .split("\n")
    .filter((line) => line.trim() !== "")
    .map((line) => line.trim().split(spaces));
  return new Map(
    lines.flatMap((keys, index) => {
      if (index % 2 === 1) {
        return [];
      }
      return keys.map((key, column): [string, string] => [
        key,
        // The Plover HID keys `S1-` and `S2-` both press `S-`.
        (lines[index + 1]?.[column] ?? "").replace(digit, ""),
      ]);
    }),
  );
}

const board = keyRows.flat();

it("presses the steno keys that the docs draw, but the number bar", async () => {
  const pressed = board.flatMap(({ typed, steno }): [string, string][] => {
    if (steno === undefined) {
      return [];
    }
    return [[typed, steno]];
  });
  const drawn = [...(await readKeymap())].filter(([, steno]) => !steno.startsWith("#"));
  expect(new Map(pressed)).toEqual(new Map(drawn));
});

it("tells every key by its own code", () => {
  expect(new Set(board.map(({ code }) => code)).size).toBe(board.length);
});

describe.each([...sentence])("$words", ({ outline, keys: stroke }) => {
  it("has the keys of its outline, which the board has", () => {
    const { groups: { left = "", right = "" } = {} } = sidePattern.exec(outline) ?? {};
    const ids = [...[...left].map((key) => `${key}-`), ...[...right].map((key) => `-${key}`)];
    expect(stroke).toEqual(ids);
    expect(
      new Set<string | undefined>(stroke).isSubsetOf(new Set(board.map(({ steno }) => steno))),
    ).toBe(true);
  });

  it("has no more keys than every keyboard tells", () => {
    expect(stroke.length).toBeWithin(1, maxKeys + 1);
  });
});

it("writes all words with their own strokes", () => {
  expect(new Set(sentence.map(({ outline }) => outline)).size).toBe(sentence.length);
});
