/** What the scripts that update this repository share. */

import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { semver, spawn } from "bun";

const RELEASE = /^v?\d+\.\d+\.\d+$/u;

export interface Outdated {
  name: string;
  current: string;
  latest: string;
}

export const ROOT = resolve(import.meta.dir, "..");

/** Returns the highest version among the tags that start with `prefix`, without prereleases. */
export async function latestRelease(url: string, prefix = ""): Promise<string> {
  const tags = await run(["git", "ls-remote", "--tags", "--refs", url]);
  const start = `refs/tags/${prefix}`;
  const versions = tags
    .split("\n")
    .map((line) => line.split("\t")[1] ?? "")
    .filter((tag) => tag.startsWith(start))
    .map((tag) => tag.slice(start.length))
    .filter((version) => RELEASE.test(version));
  const latest = versions.sort(semver.order).at(-1);
  if (latest === undefined) {
    throw new Error(`${url} has no releases`);
  }
  return latest;
}

export async function outdated<T>(
  items: T[],
  check: (item: T) => Promise<Outdated>,
): Promise<Outdated[]> {
  const checked = await Promise.all(items.map(check));
  return checked.filter(({ current, latest }) => current !== latest);
}

export async function revision(url: string, ref: string): Promise<string> {
  const [rev] = (await run(["git", "ls-remote", url, ref], "stdout")).split("\t");
  if (rev === undefined || rev === "") {
    throw new Error(`${url} has no ${ref}`);
  }
  return rev;
}

export function read(path: string): string {
  return readFileSync(join(ROOT, path), "utf8");
}

export function write(path: string, content: string): void {
  writeFileSync(join(ROOT, path), content);
}

/** Returns the output, by default with that to stderr after it, as Cargo reports updates there. */
export async function run(command: string[], output: "all" | "stdout" = "all"): Promise<string> {
  const child = spawn(command, { cwd: ROOT, stdin: "ignore", stdout: "pipe", stderr: "pipe" });
  const [stdout, stderr, status] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  if (status !== 0) {
    // Cargo reports every retry before the cause.
    throw new Error(`${command.join(" ")} failed: ${stderr.trim().split("\n").at(-1)?.trim()}`);
  }
  if (output === "stdout") {
    return stdout;
  }
  return stdout + stderr;
}
