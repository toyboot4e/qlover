import type { ReactElement } from "react";
import { keyRows } from "../chords.ts";
import { keysOf, machine, tape, tapeRow } from "../tape.ts";
import styles from "./PaperTape.module.css";

/** The keys of an ordinary keyboard that press a steno key. */
function codesOf(steno: string): string {
  return keyRows
    .flat()
    .filter((key) => key.steno === steno)
    .map(({ code }) => code)
    .join(" ");
}

const last = tape.at(-1);

/** A steno machine that prints on its tape, also what the visitor strokes, by `public/tape.js`. */
export function PaperTape(): ReactElement {
  return (
    <div
      className={styles.machine}
      data-tape=""
      role="img"
      aria-label="A steno machine, which prints a line of letters for each stroke, and its word"
    >
      <div className={styles.view} data-view="" />
      <div className={styles.paper}>
        <ol className={styles.lines} data-lines="">
          {tape.map(({ outline, text }, index) => (
            <li key={`${String(index)} ${text}`} className={styles.line}>
              <span data-row="">{tapeRow(keysOf(outline))}</span>
              <b data-word="">{text}</b>
            </li>
          ))}
        </ol>
      </div>
      <div className={styles.keys}>
        {machine.map((key) => (
          <span key={key} className={styles.key} data-steno={key} data-codes={codesOf(key)}>
            {key.replace("-", "")}
          </span>
        ))}
      </div>
      <div className={styles.stroke}>
        <span data-outline="">{last?.outline}</span> <b data-meaning="">{last?.text}</b>
      </div>
    </div>
  );
}
