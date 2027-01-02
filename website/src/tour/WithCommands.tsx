import type { ReactElement, ReactNode } from "react";
import styles from "./Tour.module.css";

/** Text about the commands below the desktop, which screens of phones leave out with them. */
export function WithCommands({ children }: { readonly children: ReactNode }): ReactElement {
  return <div className={styles.withCommands}>{children}</div>;
}
