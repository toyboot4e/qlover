import { createContext } from "react";

/** A system whose desktop is drawn, and the folder of the pictures of Qlover on it. */
export type System = "macos" | "windows";

export const SystemContext = createContext<System>("macos");
