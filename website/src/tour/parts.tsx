import { type ReactElement, type ReactNode, useContext } from "react";
import { drawnIcon } from "./drawnIcon.tsx";
import { flag } from "./flag.ts";
import styles from "./parts.module.css";
import { pictures } from "./pictures.ts";
import { pictureFolders, SystemContext } from "./system.ts";

/** Stand for the icons of the applications, which are not ours to show. */
const glyphs: ReadonlyMap<string, string> = new Map([
  ["Calendar", "31"],
  ["Finder", "☺\uFE0E"],
  ["Mail", "✉\uFE0E"],
  ["Maps", "⌖"],
  ["Music", "♫"],
  ["Notes", "✎"],
  ["Photos", "✿"],
  ["Terminal", ">_"],
]);

interface PartProps extends Span {
  readonly className?: string | undefined;
  readonly children?: ReactNode;
}

interface WindowProps {
  readonly className?: string | undefined;
  readonly title?: string | undefined;
  /** The application whose icon the window has on Windows. */
  readonly icon?: string;
  /** Those of the window on X11. */
  readonly menus?: readonly string[] | undefined;
  readonly children: ReactNode;
}

interface PictureProps {
  readonly name: string;
  /** When it covers the pictures before it, which stay below so that no switch shows a gap. */
  readonly from?: number | undefined;
}

/** The part of a step, from 0 to 1, in which something shows. */
export interface Span {
  readonly from?: number | undefined;
  /** Shows until the next step without this. */
  readonly until?: number;
}

/** Shows during a part of its step. Until the script runs, what the step ends with shows. */
export function Part({ from = 0, until, className, children }: PartProps): ReactElement {
  return (
    <div
      className={className}
      data-from={from}
      data-until={until}
      data-on={flag(until === undefined)}
    >
      {children}
    </div>
  );
}

export function Window({
  className = "",
  title,
  icon = "Qlover",
  menus = [],
  children,
}: WindowProps): ReactElement {
  const system = useContext(SystemContext);
  if (system !== "macos") {
    return (
      <div className={`${styles.window} ${styles.framed} ${className}`}>
        <div className={styles.caption}>
          {system === "windows" && <AppIcon name={icon} />}
          <span>{title}</span>
          <div className={styles.buttons}>
            <i>─</i>
            <i>☐</i>
            <i>✕</i>
          </div>
        </div>
        {system === "x11" && menus.length > 0 && (
          <div className={styles.menus}>
            {menus.map((name) => (
              <span key={name}>{name}</span>
            ))}
          </div>
        )}
        {children}
      </div>
    );
  }
  return (
    <div className={`${styles.window} ${className}`}>
      <div className={styles.lights}>
        <i />
        <i />
        <i />
      </div>
      {title !== undefined && <div className={styles.title}>{title}</div>}
      {children}
    </div>
  );
}

/** A picture of Qlover, in the theme of the page. */
export function Picture({ name, from }: PictureProps): ReactElement {
  const folder = `tour/${pictureFolders[useContext(SystemContext)]}`;
  const themes = [
    { file: `${folder}/${name}-light.webp`, className: styles.light },
    { file: `${folder}/${name}-dark.webp`, className: styles.dark },
  ].filter(({ file }) => pictures.has(file));
  return (
    <Part from={from} className={styles.picture}>
      {themes.map(({ file, className }) => (
        <img
          key={file}
          className={className}
          src={`/${file}`}
          alt=""
          width="1440"
          height="1200"
          loading="lazy"
          decoding="sync"
        />
      ))}
    </Part>
  );
}

export function Qlover({ children }: { readonly children: ReactNode }): ReactElement {
  let title: string | undefined;
  // On macOS, the bar of Qlover is that of the window.
  if (useContext(SystemContext) !== "macos") {
    title = "Qlover";
  }
  return (
    <Window className={styles.qlover} title={title}>
      {children}
    </Window>
  );
}

export function AppIcon({ name }: { readonly name: string }): ReactElement {
  const system = useContext(SystemContext);
  if (name === "Qlover") {
    return <img className={styles.icon} src="/favicon.svg" alt="" />;
  }
  if (system !== "macos") {
    return drawnIcon(name);
  }
  return <i className={styles.icon}>{glyphs.get(name)}</i>;
}
