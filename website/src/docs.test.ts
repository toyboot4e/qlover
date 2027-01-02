import { describe, expect, it } from "bun:test";
import { assert, property, string, stringMatching } from "fast-check";
import { docToMarkdown, loadDocs, parseDescriptions, parseDoc, resolveLink } from "./docs.ts";

const slugs = stringMatching(/^[a-z]+(?:[_-][a-z]+)*$/u);
const lines = stringMatching(/^[A-Za-z][A-Za-z ,.]*$/u);
const github = "https://github.com/toyboot4e/qlover/blob/main";

describe("parseDoc", () => {
  it("splits the title from the body", async () => {
    await assert(
      property(slugs, lines, lines, lines, (slug, title, description, body) => {
        const doc = parseDoc(slug, `# ${title}\n\n${body}`, description);
        expect(doc).toEqual({ slug, title, description, body });
      }),
    );
  });

  it("rejects a source without a title", async () => {
    await assert(
      property(
        slugs,
        string().filter((text) => !text.startsWith("# ")),
        (slug, text) => {
          expect(() => parseDoc(slug, text, "")).toThrow(`${slug}.md`);
        },
      ),
    );
  });

  it("rejects a doc that the README does not describe", () => {
    expect(() => parseDoc("keys", "# Keys\n", undefined)).toThrow("keys.md");
  });
});

it("parseDescriptions reads back a list of docs", async () => {
  await assert(
    property(slugs, lines, (slug, description) => {
      const readme = `# docs\n\n- [${slug}.md](${slug}.md): ${description}\n`;
      expect(parseDescriptions(readme).get(slug)).toBe(description);
    }),
  );
});

describe("resolveLink", () => {
  it("keeps links within the page and to other sites", async () => {
    await assert(
      property(slugs, (name) => {
        expect(resolveLink(`#${name}`)).toBe(`#${name}`);
        expect(resolveLink(`https://${name}.org/a.md#b`)).toBe(`https://${name}.org/a.md#b`);
      }),
    );
  });

  it("leads to the docs on the site, and to GitHub for other files", () => {
    expect(resolveLink("keys.md#plover-hid")).toBe("/docs/keys/#plover-hid");
    expect(resolveLink("dev/release.md")).toBe(`${github}/docs/dev/release.md`);
    expect(resolveLink("../README.md#running")).toBe(`${github}/README.md#running`);
  });
});

it("docToMarkdown puts the title and description above the body", async () => {
  await assert(
    property(slugs, lines, lines, lines, (slug, title, description, body) => {
      const markdown = docToMarkdown({ slug, title, description, body });
      expect(markdown).toBe(`# ${title}\n\n> ${description}\n\n${body}`);
    }),
  );
});

it("loadDocs gives every doc its own title", async () => {
  const titles = (await loadDocs()).map((doc) => doc.title);
  expect(titles.length).toBeGreaterThan(0);
  expect(new Set(titles).size).toBe(titles.length);
});
