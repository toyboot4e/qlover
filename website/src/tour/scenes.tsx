import type { ReactElement, ReactNode } from "react";
import { Cursor } from "./Cursor.tsx";
import styles from "./Desktop.module.css";
import { Scene } from "./Desktop.tsx";
import { Part, Picture, Qlover, type Span, Window } from "./parts.tsx";

interface DownloadProps {
  readonly title: string;
  readonly prompt: string;
  /** Those that start with a space go on with the command before. */
  readonly commands: readonly string[];
  /** Those of the window on X11. */
  readonly menus?: readonly string[];
}

interface HelloProps {
  readonly editor: string;
  readonly title: string;
  /** Those of the window on X11. */
  readonly menus?: readonly string[];
  /** What the window of the editor has around the text. */
  readonly children?: ReactNode;
}

interface DefaultsProps {
  /** The picture that closing the message scrolls to, which the next step starts with. */
  readonly next?: string;
}

/** The part of the change to the next step in which the window scrolls. */
const scrolls = 0.7;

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

export function Download({ title, prompt, commands, menus }: DownloadProps): ReactElement {
  return (
    <Scene name="download" app="Terminal" isFirst={true} qloverFrom={Number.MAX_VALUE}>
      <Window className={styles.terminal} title={title} icon="Terminal" menus={menus}>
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
export function Hello({ editor, title, menus, children }: HelloProps): ReactElement {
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
      <Window className={styles.notes} title={title} icon={editor} menus={menus}>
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

/** Installs qlover-defaults. */
export function Defaults({ next }: DefaultsProps): ReactElement {
  if (next === undefined) {
    return (
      <Scene name="defaults" app="Qlover">
        <Qlover>
          <Picture name="welcome" />
          <Picture name="installed" from={0.65} />
        </Qlover>
        <Cursor />
      </Scene>
    );
  }
  return (
    <Scene name="defaults" app="Qlover" scrolls={scrolls}>
      <Qlover>
        <Picture name="welcome" />
        <Picture name={next} from={0.65} />
        <Part from={0.65} className={styles.scrolled}>
          <Picture name="installed" />
        </Part>
      </Qlover>
      <Cursor />
    </Scene>
  );
}

/** Selects Lapwing. */
export function SelectSystem(): ReactElement {
  return (
    <Scene name="system" app="Qlover">
      <Qlover>
        <Picture name="system" />
        <Picture name="lapwing" from={0.55} />
      </Qlover>
      <Cursor />
    </Scene>
  );
}
