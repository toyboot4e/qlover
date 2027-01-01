import { type ReactElement, type ReactNode, useContext } from "react";
import styles from "./Desktop.module.css";
import { flag } from "./flag.ts";
import { Part, Picture, Qlover, type Span, Window } from "./parts.tsx";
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

interface DownloadProps {
  readonly title: string;
  readonly prompt: string;
  /** Those that start with a space go on with the command before. */
  readonly commands: readonly string[];
}

interface HelloProps {
  readonly editor: string;
  readonly title: string;
  /** What the window of the editor has around the text. */
  readonly children?: ReactNode;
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
      {system === "windows" && <Taskbar app={app} qloverFrom={qloverFrom} />}
    </div>
  );
}

export function Download({ title, prompt, commands }: DownloadProps): ReactElement {
  return (
    <Scene name="download" app="Terminal" isFirst={true} qloverFrom={Number.MAX_VALUE}>
      <Window className={styles.terminal} title={title} icon="Terminal">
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
export function Hello({ editor, title, children }: HelloProps): ReactElement {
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
      <Window className={styles.notes} title={title} icon={editor}>
        {children}
        {typed.map((text, index) => (
          <Part key={text + String(index)} {...strokeSpan(index)} className={styles.note}>
            {text}
          </Part>
        ))}
      </Window>
    </Scene>
  );
}
