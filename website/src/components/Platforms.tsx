import type { ReactElement } from "react";
import { platforms } from "../site.ts";
import styles from "./Platforms.module.css";

/** Buttons that show the first steps for each platform by `public/platform.js`. They stay below the header. */
export function Platforms(): ReactElement {
  return (
    <nav className={styles.platforms} aria-label="Platform">
      <div className={styles.list} data-platforms="">
        {platforms.map(({ id, name }) => (
          <button key={id} type="button" data-platform-choice={id}>
            {name}
          </button>
        ))}
      </div>
    </nav>
  );
}
