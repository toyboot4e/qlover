import { toJsxRuntime } from "hast-util-to-jsx-runtime";
import type { ReactElement } from "react";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { createHighlighter } from "shiki";

/** Has the languages of the commands, and loads those of the docs once they come up. */
export const highlighter = await createHighlighter({
  themes: ["github-light", "github-dark"],
  langs: ["c", "nix", "powershell", "shellscript"],
  // Shiki does not know these, and devicetree sources have the syntax of C. What they stand for
  // has to be loaded above.
  langAlias: { dts: "c", udev: "text" },
});

export type Language = "nix" | "powershell" | "shellscript";

/** The themes of code, whose colors `base.css` picks from by the theme of the page. */
export const codeThemes = { light: "github-light", dark: "github-dark" } as const;

/** The `pre` of some code, with its colors. */
export function highlight(code: string, lang: Language): ReactElement {
  const tree = highlighter.codeToHast(code, { lang, themes: codeThemes, defaultColor: false });
  // biome-ignore lint/style/useNamingConvention: the option is named after React's export.
  return toJsxRuntime(tree, { Fragment, jsx, jsxs });
}
