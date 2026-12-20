import { cp, rm } from "node:fs/promises";
import { build as bundle, write } from "bun";
import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { type Doc, docToMarkdown, loadDocs } from "./docs.ts";
import { renderMarkdown } from "./markdown.ts";
import { Demo } from "./pages/Demo.tsx";
import { DocPage } from "./pages/DocPage.tsx";
import { DocsIndex } from "./pages/DocsIndex.tsx";
import { Download } from "./pages/Download.tsx";
import { Home } from "./pages/Home.tsx";
import { NotFound } from "./pages/NotFound.tsx";
import { site } from "./site.ts";

const publicDir = new URL("../public/", import.meta.url);
const stylesheet = new URL("styles/site.css", import.meta.url);

/** A file of the built site, at a path relative to `dist/`. */
interface Output {
  readonly path: string;
  readonly content: string;
}

function page(path: string, element: ReactElement): Output {
  return { path, content: `<!doctype html>${renderToStaticMarkup(element)}` };
}

async function docOutputs(doc: Doc, docs: readonly Doc[]): Promise<readonly Output[]> {
  const content = await renderMarkdown(doc.body);
  return [
    page(`docs/${doc.slug}/index.html`, <DocPage doc={doc} docs={docs} content={content} />),
    { path: `docs/${doc.slug}.md`, content: docToMarkdown(doc) },
  ];
}

/** The index for language models, as proposed at https://llmstxt.org. */
function llmsTxt(docs: readonly Doc[]): string {
  const links = docs.map((doc) => `- [${doc.title}](/docs/${doc.slug}.md): ${doc.description}`);
  return `# ${site.name}\n\n> ${site.tagline}\n\n## Docs\n\n${links.join("\n")}\n`;
}

export const distDir = new URL("../dist/", import.meta.url);

/** The pages and text files of the site, without `public/` and the stylesheet. */
export async function renderSite(): Promise<readonly Output[]> {
  const docs = await loadDocs();
  return [
    page("index.html", <Home />),
    page("download/index.html", <Download />),
    page("demo/index.html", <Demo />),
    page("docs/index.html", <DocsIndex docs={docs} />),
    page("404.html", <NotFound />),
    { path: "llms.txt", content: llmsTxt(docs) },
    ...(await Promise.all(docs.map((doc) => docOutputs(doc, docs)))).flat(),
  ];
}

/** Builds the site into `dist/` and returns the number of files written, besides `public/`. */
export async function build(): Promise<number> {
  const outputs = await renderSite();
  await rm(distDir, { recursive: true, force: true });
  await cp(publicDir, distDir, { recursive: true });
  const styles = await bundle({
    entrypoints: [stylesheet.pathname],
    outdir: distDir.pathname,
    minify: true,
    throw: false,
  });
  if (!styles.success) {
    throw new AggregateError(styles.logs, "Failed to bundle the stylesheet");
  }
  await Promise.all(outputs.map((output) => write(new URL(output.path, distDir), output.content)));
  return outputs.length + styles.outputs.length;
}
