#!/usr/bin/env bun

/** Prints every documented item of the crates `qlover` and `qlover-core` with its full docstring, read from rustdoc's JSON output. */

import { readFileSync } from "node:fs";
import process from "node:process";
import { spawnSync } from "bun";

type Id = number;
interface Implementation {
  trait: { path: string } | null;
  // biome-ignore lint/style/useNamingConvention: rustdoc names it.
  for: { resolved_path?: { path: string } };
  items: Id[];
}
/** What an item is, by the name of its kind. */
interface Inner {
  struct?: { kind: "unit" | { plain?: { fields: Id[] } } };
  enum?: { variants: Id[] };
  impl?: Implementation;
}
interface Item {
  // biome-ignore lint/style/useNamingConvention: rustdoc names it.
  crate_id: number;
  name: string | null;
  docs: string | null;
  span: { filename: string; begin: [number, number] } | null;
  inner: Inner;
}
interface Crate {
  index: Record<string, Item>;
}
interface Documented {
  file: string;
  line: number;
  text: string;
}

const CRATES = ["qlover", "qlover-core"];
const RUSTDOC = ["-Z", "unstable-options", "--output-format", "json", "--document-private-items"];

/** Returns the fields, variants and inherent methods of a type. */
function children({ struct: structure, enum: enumeration, impl }: Inner): Id[] {
  const ids = [...(enumeration?.variants ?? [])];
  if (structure !== undefined && structure.kind !== "unit") {
    ids.push(...(structure.kind.plain?.fields ?? []));
  }
  if (impl?.trait === null) {
    ids.push(...impl.items);
  }
  return ids;
}

function path(item: Item, parent: string | undefined): string {
  const { impl } = item.inner;
  if (impl !== undefined) {
    return `${impl.trait?.path ?? null} for ${impl.for.resolved_path?.path ?? null}`;
  }
  return [parent, item.name].filter((name) => typeof name === "string").join("::");
}

function documented(crate: string): Documented[] {
  const command = ["cargo", "rustdoc", "-p", crate, "--lib", "--quiet", "--", ...RUSTDOC];
  const { exitCode } = spawnSync(command, { stdout: "inherit", stderr: "inherit" });
  if (exitCode !== 0) {
    process.exit(exitCode);
  }
  const json = readFileSync(`target/doc/${crate.replace("-", "_")}.json`, "utf8");
  const { index }: Crate = JSON.parse(json);
  const items = Object.entries(index).filter(([, item]) => item.crate_id === 0);
  const parents = new Map(
    items.flatMap(([, { name, inner }]) => {
      const parent = name ?? inner.impl?.for.resolved_path?.path;
      return children(inner).map((id) => [String(id), parent] as const);
    }),
  );
  return items.flatMap(([id, item]) => {
    const { docs, span, inner } = item;
    if (docs === null || span === null) {
      return [];
    }
    const [line] = span.begin;
    const [kind] = Object.keys(inner);
    const lines = docs.split("\n").map((text) => `    ${text}\n`);
    const heading = `${span.filename}:${line} ${kind} ${path(item, parents.get(id))}\n`;
    return [{ file: span.filename, line, text: heading + lines.join("") }];
  });
}

/** Orders by code points, unlike `localeCompare`. */
function compareFiles(a: string, b: string): number {
  return Number(a > b) - Number(a < b);
}

process.chdir(`${import.meta.dir}/..`);
for (const crate of CRATES) {
  const items = documented(crate);
  items.sort((a, b) => compareFiles(a.file, b.file) || a.line - b.line);
  for (const { text } of items) {
    console.info(text);
  }
}
