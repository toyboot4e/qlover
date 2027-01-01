import type { ReactElement } from "react";

const shapes: ReadonlyMap<string, ReactElement> = new Map([
  [
    "Bin",
    <>
      <path fill="#dfeaf2" stroke="#8aa4b5" d="M3 4h10l-1.5 11h-7z" />
      <path fill="none" stroke="#1f78c8" strokeWidth="1.2" d="M6 9.5 8 6.5l2 3zM6 11.5h4" />
    </>,
  ],
  [
    "Explorer",
    <>
      <path fill="#d99a1c" d="M1 4a1 1 0 0 1 1-1h4l2 2h6a1 1 0 0 1 1 1v6H1z" />
      <path fill="#ffd35c" d="M1 6.5h14V13a1 1 0 0 1-1 1H2a1 1 0 0 1-1-1z" />
    </>,
  ],
  [
    "Notepad",
    <>
      <path
        fill="#8fd3f4"
        d="M3 1h10a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1z"
      />
      <path fill="#fff" d="M4 4.5h8V13H4z" />
      <path stroke="#3b82a8" d="M5.5 7h5M5.5 9h5M5.5 11h3" />
    </>,
  ],
  [
    "Terminal",
    <>
      <rect fill="#33383f" x="1" y="2" width="14" height="12" rx="1.5" />
      <path fill="none" stroke="#fff" strokeWidth="1.3" d="m4 5.5 2.5 2.5L4 10.5M8 11h4" />
    </>,
  ],
]);

const aliases: ReadonlyMap<string, string> = new Map([["Mousepad", "Notepad"]]);

/** Draws an icon that stands for that of an application of Windows or Linux. */
export function drawnIcon(name: string): ReactElement {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      {shapes.get(aliases.get(name) ?? name)}
    </svg>
  );
}
