import rehypeShiki from "@shikijs/rehype/core";
import { toJsxRuntime } from "hast-util-to-jsx-runtime";
import type { ReactElement } from "react";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import rehypeSlug from "rehype-slug";
import remarkGfm from "remark-gfm";
import remarkParse from "remark-parse";
import remarkRehype from "remark-rehype";
import { unified } from "unified";
import { DocCode } from "./components/DocCode.tsx";
import { DocLink } from "./components/DocLink.tsx";
import { codeThemes, highlighter } from "./highlight.ts";

const processor = unified()
  .use(remarkParse)
  .use(remarkGfm)
  .use(remarkRehype)
  .use(rehypeSlug)
  .use(rehypeShiki, highlighter, {
    themes: codeThemes,
    defaultColor: false,
    lazy: true,
  });

export async function renderMarkdown(markdown: string): Promise<ReactElement> {
  const tree = await processor.run(processor.parse(markdown));
  // biome-ignore lint/style/useNamingConvention: the option is named after React's export.
  return toJsxRuntime(tree, { Fragment, jsx, jsxs, components: { a: DocLink, pre: DocCode } });
}
