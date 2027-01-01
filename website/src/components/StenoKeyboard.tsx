import type { ReactElement } from "react";
import styles from "./StenoKeyboard.module.css";

type Placement = "numberBar" | "tall" | "leftThumb" | "rightThumb";

interface Key {
  readonly id: string;
  readonly label: string;
  readonly placement?: Placement;
}

interface StenoKeyboardProps {
  /** The stroke to show as pressed, with its translation below. */
  readonly stroke?: Stroke;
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

function keyClass(key: Key, isPressed: boolean): string {
  const classes = [styles.key];
  if (key.placement !== undefined) {
    classes.push(styles[key.placement]);
  }
  if (isPressed) {
    classes.push(styles.pressed);
  }
  return classes.join(" ");
}

export interface Stroke {
  /** The stroke in steno order, as dictionaries write it. */
  readonly steno: string;
  /** The ids of its keys. */
  readonly keys: readonly string[];
  readonly translation: string;
}

export function StenoKeyboard({ stroke }: StenoKeyboardProps): ReactElement {
  return (
    <div className={styles.keyboard}>
      <div className={styles.keys} aria-hidden="true">
        {keys.map((key) => (
          <span key={key.id} className={keyClass(key, stroke?.keys.includes(key.id) ?? false)}>
            {key.label}
          </span>
        ))}
      </div>
      {stroke !== undefined && (
        <p className={styles.stroke}>
          <kbd>{stroke.steno}</kbd> <span aria-hidden="true">→</span>{" "}
          <strong>{stroke.translation}</strong>
        </p>
      )}
    </div>
  );
}
