import { createContext } from "react";

/** A system whose desktop is drawn. */
export type System = "macos" | "wayland" | "windows" | "x11";

/** The folders of the pictures of Qlover on each system. */
export const pictureFolders = {
  macos: "macos",
  wayland: "linux",
  windows: "windows",
  x11: "linux",
} as const satisfies Record<System, string>;

export const SystemContext = createContext<System>("macos");
