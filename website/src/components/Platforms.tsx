import type { ReactElement } from "react";
import { currentPage } from "../site.ts";
import styles from "./Platforms.module.css";

const platforms = [
  { href: "/", name: "macOS" },
  { href: "/windows/", name: "Windows" },
  { href: "/linux-x11/", name: "Linux (X11)" },
  { href: "/linux-wayland/", name: "Linux (Wayland)" },
  { href: "/nix/", name: "Nix" },
  { href: "/cargo/", name: "Cargo" },
] as const;

interface PlatformsProps {
  /** The path of the page that they are on. */
  readonly path: string;
}

/** Links to the instructions for each platform, which stay below the header. */
export function Platforms({ path }: PlatformsProps): ReactElement {
  return (
    <nav className={styles.platforms} aria-label="Platform">
      {platforms.map(({ href, name }) => (
        <a key={href} href={href} aria-current={currentPage(href === path)}>
          {name}
        </a>
      ))}
    </nav>
  );
}
