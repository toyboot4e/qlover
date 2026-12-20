import type { ReactElement } from "react";

interface CodeBlockProps {
  readonly lines: readonly string[];
}

export function CodeBlock({ lines }: CodeBlockProps): ReactElement {
  return (
    <pre className="code">
      <code>{lines.join("\n")}</code>
    </pre>
  );
}
