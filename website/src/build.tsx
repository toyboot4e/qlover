import { cp, rm } from "node:fs/promises";
import { build as bundle, write } from "bun";
import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { type Doc, docToMarkdown, loadDocs } from "./docs.ts";
import { renderMarkdown } from "./markdown.ts";
import { Demo } from "./pages/Demo.tsx";
import { DocPage } from "./pages/DocPage.tsx";
import { Home } from "./pages/Home.tsx";
import { LinuxWayland, LinuxX11 } from "./pages/linux.tsx";
import { NotFound } from "./pages/NotFound.tsx";
import { Cargo, Nix } from "./pages/platform.tsx";
import { Windows } from "./pages/Windows.tsx";
import { site } from "./site.ts";
import { convertPicture, pictures } from "./tour/pictures.ts";

const publicDir = new URL("../public/", import.meta.url);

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
    page("windows/index.html", <Windows />),
    page("linux-x11/index.html", <LinuxX11 />),
    page("linux-wayland/index.html", <LinuxWayland />),
    page("nix/index.html", <Nix />),
    page("cargo/index.html", <Cargo />),
    page("demo/index.html", <Demo />),
    page("404.html", <NotFound />),
    { path: "llms.txt", content: llmsTxt(docs) },
    ...(await Promise.all(docs.map((doc) => docOutputs(doc, docs)))).flat(),
  ];
}

/** The stylesheet of the site: the CSS that the pages import, bundled in import order. */
export async function bundleStylesheet(): Promise<Blob> {
  const result = await bundle({
    entrypoints: [import.meta.path],
    target: "bun",
    packages: "external",
    minify: true,
    throw: false,
  });
  const stylesheet = result.outputs.find((output) => output.path.endsWith(".css"));
  if (!result.success || stylesheet === undefined) {
    throw new AggregateError(result.logs, "Failed to bundle the stylesheet");
  }
  return stylesheet;
}

/** Builds the site into `dist/` and returns the number of files written, besides `public/`. */
export async function build(): Promise<number> {
  const [outputs, stylesheet, converted] = await Promise.all([
    renderSite(),
    bundleStylesheet(),
    Promise.all(
      Array.from(pictures, async ([path, source]) => ({
        path,
        content: await convertPicture(source),
      })),
    ),
  ]);
  await rm(distDir, { recursive: true, force: true });
  await cp(publicDir, distDir, { recursive: true });
  await Promise.all([
    write(new URL("site.css", distDir), stylesheet),
    ...[...outputs, ...converted].map(async (output) =>
      write(new URL(output.path, distDir), output.content),
    ),
  ]);
  return outputs.length + converted.length + 1;
}
