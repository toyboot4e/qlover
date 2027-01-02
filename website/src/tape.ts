/** A stroke, which Plover's `main.json` has for English Stenotype. */
interface Line {
  readonly outline: string;
  readonly text: string;
}

const outlinePattern =
  /^(?<left>#?S?T?K?P?W?H?R?A?O?)(?<star>\*?)-?(?<right>E?U?F?R?P?B?L?G?T?S?D?Z?)$/u;

/** The steno keys in the order of their columns on a paper tape. */
export const stenoOrder = [
  "#",
  "S-",
  "T-",
  "K-",
  "P-",
  "W-",
  "H-",
  "R-",
  "A-",
  "O-",
  "*",
  "-E",
  "-U",
  "-F",
  "-R",
  "-P",
  "-B",
  "-L",
  "-G",
  "-T",
  "-S",
  "-D",
  "-Z",
] as const;

export type StenoKey = (typeof stenoOrder)[number];

/** The steno keys of an outline of one stroke. */
export function keysOf(outline: string): ReadonlySet<StenoKey> {
  const groups = outlinePattern.exec(outline)?.groups;
  if (groups === undefined) {
    throw new Error(`${outline}: expected an outline of one stroke`);
  }
  const { left = "", star = "", right = "" } = groups;
  return new Set(
    stenoOrder.filter((key) => {
      if (key.startsWith("-")) {
        return right.includes(key.slice(1));
      }
      if (key === "*") {
        return star !== "";
      }
      return left.includes(key.replace("-", ""));
    }),
  );
}

/** The line of a stroke on a paper tape, which has every key in its column. */
export function tapeRow(keys: ReadonlySet<StenoKey>): string {
  return stenoOrder
    .map((key) => {
      if (keys.has(key)) {
        return key.replace("-", "");
      }
      return " ";
    })
    .join("");
}

/** What the tape of the top page says. */
export const tape: readonly Line[] = [
  { outline: "H-L", text: "Hello" },
  { outline: "TH", text: "This" },
  { outline: "S", text: "is" },
  { outline: "-T", text: "the" },
  { outline: "PAEUP", text: "paper" },
  { outline: "TAEUP", text: "tape" },
  { outline: "-F", text: "of" },
  { outline: "AEU", text: "a" },
  { outline: "STOEUPB", text: "steno" },
  { outline: "PH-PB", text: "machine" },
  { outline: "AOEFP", text: "Each" },
  { outline: "HRAOEUPB", text: "line" },
  { outline: "S", text: "is" },
  { outline: "WUPB", text: "one" },
  { outline: "STROEBG", text: "stroke" },
  { outline: "PRES", text: "Press" },
  { outline: "KAOES", text: "keys" },
  { outline: "TOGT", text: "together" },
  { outline: "SKP", text: "and" },
  { outline: "WORDZ", text: "words" },
  { outline: "KOPL", text: "come" },
  { outline: "OUT", text: "out" },
  { outline: "UBG", text: "You can" },
  { outline: "WREU", text: "write" },
  { outline: "TPH", text: "in" },
  { outline: "TPHEU", text: "any" },
  { outline: "AP", text: "app" },
];

/** The keys of the drawn steno machine by rows, where `S-` and `*` are two rows high. */
export const machine: readonly StenoKey[] = [
  ...(["S-", "T-", "P-", "H-", "*", "-F", "-P", "-L", "-T", "-D"] as const),
  ...(["K-", "W-", "R-", "-R", "-B", "-G", "-S", "-Z"] as const),
  ...(["A-", "O-", "-E", "-U"] as const),
];
