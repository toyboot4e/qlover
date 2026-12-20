import { describe, expect, it } from "bun:test";
import {
  type Arbitrary,
  assert,
  constantFrom,
  integer,
  property,
  record,
  string,
  stringMatching,
} from "fast-check";
import { type Doc, docToMarkdown, loadDocs, parseDoc } from "./docs.ts";

const slugs = stringMatching(/^[a-z0-9]+(?:-[a-z0-9]+)*$/u);

const docs: Arbitrary<Doc> = record({
  slug: slugs,
  title: string(),
  description: string(),
  order: integer(),
  body: string(),
});

const fields = ["title", "description", "order"] as const;

function frontmatter(doc: Doc, omit?: (typeof fields)[number]): string {
  const lines = {
    title: `title: ${JSON.stringify(doc.title)}`,
    description: `description: ${JSON.stringify(doc.description)}`,
    order: `order: ${doc.order}`,
  };
  return fields
    .filter((field) => field !== omit)
    .map((field) => lines[field])
    .join("\n");
}

describe("parseDoc", () => {
  it("reads back the frontmatter and body it is given", async () => {
    await assert(
      property(docs, (doc) => {
        expect(parseDoc(doc.slug, `---\n${frontmatter(doc)}\n---\n${doc.body}`)).toEqual(doc);
      }),
    );
  });

  it("rejects a source without frontmatter", async () => {
    await assert(
      property(
        slugs,
        string().filter((text) => !text.startsWith("---\n")),
        (slug, text) => {
          expect(() => parseDoc(slug, text)).toThrow(`${slug}.md`);
        },
      ),
    );
  });

  it("rejects frontmatter that misses a field", async () => {
    await assert(
      property(docs, constantFrom(...fields), (doc, omit) => {
        const source = `---\n${frontmatter(doc, omit)}\n---\n${doc.body}`;
        expect(() => parseDoc(doc.slug, source)).toThrow("needs title, description and order");
      }),
    );
  });
});

describe("docToMarkdown", () => {
  it("puts the title and description above the body", async () => {
    await assert(
      property(docs, (doc) => {
        const markdown = docToMarkdown(doc);
        expect(markdown).toStartWith(`# ${doc.title}\n\n> ${doc.description}\n\n`);
        expect(markdown).toEndWith(doc.body);
      }),
    );
  });
});

describe("loadDocs", () => {
  it("loads the docs in content/ sorted by their distinct orders", async () => {
    const orders = (await loadDocs()).map((doc) => doc.order);
    expect(orders.length).toBeGreaterThan(0);
    expect(new Set(orders).size).toBe(orders.length);
    expect(orders).toEqual(orders.toSorted((a, b) => a - b));
  });
});
