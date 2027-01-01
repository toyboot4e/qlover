import { describe, expect, it } from "bun:test";
import { Glob } from "bun";
import { renderSite } from "./build.tsx";
import { pictures } from "./tour/pictures.ts";

const attributePattern = /\s(?:href|src)="(?<url>[^"]*)"/gu;
const idPattern = /\sid="(?<id>[^"]*)"/gu;
const markdownLinkPattern = /\]\((?<url>\/[^)]*)\)/gu;
const titlePattern = /<title>[^<]+<\/title>/u;

const outputs = await renderSite();
const publicFiles = await Array.fromAsync(
  new Glob("**").scan({ cwd: new URL("../public/", import.meta.url).pathname }),
);
const servedPaths = new Set([
  ...outputs.map((output) => output.path),
  ...publicFiles,
  ...pictures.keys(),
  "site.css",
]);

/** The file under `dist/` that a root-relative URL is served from. */
function servedPath(url: string): string {
  const path = url.slice(1);
  if (path === "" || path.endsWith("/")) {
    return `${path}index.html`;
  }
  return path;
}

function contentOf(path: string): string {
  return outputs.find((output) => output.path === path)?.content ?? "";
}

function ids(html: string): readonly string[] {
  return Array.from(html.matchAll(idPattern), ({ groups: { id = "" } = {} }) => id);
}

interface Link {
  /** The file under `dist/` the link points to. */
  readonly path: string;
  readonly fragment: string | undefined;
}

function linkedPath(page: string, target: string): string {
  if (target === "") {
    return page;
  }
  return servedPath(target);
}

/** The links and resources of a page that stay on the site. */
function internalLinks(page: string, html: string): readonly Link[] {
  return Array.from(html.matchAll(attributePattern), ({ groups: { url = "" } = {} }) => url)
    .map((url) => url.replaceAll("&amp;", "&").split("#"))
    .filter(([target = ""]) => target === "" || target.startsWith("/"))
    .map(([target = "", fragment]) => ({ path: linkedPath(page, target), fragment }));
}

const pages = outputs
  .filter((output) => output.path.endsWith(".html"))
  .map((output) => ({ ...output, links: internalLinks(output.path, output.content) }));

it("gives every output its own path", () => {
  expect(new Set(outputs.map((output) => output.path)).size).toBe(outputs.length);
});

describe.each(pages)("$path", ({ content, links }) => {
  it("is a complete HTML document", () => {
    expect(content).toStartWith("<!doctype html><html");
    expect(content).toMatch(titlePattern);
  });

  it("links only to files the site has", () => {
    for (const link of links) {
      expect(servedPaths).toContain(link.path);
    }
  });

  it("links only to anchors the site has", () => {
    const anchors = links.filter(
      (link): link is Link & { readonly fragment: string } => link.fragment !== undefined,
    );
    for (const link of anchors) {
      expect(ids(contentOf(link.path))).toContain(link.fragment);
    }
  });
});

it("lists only Markdown pages the site has in llms.txt", () => {
  const urls = Array.from(
    contentOf("llms.txt").matchAll(markdownLinkPattern),
    ({ groups: { url = "" } = {} }) => url,
  );
  expect(urls.length).toBeGreaterThan(0);
  for (const url of urls) {
    expect(url).toEndWith(".md");
    expect(servedPaths).toContain(servedPath(url));
  }
});
