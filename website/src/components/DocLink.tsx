import type { ComponentProps, ReactElement } from "react";
import { resolveLink } from "../docs.ts";

/** A link of a doc, which is written to work on GitHub. */
export function DocLink({ href = "", children }: ComponentProps<"a">): ReactElement {
  return <a href={resolveLink(href)}>{children}</a>;
}
