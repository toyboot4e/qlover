import type { ReactElement, ReactNode } from "react";
import { flag } from "./flag.ts";
import styles from "./parts.module.css";
import { pictures } from "./pictures.ts";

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
  readonly title?: string;
  readonly children: ReactNode;
}

interface PictureProps {
  readonly name: string;
  /** When it covers the pictures before it, which stay below so that no switch shows a gap. */
  readonly from?: number | undefined;
}

interface CursorProps {
  /** Whether it clicks twice, as to open an application. */
  readonly isDouble?: boolean;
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

export function Window({ className = "", title, children }: WindowProps): ReactElement {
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
  const themes = [
    { file: `tour/${name}-light.webp`, className: styles.light },
    { file: `tour/${name}-dark.webp`, className: styles.dark },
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
  return <Window className={styles.qlover}>{children}</Window>;
}

/** Moves to a place and clicks there in the first half of a step. */
export function Cursor({ isDouble = false }: CursorProps): ReactElement {
  const classes = [styles.click];
  if (isDouble) {
    classes.push(styles.double);
  }
  return (
    <div className={styles.cursor}>
      <Part from={0.5} className={classes.join(" ")} />
      <svg viewBox="0 0 12 18" aria-hidden="true">
        <path d="M1 1v13l3.2-3 2.1 5 2.2-.9-2.1-4.9H11z" />
      </svg>
    </div>
  );
}

export function AppIcon({ name }: { readonly name: string }): ReactElement {
  if (name === "Qlover") {
    return <img className={styles.icon} src="/favicon.svg" alt="" />;
  }
  return <i className={styles.icon}>{glyphs.get(name)}</i>;
}
