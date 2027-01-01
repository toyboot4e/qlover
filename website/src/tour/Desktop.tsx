import { type ReactElement, type ReactNode, useContext } from "react";
import styles from "./Desktop.module.css";
import { flag } from "./flag.ts";
import { AppIcon, Part, Picture, Qlover, type Span, Window } from "./parts.tsx";
import { type System, SystemContext } from "./system.ts";

interface DesktopProps {
  readonly system: System;
  /** The applications in the dock or the taskbar. */
  readonly apps: readonly string[];
  /** A scene for each step. */
  readonly children: ReactNode;
}

interface SceneProps {
  readonly name: string;
  /** Whether the scene shows without the script. */
  readonly isFirst?: boolean;
  /** The application whose name is in the menu bar of macOS. */
  readonly app: string;
  /** The part of the change to the next scene in which this one scrolls to it, before it fades. */
  readonly scrolls?: number;
  readonly children: ReactNode;
}

interface DownloadProps {
  readonly prompt: string;
  /** Those that start with a space go on with the command before. */
  readonly commands: readonly string[];
}

/** What the strokes of the pictures `hello-0` to `hello-4` have typed. */
const typed = ["", "hello", "hello,", "hello, world", "hello, world!"] as const;
const strokeLength = 0.2;

function strokeSpan(index: number): Span {
  const from = index * strokeLength;
  if (index === typed.length - 1) {
    return { from };
  }
  return { from, until: from + strokeLength };
}

/**
 * A drawn desktop with a scene for each step. `public/tour.js` shows that of the step in view, and
 * moves it on with the scroll position.
 */
export function Desktop({ system, apps, children }: DesktopProps): ReactElement {
  return (
    <SystemContext value={system}>
      <div className={styles.desktop} data-desktop="" aria-hidden="true">
        <div className={styles.screen} data-system={system}>
          {children}
          <div className={styles.dock}>
            {apps.map((name) => (
              <AppIcon key={name} name={name} />
            ))}
          </div>
        </div>
      </div>
    </SystemContext>
  );
}

export function Scene({ name, isFirst = false, app, scrolls, children }: SceneProps): ReactElement {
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
    </div>
  );
}

export function Download({ prompt, commands }: DownloadProps): ReactElement {
  return (
    <Scene name="download" app="Terminal" isFirst={true}>
      <Window className={styles.terminal} title="Terminal">
        <pre>
          {commands.map((line) => (
            <div key={line}>
              {!line.startsWith(" ") && <b>{prompt} </b>}
              {line}
            </div>
          ))}
          <div data-typed="0.7">━━━━━━━━━━━━━━━━━━━━━━━━ 100%</div>
          <Part from={0.8}>
            <b>{prompt} </b>▊
          </Part>
        </pre>
      </Window>
    </Scene>
  );
}

/** Strokes "hello, world!" into an editor. */
export function Hello({ editor }: { readonly editor: string }): ReactElement {
  return (
    <Scene name="hello" app={editor}>
      <Qlover>
        {typed.map((text, index) => (
          <Picture
            key={text + String(index)}
            name={`hello-${index}`}
            from={strokeSpan(index).from}
          />
        ))}
      </Qlover>
      <Window className={styles.notes} title={editor}>
        {typed.map((text, index) => (
          <Part key={text + String(index)} {...strokeSpan(index)} className={styles.note}>
            {text}
          </Part>
        ))}
      </Window>
    </Scene>
  );
}
