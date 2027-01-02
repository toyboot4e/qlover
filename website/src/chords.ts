/** A stroke of the demo, which Plover's `main.json` has for English Stenotype. */
interface Chord {
  readonly words: string;
  readonly outline: string;
  /** The steno keys of the outline. */
  readonly keys: readonly string[];
}

const signCodes: ReadonlyMap<string, string> = new Map([
  ["[", "BracketLeft"],
  [";", "Semicolon"],
  ["'", "Quote"],
  [",", "Comma"],
  [".", "Period"],
  ["/", "Slash"],
]);

/** The keys of a row, where `.` stands for one that presses no steno key. */
function row(typed: string, steno: string): readonly Key[] {
  const ids = steno.split(" ");
  return [...typed].map((key, index) => ({
    typed: key,
    code: signCodes.get(key) ?? `Key${key}`,
    steno: ids[index]?.replace(".", "") || undefined,
  }));
}

/** A key of an ordinary keyboard. */
export interface Key {
  /** What it types on a QWERTY keyboard. */
  readonly typed: string;
  readonly code: string;
  /** The steno key that it presses, by the keymap of `docs/keys.md`, if any. */
  readonly steno: string | undefined;
}

/** The keyboard of the demo, without the number bar on top, which its strokes do not need. */
export const keyRows: readonly (readonly Key[])[] = [
  row("QWERTYUIOP[", "S- T- P- H- * * -F -P -L -T -D"),
  row("ASDFGHJKL;'", "S- K- W- R- * * -R -B -G -S -Z"),
  row("ZXCVBNM,./", ". . A- O- . -E -U . . ."),
];

/** The sentence of the demo. Up to four keys at once, as many keyboards miss some of more. */
export const sentence: readonly Chord[] = [
  { words: "You can", outline: "UBG", keys: ["-U", "-B", "-G"] },
  { words: "write", outline: "WREU", keys: ["W-", "R-", "-E", "-U"] },
  { words: "everything", outline: "EFG", keys: ["-E", "-F", "-G"] },
];
