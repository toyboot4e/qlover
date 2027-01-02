import type { ReactElement } from "react";
import styles from "../components/ChordDemo.module.css";
import { ChordDemo } from "../components/ChordDemo.tsx";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";

export function Demo(): ReactElement {
  return (
    <Layout
      title="Demo"
      description="Write a sentence in chords in the browser."
      path="/demo/"
      hasGuests={true}
    >
      <Prose>
        <h1>Demo (Desktop)</h1>
        <p className={styles.forKeyboard}>
          This demo assumes a QWERTY keyboard. You could also{" "}
          <a href="/hardware/steno-keyboards/">get a steno keyboard</a>.
        </p>
        <p className={styles.forTouch}>
          <strong>Best on a desktop</strong>, as chords need a physical keyboard. Here, tap the
          green keys.
        </p>
      </Prose>
      <ChordDemo />
      <script src="/demo.js" defer={true} />
    </Layout>
  );
}
