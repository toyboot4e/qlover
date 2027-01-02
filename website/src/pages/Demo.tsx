import type { ReactElement } from "react";
import styles from "../components/ChordDemo.module.css";
import { ChordDemo } from "../components/ChordDemo.tsx";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";

export function Demo(): ReactElement {
  return (
    <Layout
      title="Demo"
      description="Write a sentence in steno chords in your browser."
      path="/demo/"
    >
      <Prose>
        <h1>Demo (Desktop)</h1>
        <p className={styles.forKeyboard}>
          Write a sentence in steno with the keyboard that you have. The demo shows the keys of a
          QWERTY keyboard, but there are <a href="/hardware/steno-keyboards/">steno keyboards</a>{" "}
          too.
        </p>
        <p className={styles.forTouch}>
          Tap the green keys to write a sentence in steno. The demo is better on a desktop, because
          you need a physical keyboard to press several keys together.
        </p>
      </Prose>
      <ChordDemo />
      <script src="/demo.js" defer={true} />
    </Layout>
  );
}
