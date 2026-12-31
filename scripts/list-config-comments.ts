#!/usr/bin/env bun
/** Prints every comment of the tracked configuration files, with the line below it. */

import { readFileSync } from "node:fs";
import process from "node:process";

const HASH_FILE =
  /(?:\.(?:toml|ya?ml|nix|mk)|(?:^|\/)(?:Justfile|Kconfig|CMakeLists\.txt|\.gitignore|\.gitattributes))$/u;
const SLASH_FILE = /\.(?:pkl|jsonc|dtsi)$/u;

// Strings come first, so that a comment sign in them is skipped. `#[` is an attribute of Rust in the tests of ast-grep.
const HASH = /"(?:\\.|[^"\\])*"|'[^']*'|(?<comment>(?<=^|\s)#(?![[!:]).*)/gu;
const SLASH = /"(?:\\.|[^"\\])*"|(?<comment>(?<=^|\s)(?:\/\/|\/\*).*)/gu;

/** Returns the column of the comment in a line, or -1. */
function commentColumn(line: string, pattern: RegExp): number {
  for (const match of line.matchAll(pattern)) {
    if (match.groups?.comment !== undefined) {
      return match.index;
    }
  }
  return -1;
}

const paths = process.argv.slice(2);
if (paths.length === 0) {
  process.chdir(`${import.meta.dir}/..`);
}

const { exitCode, stdout } = Bun.spawnSync(["git", "ls-files", "-z", "--", ...paths], {
  stderr: "inherit",
});
if (exitCode !== 0) {
  process.exit(exitCode);
}

const files = stdout
  .toString()
  .split("\0")
  .filter((file) => HASH_FILE.test(file) || SLASH_FILE.test(file));
if (files.length === 0) {
  console.error("no tracked configuration files in the given paths");
  process.exit(1);
}

for (const file of files) {
  const lines = readFileSync(file, "utf8").replace(/\n$/u, "").split("\n");
  const pattern = SLASH_FILE.test(file) ? SLASH : HASH;
  const isWhole = (line: string | undefined): boolean =>
    line !== undefined && commentColumn(line, pattern) === line.search(/\S/u) && line.trim() !== "";
  for (let start = 0; start < lines.length; start++) {
    if (commentColumn(lines[start] ?? "", pattern) < 0) {
      continue;
    }
    let end = start + 1;
    if (isWhole(lines[start])) {
      // Comments on neighboring lines are one.
      while (isWhole(lines[end])) {
        end++;
      }
      console.log([`${file}:${start + 1}`, ...lines.slice(start, end + 1), ""].join("\n"));
    } else {
      console.log([`${file}:${start + 1}`, lines[start], ""].join("\n"));
    }
    start = end - 1;
  }
}
