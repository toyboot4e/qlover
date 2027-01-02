import type { ReactElement } from "react";
import { type Key, keyRows, sentence } from "../chords.ts";
import { gettingStarted } from "../site.ts";
import styles from "./ChordDemo.module.css";
import { DemoTabs } from "./DemoTabs.tsx";

/** A key at its place on a QWERTY keyboard, with the letter of its steno key. */
function KeyCap({ typed, code, steno }: Key): ReactElement {
  const qwerty = <small className={styles.qwerty}>{typed}</small>;
  if (steno === undefined) {
    return (
      <span className={styles.key} data-code={code}>
        {qwerty}
      </span>
    );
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
      <DemoTabs />
      <div data-writing="">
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
      </div>
      <div id="rollover" data-test="" hidden={true}>
        <p className={styles.count} aria-live="polite">
          <span data-most="">0</span> keys at once
        </p>
        <p className={styles.message}>
          <span className={styles.forKeyboard}>
            Hold down as many keys as you can. If a key that you hold does not turn green, your
            keyboard <a href="/hardware/#rollover">misses keys</a>.
          </span>
          <span className={styles.forTouch}>This test works only with a physical keyboard.</span>
        </p>
      </div>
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
            You wrote {characters} characters in {sentence.length} chords.{" "}
            <a href={gettingStarted}>Install Qlover</a> to write like this in any app, or{" "}
            <a href="/hardware/steno-keyboards/">find a steno keyboard</a>.
          </p>
          <button type="button" className={styles.again} data-again="">
            Again
          </button>
        </div>
      </div>
    </div>
  );
}
