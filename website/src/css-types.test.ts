import { describe, expect, it } from "bun:test";
import { file } from "bun";
import { bundleStylesheet } from "./build.tsx";
import { classNames, cssModules, typings, typingsPath } from "./css-types.ts";

const stylesheet = await (await bundleStylesheet()).text();
const modules = (await cssModules()).map((path) => ({
  name: path.slice(path.lastIndexOf("/src/") + 1),
  path,
}));

it("finds the CSS modules", () => {
  expect(modules.length).toBeGreaterThan(0);
});

describe.each(modules)("$name", ({ path }) => {
  it("has up-to-date typings, written by `bun run css-types`", async () => {
    expect(await file(typingsPath(path)).text()).toBe(await typings(path));
  });

  // The plugin and the stylesheet bundle scope the classes in separate builds.
  it("has its classes in the stylesheet under the names the pages use", async () => {
    const classes = Object.values(await classNames(path)).flatMap((names) => names.split(" "));
    expect(classes.length).toBeGreaterThan(0);
    for (const name of classes) {
      expect(stylesheet).toMatch(new RegExp(`\\.${name}(?![\\w-])`, "u"));
    }
  });
});
