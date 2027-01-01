import type { ReactNode } from "react";

export interface Step {
  /** The name of its scene on the desktop. */
  readonly scene: string;
  readonly title: string;
  readonly text: ReactNode;
  /** The commands below the desktop. */
  readonly commands?: readonly string[];
}
