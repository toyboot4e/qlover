import type { ComponentProps, ReactElement } from "react";
import { CodeFrame } from "./CodeFrame.tsx";

/** The code of a doc, with a button to copy it. */
export function DocCode(props: ComponentProps<"pre">): ReactElement {
  return (
    <CodeFrame>
      <pre {...props} />
    </CodeFrame>
  );
}
