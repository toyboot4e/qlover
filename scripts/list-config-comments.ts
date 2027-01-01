#!/usr/bin/env bun

/** Prints every comment of the tracked configuration files, with the line below it. */

import { readFileSync } from "node:fs";
import process from "node:process";
import { spawnSync } from "bun";

const HASH_FILE =
  /(?:\.(?:toml|ya?ml|nix|mk)|(?:^|\/)(?:Justfile|Kconfig|CMakeLists\.txt|\.gitignore|\.gitattributes))$/u;
const SLASH_FILE = /\.(?:pkl|jsonc|dtsi)$/u;

// Strings come first, so that a comment sign in them is skipped. `#[` is an attribute of Rust in the tests of ast-grep.
const HASH = /"(?:\\.|[^"\\])*"|'[^']*'|(?<comment>(?<=^|\s)#(?![[!:]).*)/gu;
const SLASH = /"(?:\\.|[^"\\])*"|(?<comment>(?<=^|\s)(?:\/\/|\/\*).*)/gu;

const LAST_LINE_END = /\n$/u;
const NOT_SPACE = /\S/u;

/** Returns the column of the comment in a line, or -1. */
function commentColumn(line: string, pattern: RegExp): number {
  for (const match of line.matchAll(pattern)) {
    const { comment } = match.groups ?? {};
    if (comment !== undefined) {
      return match.index;
    }
  }
  return -1;
}

/** Returns whether a line is only a comment. */
function isWhole(line: string | undefined, pattern: RegExp): boolean {
  return (
    line !== undefined &&
    line.trim() !== "" &&
    commentColumn(line, pattern) === line.search(NOT_SPACE)
  );
}

function printComments(file: string): void {
  const lines = readFileSync(file, "utf8").replace(LAST_LINE_END, "").split("\n");
  let pattern = HASH;
  if (SLASH_FILE.test(file)) {
    pattern = SLASH;
  }
  let start = 0;
  while (start < lines.length) {
    let end = start + 1;
    if (isWhole(lines[start], pattern)) {
      // Comments on neighboring lines are one.
      while (isWhole(lines[end], pattern)) {
        end += 1;
      }
      console.info([`${file}:${start + 1}`, ...lines.slice(start, end + 1), ""].join("\n"));
    } else if (commentColumn(lines[start] ?? "", pattern) >= 0) {
      console.info([`${file}:${start + 1}`, lines[start], ""].join("\n"));
    }
    start = end;
  }
}

const paths = process.argv.slice(2);
if (paths.length === 0) {
  process.chdir(`${import.meta.dir}/..`);
}

const { exitCode, stdout } = spawnSync(["git", "ls-files", "-z", "--", ...paths], {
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
  printComments(file);
}
