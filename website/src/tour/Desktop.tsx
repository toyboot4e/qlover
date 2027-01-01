import type { ReactElement, ReactNode } from "react";
import { StenoKeyboard, type Stroke } from "../components/StenoKeyboard.tsx";
import styles from "./Desktop.module.css";
import { flag } from "./flag.ts";
import { AppIcon, Cursor, Part, Picture, Qlover, type Span, Window } from "./parts.tsx";

interface SceneProps {
  readonly name: string;
  /** Whether the scene shows without the script. */
  readonly isFirst?: boolean;
  /** The application whose name is in the menu bar. */
  readonly app: string;
  readonly children: ReactNode;
}

function Scene({ name, isFirst = false, app, children }: SceneProps): ReactElement {
  return (
    <div className={styles.scene} data-scene={name} data-active={flag(isFirst)}>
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

/** In the dictionaries of both Plover and qlover-defaults. */
const greeting: Stroke = {
  steno: "WELG",
  keys: ["W-", "-E", "-L", "-G"],
  translation: "welcome",
};

/** What the strokes of the pictures `hello-0` to `hello-5` have typed. */
const typed = ["", "", "Hello", "Hello,", "Hello, world", "Hello, world!"] as const;
const strokeLength = 0.15;

function strokeSpan(index: number): Span {
  const from = index * strokeLength;
  if (index === typed.length - 1) {
    return { from };
  }
  return { from, until: from + strokeLength };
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
        <Scene name="welcome" app="Qlover" isFirst={true}>
          <Window className={styles.welcome} title="Steno keyboard">
            <StenoKeyboard stroke={greeting} />
          </Window>
        </Scene>
        <Scene name="download" app="Terminal">
          <Window className={styles.terminal} title="Terminal">
            <pre>
              <b>$ </b>
              <span data-typed="0.6">{commands.join("\n")}</span>
              <Part from={0.65}>100% ━━━━━━━━━━━━━━━━━━━━━━━━</Part>
              <Part from={0.8}>
                <b>$ </b>▊
              </Part>
            </pre>
          </Window>
        </Scene>
        <Scene name="open" app="Finder">
          <Finder />
          <Cursor />
          <Part from={0.65} className={styles.launched}>
            <Qlover>
              <Picture name="welcome" />
            </Qlover>
          </Part>
        </Scene>
        <Scene name="defaults" app="Qlover">
          <Qlover>
            <Picture name="welcome" until={0.65} />
            <Picture name="installed" from={0.65} />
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
            <Picture name="system" until={0.55} />
            <Picture name="lapwing" from={0.55} />
          </Qlover>
          <Cursor />
        </Scene>
        <Scene name="hello" app="Notes">
          <Qlover>
            {typed.map((text, index) => (
              <Picture key={text + String(index)} name={`hello-${index}`} {...strokeSpan(index)} />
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
