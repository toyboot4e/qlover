import type { ReactElement, ReactNode } from "react";

interface ProseProps {
  readonly children: ReactNode;
}

/** Text content, such as a doc page, styled for reading. */
export function Prose({ children }: ProseProps): ReactElement {
  return <article className="prose">{children}</article>;
}
