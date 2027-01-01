import type { ReactElement } from "react";
import styles from "./CodeBlock.module.css";

interface CodeBlockProps {
  readonly lines: readonly string[];
}

/** Commands, with a button to copy them that `public/copy.js` shows. */
export function CodeBlock({ lines }: CodeBlockProps): ReactElement {
  return (
    <div className={styles.block}>
      <pre>
        <code>{lines.join("\n")}</code>
      </pre>
      <button type="button" className={styles.copy} data-copy="" hidden={true}>
        Copy
      </button>
    </div>
  );
}
