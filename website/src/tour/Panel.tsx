import { type ReactElement, useContext } from "react";
import styles from "./Panel.module.css";
import { AppIcon, Part } from "./parts.tsx";
import { SystemContext } from "./system.ts";

interface PanelProps {
  /** The application in front. */
  readonly app: string;
  /** When Qlover starts to run, as a part of the step. */
  readonly qloverFrom: number;
}

/** The bar at the top of Linux: that of GNOME on Wayland, or of Xfce on X11. */
export function Panel({ app, qloverFrom }: PanelProps): ReactElement {
  if (useContext(SystemContext) === "wayland") {
    return (
      <div className={styles.gnome}>
        <div className={styles.workspaces}>
          <b />
          <i />
        </div>
        <span>Jan 15 10:24</span>
        <span>♪ ▮</span>
      </div>
    );
  }
  return (
    <div className={styles.xfce}>
      <span>▚ Applications</span>
      {app !== "Qlover" && (
        <div className={styles.task}>
          <AppIcon name={app} />
          <span>{app}</span>
        </div>
      )}
      <Part from={qloverFrom} className={styles.task}>
        <AppIcon name="Qlover" />
        <span>Qlover</span>
      </Part>
      <span className={styles.clock}>2027-01-15 10:24</span>
    </div>
  );
}
