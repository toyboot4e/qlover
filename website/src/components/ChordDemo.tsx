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

const characters = sentence.map(({ words }) => words).join(" ").length;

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
      <p className={styles.message}>
        <span className={styles.forKeyboard}>Press the green keys together, then let go.</span>
        <span className={styles.forTouch}>Tap the green keys.</span>
      </p>
      <div className={styles.keyboard}>
        {keyRows.map((row) => (
          <div key={row[0]?.code} className={styles.row}>
            {row.map((key) => (
              <KeyCap key={key.code} {...key} />
            ))}
          </div>
        ))}
      </div>
      <div aria-live="polite">
        <div data-done="" hidden={true}>
          <p className={styles.result}>🎉 You are ready to steno!</p>
          <p>
            {characters} characters in {sentence.length} chords. <a href="/">Get Qlover</a> to write
            everywhere, or <a href="/hardware/steno-keyboards/">find a keyboard</a> for it.
          </p>
          <button type="button" className={styles.again} data-again="">
            Again
          </button>
        </div>
      </div>
    </div>
  );
}
