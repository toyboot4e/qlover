import type { ReactElement } from "react";
import { currentPage } from "../site.ts";
import styles from "./Platforms.module.css";

const platforms = [
  // `public/platform.js` opens another platform without the fragment.
  { path: "/", href: "/#macos", name: "macOS" },
  { path: "/windows/", href: "/windows/", name: "Windows" },
  { path: "/linux-x11/", href: "/linux-x11/", name: "Linux (X11)" },
  { path: "/linux-wayland/", href: "/linux-wayland/", name: "Linux (Wayland)" },
  { path: "/nix/", href: "/nix/", name: "Nix" },
  { path: "/cargo/", href: "/cargo/", name: "Cargo" },
] as const;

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
