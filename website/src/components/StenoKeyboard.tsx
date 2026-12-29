import type { ReactElement } from "react";
import styles from "./StenoKeyboard.module.css";

type Placement = "numberBar" | "tall" | "leftThumb" | "rightThumb";

interface Key {
  readonly id: string;
  readonly label: string;
  readonly placement?: Placement;
}

// In grid order. `S-` and `*` span both rows, so the bottom row fills in around them.
const keys: readonly Key[] = [
  { id: "#", label: "#", placement: "numberBar" },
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
  { id: "A-", label: "A", placement: "leftThumb" },
  { id: "O-", label: "O" },
  { id: "-E", label: "E", placement: "rightThumb" },
  { id: "-U", label: "U" },
];

function keyClass(key: Key): string {
  if (key.placement === undefined) {
    return styles.key;
  }
  return `${styles.key} ${styles[key.placement]}`;
}

export function StenoKeyboard(): ReactElement {
  return (
    <div className={styles.keyboard}>
      <div className={styles.keys} aria-hidden="true">
        {keys.map((key) => (
          <span key={key.id} className={keyClass(key)}>
            {key.label}
          </span>
        ))}
      </div>
    </div>
  );
}
