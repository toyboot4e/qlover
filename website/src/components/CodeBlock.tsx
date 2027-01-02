import type { ReactElement } from "react";
import { highlight, type Language } from "../highlight.ts";
import { CodeFrame } from "./CodeFrame.tsx";

interface CodeBlockProps {
  readonly lines: readonly string[];
  readonly lang?: Language;
}

/** Commands, with a button to copy them. */
export function CodeBlock({ lines, lang = "shellscript" }: CodeBlockProps): ReactElement {
  return <CodeFrame>{highlight(lines.join("\n"), lang)}</CodeFrame>;
}
