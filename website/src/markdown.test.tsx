import { expect, it } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { renderMarkdown } from "./markdown.ts";

async function html(markdown: string): Promise<string> {
  return renderToStaticMarkup(await renderMarkdown(markdown));
}

it("headings get slug ids to link to", async () => {
  expect(await html("## Chord modes")).toBe('<h2 id="chord-modes">Chord modes</h2>');
});

it("fenced code is highlighted for both color schemes", async () => {
  const code = await html("```rust\nfn main() {}\n```");
  expect(code).toContain('class="shiki shiki-themes github-light github-dark"');
  expect(code).toContain("--shiki-dark:");
});

it("fenced code has a button to copy it", async () => {
  expect(await html("```rust\nfn main() {}\n```")).toContain("data-copy");
});

it("GitHub Flavored Markdown tables are rendered", async () => {
  expect(await html("| a |\n| - |\n| b |")).toContain("<table>");
});

it("fenced code in a language Shiki does not know fails the build", async () => {
  await expect(renderMarkdown("```rustt\nfn main() {}\n```")).rejects.toThrow("rustt");
});
