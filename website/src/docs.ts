import { file, Glob, YAML } from "bun";

const docsDir = new URL("../content/docs/", import.meta.url);
const frontmatterOpen = "---\n";
const frontmatterClose = "\n---\n";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

async function readDoc(name: string): Promise<Doc> {
  const source = await file(new URL(name, docsDir)).text();
  return parseDoc(name.slice(0, -".md".length), source);
}

export function parseDoc(slug: string, source: string): Doc {
  const end = source.indexOf(frontmatterClose, frontmatterOpen.length);
  if (!source.startsWith(frontmatterOpen) || end === -1) {
    throw new Error(`${slug}.md: expected frontmatter between --- lines`);
  }
  const data: unknown = YAML.parse(source.slice(frontmatterOpen.length, end));
  if (!isRecord(data)) {
    throw new Error(`${slug}.md: frontmatter is not a mapping`);
  }
  const { title, description, order } = data;
  if (typeof title !== "string" || typeof description !== "string" || typeof order !== "number") {
    throw new Error(`${slug}.md: frontmatter needs title, description and order`);
  }
  return { slug, title, description, order, body: source.slice(end + frontmatterClose.length) };
}

export interface Doc {
  readonly slug: string;
  readonly title: string;
  readonly description: string;
  readonly order: number;
  readonly body: string;
}

export async function loadDocs(): Promise<readonly Doc[]> {
  const names = await Array.fromAsync(new Glob("*.md").scan({ cwd: docsDir.pathname }));
  const docs = await Promise.all(names.map(readDoc));
  return docs.toSorted((a, b) => a.order - b.order);
}

/** The page as Markdown, served next to the HTML for readers that prefer plain text. */
export function docToMarkdown(doc: Doc): string {
  return `# ${doc.title}\n\n> ${doc.description}\n\n${doc.body}`;
}
