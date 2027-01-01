import type { ReactElement } from "react";
import { currentPage, platforms } from "../site.ts";
import styles from "./Platforms.module.css";

interface PlatformsProps {
  /** The path of the page that they are on. */
  readonly path: string;
}

/** Links to the instructions for each platform, which stay below the header. */
export function Platforms({ path }: PlatformsProps): ReactElement {
  return (
    <nav className={styles.platforms} aria-label="Platform">
      {platforms.map(({ path: target, href, name }) => (
        <a key={href} href={href} aria-current={currentPage(target === path)}>
          {name}
        </a>
      ))}
    </nav>
  );
}
