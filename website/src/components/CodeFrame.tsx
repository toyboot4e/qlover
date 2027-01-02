import type { ReactElement, ReactNode } from "react";
import styles from "./CodeFrame.module.css";

interface CodeFrameProps {
  /** The `pre` of the code. */
  readonly children: ReactNode;
}

/** Puts a button on some code to copy it, which `public/copy.js` shows. */
export function CodeFrame({ children }: CodeFrameProps): ReactElement {
  return (
    <div className={styles.block}>
      {children}
      <button type="button" className={styles.copy} data-copy="" hidden={true}>
        Copy
      </button>
    </div>
  );
}
