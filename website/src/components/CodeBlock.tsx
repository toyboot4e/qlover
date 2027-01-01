import type { ReactElement } from "react";
import { highlight, type Language } from "../highlight.ts";
import styles from "./CodeBlock.module.css";

interface CodeBlockProps {
  readonly lines: readonly string[];
  readonly lang?: Language;
}

/** Commands, with a button to copy them that `public/copy.js` shows. */
export function CodeBlock({ lines, lang = "shellscript" }: CodeBlockProps): ReactElement {
  return (
    <div className={styles.block}>
      {highlight(lines.join("\n"), lang)}
      <button type="button" className={styles.copy} data-copy="" hidden={true}>
        Copy
      </button>
    </div>
  );
}
