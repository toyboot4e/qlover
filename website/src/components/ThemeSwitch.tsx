import type { ReactElement } from "react";
import styles from "./ThemeSwitch.module.css";

const themes = [
  {
    name: "system",
    label: "Theme of the system",
    icon: "M2.5 3.5h15v10h-15zM7 17h6M10 13.5V17",
  },
  {
    name: "light",
    label: "Light theme",
    icon: "M13.5 10a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0M10 1.5v2M10 16.5v2M1.5 10h2M16.5 10h2M4 4l1.4 1.4M14.6 14.6 16 16M4 16l1.4-1.4M14.6 5.4 16 4",
  },
  {
    name: "dark",
    label: "Dark theme",
    icon: "M16.5 12A7 7 0 0 1 8 3.5 7 7 0 1 0 16.5 12z",
  },
] as const;

/** Chooses the theme of the page. `public/theme.js` shows it, as it does nothing without that. */
export function ThemeSwitch(): ReactElement {
  return (
    <fieldset id="theme" className={styles.themes} aria-label="Theme" hidden={true}>
      {themes.map(({ name, label, icon }) => (
        <button
          key={name}
          type="button"
          data-theme-choice={name}
          aria-label={label}
          aria-pressed={false}
          title={label}
        >
          <svg viewBox="0 0 20 20" aria-hidden="true">
            <path d={icon} />
          </svg>
        </button>
      ))}
    </fieldset>
  );
}
