import type { ReactElement, ReactNode } from "react";
import styles from "./Prose.module.css";

interface ProseProps {
  readonly children: ReactNode;
}

/** Text content, such as a doc page, styled for reading. */
export function Prose({ children }: ProseProps): ReactElement {
  return <article className={styles.prose}>{children}</article>;
}
