import { type ReactElement, type ReactNode, useContext } from "react";
import styles from "./Desktop.module.css";
import { flag } from "./flag.ts";
import { Panel } from "./Panel.tsx";
import { type System, SystemContext } from "./system.ts";
import { Taskbar } from "./Taskbar.tsx";

interface DesktopProps {
  readonly system: System;
  /** A scene for each step, and what stays in front of them. */
  readonly children: ReactNode;
}

interface SceneProps {
  readonly name: string;
  /** Whether the scene shows without the script. */
  readonly isFirst?: boolean;
  /** The application in front. */
  readonly app: string;
  /** When Qlover starts to run, as a part of the step. */
  readonly qloverFrom?: number;
  /** The part of the change to the next scene in which this one scrolls to it, before it fades. */
  readonly scrolls?: number;
  readonly children: ReactNode;
}

/**
 * A drawn desktop with a scene for each step. `public/tour.js` shows that of the step in view, and
 * moves it on with the scroll position.
 */
export function Desktop({ system, children }: DesktopProps): ReactElement {
  return (
    <SystemContext value={system}>
      <div className={styles.desktop} data-desktop="" aria-hidden="true">
        <div className={styles.screen} data-system={system}>
          {children}
        </div>
      </div>
    </SystemContext>
  );
}

export function Scene({
  name,
  isFirst = false,
  app,
  qloverFrom = 0,
  scrolls,
  children,
}: SceneProps): ReactElement {
  const system = useContext(SystemContext);
  return (
    <div
      className={styles.scene}
      data-scene={name}
      data-active={flag(isFirst)}
      data-scrolls={scrolls}
    >
      {system === "macos" && (
        <div className={styles.menu}>
          <b>{app}</b>
          <span>File</span>
          <span>Edit</span>
          <span>Window</span>
          <span>Help</span>
        </div>
      )}
      {children}
      {(system === "x11" || system === "wayland") && <Panel app={app} qloverFrom={qloverFrom} />}
      {system === "windows" && <Taskbar app={app} qloverFrom={qloverFrom} />}
    </div>
  );
}
