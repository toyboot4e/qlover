import type { ReactElement, ReactNode } from "react";
import styles from "./Desktop.module.css";
import { flag } from "./flag.ts";
import { AppIcon, Cursor, Part, Picture, Qlover, type Span, Window } from "./parts.tsx";

interface SceneProps {
  readonly name: string;
  /** Whether the scene shows without the script. */
  readonly isFirst?: boolean;
  /** The application whose name is in the menu bar. */
  readonly app: string;
  /** The part of the change to the next scene in which this one scrolls to it, before it fades. */
  readonly scrolls?: number;
  readonly children: ReactNode;
}

function Scene({ name, isFirst = false, app, scrolls, children }: SceneProps): ReactElement {
  return (
    <div
      className={styles.scene}
      data-scene={name}
      data-active={flag(isFirst)}
      data-scrolls={scrolls}
    >
      <div className={styles.menu}>
        <b>{app}</b>
        <span>File</span>
        <span>Edit</span>
        <span>Window</span>
        <span>Help</span>
      </div>
      {children}
    </div>
  );
}

const apps = ["Calendar", "Mail", "Maps", "Music", "Notes", "Photos", "Qlover"] as const;

function Finder(): ReactElement {
  return (
    <Window className={styles.finder} title="Applications">
      <div className={styles.sidebar}>
        <span>Recents</span>
        <b>Applications</b>
        <span>Desktop</span>
        <span>Documents</span>
        <span>Downloads</span>
      </div>
      <div className={styles.apps}>
        {apps.map((name) => (
          <div key={name} className={styles.app}>
            {name === "Qlover" && <Part from={0.5} className={styles.selected} />}
            <AppIcon name={name} />
            <span>{name}</span>
          </div>
        ))}
      </div>
    </Window>
  );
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

/** The length of the commands up to the URL, which the terminal starts with. */
function enteredLength(commands: readonly string[]): number {
  const url = commands.findIndex((line) => line.includes("https://"));
  return commands.slice(0, url + 1).join("\n").length;
}

interface DesktopProps {
  /** The commands of the terminal. */
  readonly commands: readonly string[];
}

/**
 * A drawn desktop of macOS with a scene for each step. `public/tour.js` shows that of the step in
 * view, and moves it on with the scroll position.
 */
export function Desktop({ commands }: DesktopProps): ReactElement {
  return (
    <div className={styles.desktop} data-desktop="" aria-hidden="true">
      <div className={styles.screen}>
        <Scene name="download" app="Terminal" isFirst={true}>
          <Window className={styles.terminal} title="Terminal">
            <pre>
              <b>$ </b>
              <span data-typed="0.6" data-entered={enteredLength(commands)}>
                {commands.join("\n")}
              </span>
              <Part from={0.65}>100% ━━━━━━━━━━━━━━━━━━━━━━━━</Part>
              <Part from={0.8}>
                <b>$ </b>▊
              </Part>
            </pre>
          </Window>
        </Scene>
        <Scene name="open" app="Finder">
          <Finder />
          <Part from={0.65} className={styles.launched}>
            <Qlover>
              <Picture name="welcome" />
            </Qlover>
          </Part>
          <Cursor isDouble={true} />
        </Scene>
        <Scene name="defaults" app="Qlover" scrolls={0.7}>
          <Qlover>
            <Picture name="welcome" />
            {/* What closing the message scrolls to, which the next step starts with. */}
            <Picture name="permission" from={0.65} />
            <Part from={0.65} className={styles.scrolled}>
              <Picture name="installed" />
            </Part>
          </Qlover>
          <Cursor />
        </Scene>
        <Scene name="permission" app="Qlover">
          <Qlover>
            <Picture name="permission" />
          </Qlover>
          <Cursor />
          <Part from={0.6} className={styles.raised}>
            <Window className={styles.settings} title="Accessibility">
              <p>Allow the applications below to control your computer.</p>
              <div className={styles.permission}>
                <AppIcon name="Qlover" />
                <span>Qlover</span>
                <i className={styles.switch}>
                  <Part from={0.8} className={styles.switched} />
                </i>
              </div>
            </Window>
          </Part>
        </Scene>
        <Scene name="system" app="Qlover">
          <Qlover>
            <Picture name="system" />
            <Picture name="lapwing" from={0.55} />
          </Qlover>
          <Cursor />
        </Scene>
        <Scene name="hello" app="Notes">
          <Qlover>
            {typed.map((text, index) => (
              <Picture
                key={text + String(index)}
                name={`hello-${index}`}
                from={strokeSpan(index).from}
              />
            ))}
          </Qlover>
          <Window className={styles.notes} title="Notes">
            {typed.map((text, index) => (
              <Part key={text + String(index)} {...strokeSpan(index)} className={styles.note}>
                {text}
              </Part>
            ))}
          </Window>
        </Scene>
        <div className={styles.dock}>
          {["Finder", "Terminal", "Notes", "Qlover"].map((name) => (
            <AppIcon key={name} name={name} />
          ))}
        </div>
      </div>
    </div>
  );
}
