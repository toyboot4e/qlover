#!/usr/bin/env bun

/** Prints every Rust comment that is not a docstring, with the line of code below it. */

import { readFileSync } from "node:fs";
import process from "node:process";
import { spawnSync } from "bun";

interface Match {
  file: string;
  text: string;
  range: { start: { line: number } };
}

const RULE = `
id: comments
language: rust
rule:
  any:
    - kind: line_comment
    - kind: block_comment
`;
const DOC_COMMENT = /^(?:\/\/\/(?!\/)|\/\/!|\/\*\*(?![*/])|\/\*!)/u;

const paths = process.argv.slice(2);
if (paths.length === 0) {
  process.chdir(`${import.meta.dir}/..`);
  paths.push("qlover", "qlover-app", "qlover-core", "qlover-firmware", "qlover-gui", "qlover-tui");
}

const { exitCode, stdout } = spawnSync(
  ["ast-grep", "scan", "--inline-rules", RULE, "--json=compact", ...paths],
  { stderr: "inherit" },
);
if (exitCode !== 0) {
  process.exit(exitCode);
}

const matches: Match[] = JSON.parse(stdout.toString());
const comments = new Map<string, Map<number, number>>();
for (const { file, text, range } of matches.filter((match) => !DOC_COMMENT.test(match.text))) {
  const heights = comments.get(file) ?? new Map<number, number>();
  heights.set(range.start.line, text.trimEnd().split("\n").length);
  comments.set(file, heights);
}

for (const [file, heights] of [...comments].sort(([a], [b]) => a.localeCompare(b))) {
  const lines = readFileSync(file, "utf8").replace(/\n$/u, "").split("\n");
  let end = 0;
  for (const start of [...heights.keys()].sort((a, b) => a - b)) {
    if (start >= end) {
      end = start;
      // Comments on neighboring lines are one.
      for (let height = heights.get(end); height !== undefined; height = heights.get(end)) {
        end += height;
      }
      console.info([`${file}:${start + 1}`, ...lines.slice(start, end + 1), ""].join("\n"));
    }
  }
}
