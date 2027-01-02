import type { ReactElement, ReactNode } from "react";
import { currentPage } from "../site.ts";
import { Prose } from "./Prose.tsx";
import styles from "./Sidebar.module.css";

/** The list of the pages, which narrow screens open below the button. */
const navId = "sidebar";

interface SidebarPage {
  readonly href: string;
  readonly title: string;
}

interface SidebarProps {
  /** What the pages are about, for screen readers. */
  readonly label: string;
  /** The button that opens the list on narrow screens. */
  readonly button: string;
  readonly pages: readonly SidebarPage[];
  /** The path of the page, to mark its link. */
  readonly path: string;
  readonly children: ReactNode;
}

/** Text beside a list of the pages that it belongs to. */
export function Sidebar({ label, button, pages, path, children }: SidebarProps): ReactElement {
  return (
    <div className={styles.page}>
      <div className={styles.toggle}>
        <button type="button" popoverTarget={navId}>
          <svg viewBox="0 0 20 20" aria-hidden="true">
            <path d="M3 5h14M3 10h14M3 15h14" />
          </svg>
          {button}
        </button>
      </div>
      <nav id={navId} className={styles.nav} aria-label={label} popover="auto">
        <ul>
          {pages.map(({ href, title }) => (
            <li key={href}>
              <a href={href} aria-current={currentPage(href === path)}>
                {title}
              </a>
            </li>
          ))}
        </ul>
      </nav>
      <Prose>{children}</Prose>
    </div>
  );
}
