import type { ReactElement, ReactNode } from "react";
import { currentPage, nav, site } from "../site.ts";
import "../styles/base.css";
import styles from "./Layout.module.css";

interface LayoutProps {
  /** The page title, or `undefined` for the home page. */
  readonly title: string | undefined;
  readonly description: string;
  /** The path of the page, to mark its navigation link. */
  readonly path: string;
  readonly children: ReactNode;
}

function pageTitle(title: string | undefined): string {
  if (title === undefined) {
    return site.name;
  }
  return `${title} · ${site.name}`;
}

function ExternalIcon(): ReactElement {
  return (
    <svg
      className={styles.external}
      role="img"
      aria-label="(external site)"
      viewBox="0 0 12 12"
      width="10"
      height="10"
    >
      <path d="M4.5 2H2v8h8V7.5M7 1.5h3.5V5M10.5 1.5 5.5 6.5" />
    </svg>
  );
}

export function Layout({ title, description, path, children }: LayoutProps): ReactElement {
  return (
    <html lang="en">
      <head>
        <meta charSet="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <title>{pageTitle(title)}</title>
        <meta name="description" content={description} />
        <meta name="color-scheme" content="light dark" />
        <link rel="icon" href="/favicon.svg" type="image/svg+xml" />
        <link rel="stylesheet" href="/site.css" />
        {/* biome-ignore lint/performance/noSyncScripts: a later script flashes the wrong theme first */}
        <script src="/theme.js" />
        <script src="/copy.js" defer={true} />
      </head>
      <body>
        <header className={styles.header}>
          <div className={styles.bar}>
            <a className={styles.name} href="/">
              <img src="/favicon.svg" alt="" width="28" height="28" />
              {site.name}
            </a>
            <nav aria-label="Main">
              <ul>
                {nav.map((item) => (
                  <li key={item.href}>
                    <a href={item.href} aria-current={currentPage(path.startsWith(item.section))}>
                      {item.label}
                    </a>
                  </li>
                ))}
                <li>
                  <a href={site.repository}>
                    GitHub
                    <ExternalIcon />
                  </a>
                </li>
              </ul>
            </nav>
            <select
              id="theme"
              className={styles.theme}
              aria-label="Theme"
              autoComplete="off"
              hidden={true}
            >
              <option value="system">System</option>
              <option value="light">Light</option>
              <option value="dark">Dark</option>
            </select>
          </div>
        </header>
        <main>{children}</main>
      </body>
    </html>
  );
}
