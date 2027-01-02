import type { ReactElement } from "react";
import styles from "./DemoTabs.module.css";

/** Buttons that switch between the steno demo and the test of the keyboard, by `public/demo.js`. */
export function DemoTabs(): ReactElement {
  return (
    <fieldset className={styles.tabs} aria-label="Demo">
      <button type="button" data-tab="steno" aria-pressed={true}>
        Steno
      </button>
      <button type="button" data-tab="rollover" aria-pressed={false}>
        N-key rollover
      </button>
    </fieldset>
  );
}
