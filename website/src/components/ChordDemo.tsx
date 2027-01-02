import type { ReactElement } from "react";
import { type Key, keyRows, sentence } from "../chords.ts";
import styles from "./ChordDemo.module.css";

/** A key at its place on a QWERTY keyboard, with the letter of its steno key. */
function KeyCap({ typed, code, steno }: Key): ReactElement {
  const qwerty = <small className={styles.qwerty}>{typed}</small>;
  if (steno === undefined) {
    return <span className={styles.key}>{qwerty}</span>;
  }
  return (
    <button
      type="button"
      className={styles.key}
      aria-label={steno}
      data-key={steno}
      data-code={code}
    >
      {steno.replace("-", "")}
      {qwerty}
    </button>
  );
}

/** A sentence to write in real strokes of English steno, by `public/demo.js`. */
export function ChordDemo(): ReactElement {
  return (
    <div className={styles.demo} data-demo="">
      <ol className={styles.sentence}>
        {sentence.map(({ words, outline, keys }) => (
          <li key={words} className={styles.word} data-chord={keys.join(" ")}>
            <span data-words="">{words}</span>
            <span className={styles.outline}>{outline}</span>
          </li>
        ))}
      </ol>
      <p className={styles.message} data-message="" aria-live="polite" />
      <div className={styles.keyboard}>
        {keyRows.map((row) => (
          <div key={row[0]?.code} className={styles.row}>
            {row.map((key) => (
              <KeyCap key={key.code} {...key} />
            ))}
          </div>
        ))}
      </div>
      <div data-done="" hidden={true}>
        <p>
          <a href="/">Get Qlover</a> to write everywhere, or{" "}
          <a href="/hardware/steno-keyboards/">find a keyboard</a> for it.
        </p>
        <button type="button" className={styles.again} data-again="">
          Again
        </button>
      </div>
    </div>
  );
}
