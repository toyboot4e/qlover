import type { ReactElement } from "react";

type Placement = "number-bar" | "tall" | "left-thumb" | "right-thumb";

interface Key {
  readonly id: string;
  readonly label: string;
  readonly placement?: Placement;
}

// In grid order. `S-` and `*` span both rows, so the bottom row fills in around them.
const keys: readonly Key[] = [
  { id: "#", label: "#", placement: "number-bar" },
  { id: "S-", label: "S", placement: "tall" },
  { id: "T-", label: "T" },
  { id: "P-", label: "P" },
  { id: "H-", label: "H" },
  { id: "*", label: "*", placement: "tall" },
  { id: "-F", label: "F" },
  { id: "-P", label: "P" },
  { id: "-L", label: "L" },
  { id: "-T", label: "T" },
  { id: "-D", label: "D" },
  { id: "K-", label: "K" },
  { id: "W-", label: "W" },
  { id: "R-", label: "R" },
  { id: "-R", label: "R" },
  { id: "-B", label: "B" },
  { id: "-G", label: "G" },
  { id: "-S", label: "S" },
  { id: "-Z", label: "Z" },
  { id: "A-", label: "A", placement: "left-thumb" },
  { id: "O-", label: "O" },
  { id: "-E", label: "E", placement: "right-thumb" },
  { id: "-U", label: "U" },
];

function keyClass(key: Key): string {
  if (key.placement === undefined) {
    return "steno-key";
  }
  return `steno-key ${key.placement}`;
}

export function StenoKeyboard(): ReactElement {
  return (
    <figure className="steno">
      <div className="steno-keys" aria-hidden="true">
        {keys.map((key) => (
          <span key={key.id} className={keyClass(key)}>
            {key.label}
          </span>
        ))}
      </div>
      <figcaption>
        The 23 keys of English stenotype: <code>#STKPWHRAO*EUFRPBLGTSDZ</code>
      </figcaption>
    </figure>
  );
}
