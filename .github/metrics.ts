/** Measures the size, dependencies, build time and speed of qlover, and compares them over time. */

import { existsSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import process from "node:process";
import { env, spawnSync } from "bun";

const ENTRIES = 100_000;
const ROUNDS = 15;
const CHARTED_COMMITS = 30;
const LINE_END = /\r?\n/u;
const REPEATED = / \(\*\)$/u;
const SUFFIXES: Partial<Record<NodeJS.Platform, string>> = { win32: ".exe" };
const SUFFIX = SUFFIXES[process.platform] ?? "";
const PLUGINS = "QLOVER_PLUGINS";
const INDENT = 2;
const USAGE_ERROR = 2;
const MS_PER_S = 1000;
const BYTES_PER_MB = 1e6;
const DECIMALS = 3;
const PERCENT = 100;
const SHORT = 7;

const TITLES = {
  sizeTui: "Size without the GUI (MB)",
  sizeGui: "Size with the GUI (MB)",
  crates: "Dependencies (crates)",
  build: "Clean release build (s)",
  load: `Loading ${ENTRIES} entries (relative to \`JSON.parse\`)`,
};
type Key = keyof typeof TITLES;
const KEYS: Key[] = ["sizeTui", "sizeGui", "crates", "build", "load"];

/** How much a metric may grow in one step. Timings on shared runners are too noisy to fail on. */
const FAIL_ABOVE: Partial<Record<Key, number>> = { sizeTui: 0.05, sizeGui: 0.05 };
const WARN_ABOVE: Partial<Record<Key, number>> = { build: 0.25, load: 0.25 };

/** The toolchain is a nightly, which can change the metrics without a commit. */
type Metrics = Record<Key, number> & { rustc: string };
/** Records from before a metric was added lack it. */
type Commit = { commit: string; date: string } & Partial<Metrics>;

const USAGE = `usage: metrics.ts measure
       metrics.ts report HISTORY_DIRECTORY COMMIT MEASURED`;

function main(): void {
  const [command, ...args] = process.argv.slice(2);
  const [history, commit, measured, ...extra] = args;
  if (command === "measure" && args.length === 0) {
    console.info(JSON.stringify(measure(), null, INDENT));
  } else if (command === "report" && history && commit && measured && extra.length === 0) {
    const metrics: Metrics = JSON.parse(readFileSync(measured, "utf8"));
    report(history, commit, metrics);
  } else {
    console.error(USAGE);
    process.exit(USAGE_ERROR);
  }
}

/** Builds qlover with and without the GUI in an empty directory, without any cache, and returns their metrics. */
function measure(): Metrics {
  // Downloads are left out of the build time.
  run(["cargo", "fetch", "--locked"]);
  const directory = mkdtempSync(join(tmpdir(), "qlover-metrics-"));
  try {
    const command = ["cargo", "build", "--locked", "--release", "--target-dir", directory];
    const build = round(milliseconds(command) / MS_PER_S);
    const binary = join(directory, "release", `qlover${SUFFIX}`);
    const sizeGui = round(statSync(binary).size / BYTES_PER_MB);
    run([...command, "--package", "qlover-app", "--no-default-features"]);
    const sizeTui = round(statSync(binary).size / BYTES_PER_MB);
    const load = measureLoad(binary, directory);
    return {
      rustc: run(["rustc", "--version"]).trim(),
      sizeTui,
      sizeGui,
      crates: crates(),
      build,
      load,
    };
  } finally {
    rmSync(directory, { recursive: true });
  }
}

/** Counts the crates that qlover depends on, without those of this workspace. */
function crates(): number {
  const tree = run(["cargo", "tree", "--workspace", "--locked", "--edges=normal", "--prefix=none"]);
  const lines = tree.split(LINE_END).map((line) => line.replace(REPEATED, ""));
  return new Set(lines.filter((line) => line !== "" && !line.startsWith("qlover"))).size;
}

/** Times `qlover doctor` on a large dictionary, relative to parsing the same file as plain JSON. */
function measureLoad(qlover: string, directory: string): number {
  const text = JSON.stringify(dictionary(), null, 0);
  const config = join(directory, "config.toml");
  writeFileSync(join(directory, "main.json"), text);
  writeFileSync(config, 'default_profile = "a"\n[profiles.a]\ndictionaries = ["main.json"]\n');

  env[PLUGINS] = resolve("qlover/testdata/plugins");
  const loads: number[] = [];
  const parses: number[] = [];
  for (let i = 0; i < ROUNDS; i += 1) {
    // They alternate, so that a slow moment of the machine affects both sides.
    loads.push(milliseconds([qlover, "--config", config, "doctor"]));
    const start = performance.now();
    JSON.parse(text);
    parses.push(performance.now() - start);
  }
  return round(median(loads) / median(parses));
}

/** Returns distinct outlines of one to three strokes, the same on every run. */
function dictionary(): Record<string, string> {
  const strokes = ["S", "T", "K", "P", "W", "H", "R", "TK", "PW", "HR"].flatMap((start) =>
    ["A", "O", "E", "U", "AO"].flatMap((vowel) =>
      ["", "F", "R", "P", "B", "L", "G", "T", "S", "D"].map((end) => start + vowel + end),
    ),
  );
  const entries: Record<string, string> = {};
  for (let i = 0; i < ENTRIES; i += 1) {
    const outline: string[] = [];
    for (let rest = i + 1; rest > 0; rest = Math.floor((rest - 1) / strokes.length)) {
      outline.push(strokes[(rest - 1) % strokes.length] ?? "");
    }
    entries[outline.join("/")] = `word${i}`;
  }
  return entries;
}

/** Returns how long a command takes. */
function milliseconds(command: string[]): number {
  const start = performance.now();
  run(command);
  return performance.now() - start;
}

/** Returns the output of a command. */
function run(command: string[]): string {
  // Without `env`, Bun leaves out the variables set since the start.
  const result = spawnSync(command, { env, stdout: "pipe", stderr: "pipe" });
  if (!result.success) {
    throw new Error(`${command.join(" ")} failed: ${result.stdout}${result.stderr}`);
  }
  return result.stdout.toString();
}

function median(values: number[]): number {
  return values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)] ?? Number.NaN;
}

function round(value: number): number {
  return Number(value.toFixed(DECIMALS));
}

/** Prints a comparison with the last commit, and updates the history and its charts. */
function report(directory: string, commit: string, metrics: Metrics): void {
  const path = join(directory, "history.jsonl");
  let lines: string[] = [];
  if (existsSync(path)) {
    lines = readFileSync(path, "utf8").trim().split("\n");
  }
  // A commit that runs again replaces its record.
  const history = lines
    .map((line): Commit => JSON.parse(line))
    .filter((record) => record.commit !== commit);
  const previous = history.at(-1);

  history.push({ commit, date: new Date().toISOString(), ...metrics });
  writeFileSync(path, history.map((record) => `${JSON.stringify(record)}\n`).join(""));
  writeFileSync(join(directory, "README.md"), charts(history));

  if (!compare(previous, metrics)) {
    process.exitCode = 1;
  }
}

/** Prints a table of changes, and returns whether they are within the limits. */
function compare(previous: Commit | undefined, current: Metrics): boolean {
  console.info("| Metric | Value | Change |\n| --- | ---: | ---: |");
  const passed = KEYS.map((key) => compareMetric(key, previous?.[key], current[key]));
  if (previous?.rustc !== undefined && previous.rustc !== current.rustc) {
    console.info(`\nThe compiler changed too, from ${previous.rustc} to ${current.rustc}.`);
  }
  return !passed.includes(false);
}

/** Prints a row of the table, and returns whether the change is within the limit. */
function compareMetric(key: Key, old: number | undefined, value: number): boolean {
  if (old === undefined) {
    console.info(`| ${TITLES[key]} | ${value} | |`);
    return true;
  }
  const change = value / old - 1;
  let percentage = `${(change * PERCENT).toFixed(1)}%`;
  if (change >= 0) {
    percentage = `+${percentage}`;
  }
  console.info(`| ${TITLES[key]} | ${value} | ${percentage} |`);
  const message = `${TITLES[key]} changed from ${old} to ${value} (${percentage})`;
  if (change > (FAIL_ABOVE[key] ?? Number.POSITIVE_INFINITY)) {
    console.error(`::error::${message}`);
    return false;
  }
  if (change > (WARN_ABOVE[key] ?? Number.POSITIVE_INFINITY)) {
    console.error(`::warning::${message}`);
  }
  return true;
}

/** Returns a page of charts that GitHub renders. */
function charts(history: Commit[]): string {
  const parts = ["# Metrics\n\nCI writes this branch. All the records are in `history.jsonl`.\n"];
  for (const key of KEYS) {
    const points = history
      .map(({ commit, [key]: value }) => ({ commit, value }))
      .filter(({ value }) => value !== undefined)
      .slice(-CHARTED_COMMITS);
    const labels = points.map((point) => `"${point.commit.slice(0, SHORT)}"`).join(", ");
    const values = points.map((point) => point.value).join(", ");
    parts.push(
      `\n## ${TITLES[key]}\n\n\`\`\`mermaid\nxychart-beta\n    x-axis [${labels}]\n    line [${values}]\n\`\`\`\n`,
    );
  }
  return parts.join("");
}

main();
