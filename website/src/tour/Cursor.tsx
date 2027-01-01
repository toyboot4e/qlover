import type { ReactElement } from "react";
import styles from "./Cursor.module.css";
import { Part } from "./parts.tsx";

interface CursorProps {
  /** Whether it clicks twice, as to open an application. */
  readonly isDouble?: boolean;
}

/** Moves to a place and clicks there in the first half of a step. */
export function Cursor({ isDouble = false }: CursorProps): ReactElement {
  const classes = [styles.click];
  if (isDouble) {
    classes.push(styles.double);
  }
  return (
    <div className={styles.cursor}>
      <Part from={0.5} className={classes.join(" ")} />
      <svg viewBox="0 0 12 18" aria-hidden="true">
        <path d="M1 1v13l3.2-3 2.1 5 2.2-.9-2.1-4.9H11z" />
      </svg>
    </div>
  );
}
