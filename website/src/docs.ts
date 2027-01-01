import { file } from "bun";
import { site } from "./site.ts";

/** The docs of the repository that are on the site, in the order of its sidebar. */
const slugs = [
  "config",
  "platforms",
  "trouble_shooting",
  "systems",
  "plugins",
  "keys",
  "firmware",
  "nix",
  "updates",
  "plover-compat",
] as const;

const docsDir = new URL("../../docs/", import.meta.url);
const titlePattern = /^# (?<title>[^\n]+)\n/u;
const descriptionPattern = /^- \[[^\]]+\]\((?<slug>[^)]+)\.md\): (?<description>.+)$/gmu;
const docPattern = /^(?<slug>[a-z_-]+)\.md$/u;
const schemePattern = /^[a-z]+:/u;

/** The descriptions of the docs in the list of their README, by slug. */
export function parseDescriptions(readme: string): ReadonlyMap<string, string> {
  return new Map(
    Array.from(
      readme.matchAll(descriptionPattern),
      ({ groups: { slug = "", description = "" } = {} }) => [slug, description],
    ),
  );
}

export interface Doc {
  readonly slug: string;
  readonly title: string;
  readonly description: string;
  readonly body: string;
}

export function parseDoc(slug: string, source: string, description: string | undefined): Doc {
  const { title } = titlePattern.exec(source)?.groups ?? {};
  if (title === undefined) {
    throw new Error(`${slug}.md: expected a title in the first line`);
  }
  if (description === undefined) {
    throw new Error(`${slug}.md: expected a description in the README of the docs`);
  }
  return { slug, title, description, body: source.slice(source.indexOf("\n") + 1).trimStart() };
}

export async function loadDocs(): Promise<readonly Doc[]> {
  const descriptions = parseDescriptions(await file(new URL("README.md", docsDir)).text());
  return await Promise.all(
    slugs.map(async (slug) =>
      parseDoc(slug, await file(new URL(`${slug}.md`, docsDir)).text(), descriptions.get(slug)),
    ),
  );
}

/** Where a link in a doc leads on the site: to the doc there, or else to the file on GitHub. */
export function resolveLink(url: string): string {
  if (url.startsWith("#") || schemePattern.test(url)) {
    return url;
  }
  const [path = ""] = url.split("#");
  const { slug } = docPattern.exec(path)?.groups ?? {};
  const hash = url.slice(path.length);
  if (slugs.some((other) => other === slug)) {
    return `/docs/${slug}/${hash}`;
  }
  return new URL(path, `${site.repository}/blob/main/docs/`).href + hash;
}

/** The page as Markdown, served next to the HTML for readers that prefer plain text. */
export function docToMarkdown(doc: Doc): string {
  return `# ${doc.title}\n\n> ${doc.description}\n\n${doc.body}`;
}
