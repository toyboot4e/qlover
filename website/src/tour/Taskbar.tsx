import type { ReactElement } from "react";
import { flag } from "./flag.ts";
import { AppIcon, Part } from "./parts.tsx";
import styles from "./Taskbar.module.css";

interface TaskbarProps {
  /** The application in front. */
  readonly app: string;
  /** When Qlover starts to run, as a part of the step. */
  readonly qloverFrom: number;
}

const pinned = ["Explorer", "Notepad", "Terminal"] as const;

/** The taskbar of Windows, which marks the application in front. */
export function Taskbar({ app, qloverFrom }: TaskbarProps): ReactElement {
  return (
    <div className={styles.taskbar}>
      <div className={styles.start}>
        <i />
        <i />
        <i />
        <i />
      </div>
      <div className={styles.search}>⌕ Type here to search</div>
      {pinned.map((name) => (
        <div key={name} className={styles.app} data-front={flag(name === app)}>
          <AppIcon name={name} />
        </div>
      ))}
      <Part from={qloverFrom} className={styles.app}>
        <AppIcon name="Qlover" />
      </Part>
      <div className={styles.tray}>
        <span>ʌ</span>
        <span>ENG</span>
        <span>
          10:24 AM
          <br />
          1/15/2027
        </span>
      </div>
    </div>
  );
}
