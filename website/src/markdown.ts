import rehypeShiki from "@shikijs/rehype";
import { toJsxRuntime } from "hast-util-to-jsx-runtime";
import type { ReactElement } from "react";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import rehypeSlug from "rehype-slug";
import remarkGfm from "remark-gfm";
import remarkParse from "remark-parse";
import remarkRehype from "remark-rehype";
import { unified } from "unified";
import { codeThemes } from "./highlight.ts";

const processor = unified()
  .use(remarkParse)
  .use(remarkGfm)
  .use(remarkRehype)
  .use(rehypeSlug)
  .use(rehypeShiki, {
    themes: codeThemes,
    defaultColor: false,
    langs: [],
    lazy: true,
  });

export async function renderMarkdown(markdown: string): Promise<ReactElement> {
  const tree = await processor.run(processor.parse(markdown));
  // biome-ignore lint/style/useNamingConvention: the option is named after React's export.
  return toJsxRuntime(tree, { Fragment, jsx, jsxs });
}
