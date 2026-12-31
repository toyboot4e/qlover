#!/usr/bin/env bun
/** Reports what is outdated in this repository, and updates it. */

import { globSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import process from "node:process";

interface Outdated {
  name: string;
  current: string;
  latest: string;
}
interface Source {
  title: string;
  find: () => Promise<Outdated[]>;
  update?: () => Promise<void>;
}

type Dependencies = Record<string, string | { version?: string; path?: string }>;
interface CargoTables {
  dependencies?: Dependencies;
  "dev-dependencies"?: Dependencies;
  "build-dependencies"?: Dependencies;
}
interface CargoToml extends CargoTables {
  target?: Record<string, CargoTables>;
}
interface Workspace {
  workspace: { members: string[] };
}
type CrateKind = "compatible" | "breaking" | "held";

interface FlakeNode {
  locked?: { rev: string };
  original?: { owner: string; repo: string; ref?: string; rev?: string };
}
interface FlakeLock {
  nodes: Record<string, FlakeNode>;
}

const ROOT = resolve(import.meta.dir, "..");
const SHORT = 10;

const CRATE =
  /^ *(?:Updating|Unchanged) (?<name>\S+) v(?<current>\S+)(?: -> v(?<compatible>\S+))?(?: \(available: v(?<latest>[^\s,)]+).*\))?$/gmu;
const PLAIN_VERSION = /^\d/u;

const MBX = "nix/mbx.nix";
const MBX_URL = "https://github.com/jdx/mr-boxington";
const MBX_VERSION = /version = "(?<version>[^"]+)"/u;
const MBX_BINARY = /(?<start>target = "(?<target>[^"]+)";\s*hash = ")[^"]+/gu;

const WORKFLOWS = ".github/workflows/*.{yml,yaml}";
const ACTION =
  /(?<=uses: *)(?<name>(?<repo>[\w.-]+\/[\w.-]+)[\w./-]*)@(?<prefix>(?:[\w-]+\/)?)(?<version>v[\d.]+)/gu;

const PACKAGE_JSON = "website/package.json";
/** A package in `package.json`, that in its `packageManager`, or one that a workflow runs with `npx`. */
const NPM_PACKAGE =
  /(?<start>"(?<dependency>[^"\s]+)": "|"packageManager": "(?<manager>\w+)@|--package (?<tool>@?[\w./-]+)@)(?<version>\d+\.\d+\.\d+)(?=["\s])/gu;

const SOURCES: Source[] = [
  {
    title: "Breaking updates of crates",
    find: () => findCrates("breaking"),
    update: updateRequirements,
  },
  {
    title: "Crates",
    find: () => findCrates("compatible"),
    update: async () => {
      await run(["cargo", "update"]);
    },
  },
  {
    title: "Crates held back on purpose or by other crates",
    find: () => findCrates("held"),
  },
  {
    title: "Flake inputs, with Rust and the linters",
    find: findInputs,
    update: async () => {
      await run(["nix", "flake", "update"]);
    },
  },
  { title: "mbx", find: findMbx, update: updateMbx },
  { title: "GitHub Actions", find: findActions, update: updateActions },
  { title: "npm packages", find: findPackages, update: updatePackages },
];

async function main(): Promise<void> {
  const [mode, ...rest] = process.argv.slice(2);
  if ((mode !== "report" && mode !== "update") || rest.length > 0) {
    throw new Error("usage: update.ts report|update");
  }
  if (mode === "update") {
    for (const { title, update } of SOURCES) {
      if (update) {
        console.log(`Updating: ${title}`);
        await attempt(title, update);
      }
    }
    console.log();
  }
  const reports = await Promise.all(
    SOURCES.map(async (source) => ({ source, found: await attempt(source.title, source.find) })),
  );
  for (const { source, found } of reports) {
    if (found) {
      show(source, found);
    }
  }
}

/** Keeps a source that fails, such as one that is offline, from hiding the others. */
async function attempt<T>(title: string, action: () => Promise<T>): Promise<T | undefined> {
  try {
    return await action();
  } catch (error) {
    console.error(`error: ${title}: ${error instanceof Error ? error.message : error}`);
    process.exitCode = 1;
  }
}

function show({ title }: Source, found: Outdated[]): void {
  if (found.length === 0) {
    console.log(`${title}: up to date`);
    return;
  }
  console.log(`${title}: ${found.length} outdated`);
  const width = Math.max(...found.map(({ name }) => name.length));
  for (const { name, current, latest } of found) {
    console.log(`  ${name.padEnd(width)}  ${current} -> ${latest}`);
  }
}

async function findCrates(wanted: CrateKind): Promise<Outdated[]> {
  const raisable = new Set(
    requirements()
      .filter(([, version]) => PLAIN_VERSION.test(version))
      .map(([name]) => name),
  );
  const output = await run(["cargo", "update", "--dry-run", "--verbose", "--color", "never"]);
  return [...output.matchAll(CRATE)].flatMap(({ groups = {} }) => {
    const { name = "", current = "", compatible, latest } = groups;
    if (wanted === "compatible") {
      return compatible ? [{ name, current, latest: compatible }] : [];
    }
    const kind = raisable.has(name) ? "breaking" : "held";
    return latest && kind === wanted ? [{ name, current: compatible ?? current, latest }] : [];
  });
}

/** Returns the crates that the workspace asks for, with the versions, without its own. */
function requirements(): [string, string][] {
  const { workspace } = Bun.TOML.parse(read("Cargo.toml")) as unknown as Workspace;
  return workspace.members
    .map((member) => Bun.TOML.parse(read(join(member, "Cargo.toml"))) as CargoToml)
    .flatMap((manifest) => [manifest, ...Object.values(manifest.target ?? {})])
    .flatMap((table) => [
      table.dependencies,
      table["dev-dependencies"],
      table["build-dependencies"],
    ])
    .flatMap((dependencies) => Object.entries(dependencies ?? {}))
    .flatMap(([name, value]): [string, string][] => {
      const { version = "", path } = typeof value === "string" ? { version: value } : value;
      return path === undefined ? [[name, version]] : [];
    });
}

/** Leaves requirements such as `~1.0` alone, as they hold a crate back on purpose. */
async function updateRequirements(): Promise<void> {
  const held = requirements().filter(([, version]) => !PLAIN_VERSION.test(version));
  const exclude = [...new Set(held.map(([name]) => name))].flatMap((name) => ["--exclude", name]);
  await run(["cargo", "upgrade", "--incompatible", "allow", "--compatible", "ignore", ...exclude]);
}

/** Leaves out the inputs that `flake.nix` pins to a commit. */
function findInputs(): Promise<Outdated[]> {
  const { nodes } = JSON.parse(read("flake.lock")) as FlakeLock;
  const inputs = Object.entries(nodes).flatMap(([name, { locked, original }]) =>
    locked && original && !original.rev ? [{ name, locked, original }] : [],
  );
  return outdated(inputs, async ({ name, locked, original: { owner, repo, ref } }) => {
    const head = await revision(
      `https://github.com/${owner}/${repo}`,
      ref ? `refs/heads/${ref}` : "HEAD",
    );
    return { name, current: locked.rev.slice(0, SHORT), latest: head.slice(0, SHORT) };
  });
}

function findMbx(): Promise<Outdated[]> {
  const current = read(MBX).match(MBX_VERSION)?.groups?.version;
  if (!current) {
    throw new Error(`no version in ${MBX}`);
  }
  return outdated([current], async () => ({
    name: "mbx",
    current,
    latest: (await latestRelease(MBX_URL)).replace("v", ""),
  }));
}

async function updateMbx(): Promise<void> {
  const [found] = await findMbx();
  if (!found) {
    return;
  }
  const source = read(MBX);
  const targets = [...source.matchAll(MBX_BINARY)].map(({ groups }) => groups?.target ?? "");
  const hashes = new Map(
    await Promise.all(
      targets.map(async (target): Promise<[string, string]> => {
        const url = `${MBX_URL}/releases/download/v${found.latest}/mbx-${target}.tar.gz`;
        const output = await run(["nix", "store", "prefetch-file", "--json", url], "stdout");
        return [target, (JSON.parse(output) as { hash: string }).hash];
      }),
    ),
  );
  write(
    MBX,
    source
      .replace(MBX_VERSION, `version = "${found.latest}"`)
      .replace(MBX_BINARY, (_, start: string, target: string) => `${start}${hashes.get(target)}`),
  );
}

function workflows(): string[] {
  return globSync(WORKFLOWS, { cwd: ROOT });
}

function findActions(): Promise<Outdated[]> {
  const used = workflows().flatMap((path) => [...read(path).matchAll(ACTION)]);
  const actions = new Map(used.map(({ 0: action, groups = {} }) => [action, groups]));
  return outdated([...actions.values()], async ({ name = "", repo, prefix = "", version }) => ({
    name,
    current: `${prefix}${version}`,
    latest: `${prefix}${await latestRelease(`https://github.com/${repo}`, prefix)}`,
  }));
}

async function updateActions(): Promise<void> {
  const found = await findActions();
  if (found.length === 0) {
    return;
  }
  const latest = new Map(
    found.map(({ name, current, latest: newer }) => [`${name}@${current}`, `${name}@${newer}`]),
  );
  for (const path of workflows()) {
    write(
      path,
      read(path).replace(ACTION, (action) => latest.get(action) ?? action),
    );
  }
  await run(["gh-actions-lock", "--no-interactive"]);
}

function packageName(groups: Record<string, string | undefined> = {}): string {
  return groups.dependency ?? groups.manager ?? groups.tool ?? "";
}

function findPackages(): Promise<Outdated[]> {
  const used = [PACKAGE_JSON, ...workflows()].flatMap((path) => [
    ...read(path).matchAll(NPM_PACKAGE),
  ]);
  const packages = new Map(
    used.map(({ groups }) => {
      const name = packageName(groups);
      const current = groups?.version ?? "";
      return [`${name}@${current}`, { name, current }];
    }),
  );
  return outdated([...packages.values()], async ({ name, current }) => ({
    name,
    current,
    latest: await latestPackage(name),
  }));
}

async function updatePackages(): Promise<void> {
  const found = await findPackages();
  if (found.length === 0) {
    return;
  }
  const latest = new Map(found.map(({ name, current, latest: newer }) => [`${name}@${current}`, newer]));
  for (const path of [PACKAGE_JSON, ...workflows()]) {
    write(
      path,
      read(path).replace(NPM_PACKAGE, (match, ...rest) => {
        const groups = rest.at(-1) as Record<string, string | undefined>;
        const newer = latest.get(`${packageName(groups)}@${groups.version}`);
        return newer ? `${groups.start}${newer}` : match;
      }),
    );
  }
  await run(["bun", "install", "--cwd", "website"]);
}

async function latestPackage(name: string): Promise<string> {
  const response = await fetch(`https://registry.npmjs.org/${name}/latest`);
  if (!response.ok) {
    throw new Error(`the npm registry answers ${response.status} for ${name}`);
  }
  return ((await response.json()) as { version: string }).version;
}

/** Returns the highest version among the tags that start with `prefix`, without prereleases. */
async function latestRelease(url: string, prefix = ""): Promise<string> {
  const tags = await run(["git", "ls-remote", "--tags", "--refs", url]);
  const start = `refs/tags/${prefix}`;
  const versions = tags
    .split("\n")
    .map((line) => line.split("\t")[1] ?? "")
    .filter((tag) => tag.startsWith(start))
    .map((tag) => tag.slice(start.length))
    .filter((version) => /^v?\d+\.\d+\.\d+$/u.test(version));
  const latest = versions.sort(Bun.semver.order).at(-1);
  if (!latest) {
    throw new Error(`${url} has no releases`);
  }
  return latest;
}

async function outdated<T>(
  items: T[],
  check: (item: T) => Promise<Outdated>,
): Promise<Outdated[]> {
  const checked = await Promise.all(items.map(check));
  return checked.filter(({ current, latest }) => current !== latest);
}

async function revision(url: string, ref: string): Promise<string> {
  const [rev] = (await run(["git", "ls-remote", url, ref], "stdout")).split("\t");
  if (!rev) {
    throw new Error(`${url} has no ${ref}`);
  }
  return rev;
}

function read(path: string): string {
  return readFileSync(join(ROOT, path), "utf8");
}

function write(path: string, content: string): void {
  writeFileSync(join(ROOT, path), content);
}

/** Returns the output, by default with that to stderr after it, as Cargo reports updates there. */
async function run(command: string[], output: "all" | "stdout" = "all"): Promise<string> {
  const child = Bun.spawn(command, { cwd: ROOT, stdin: "ignore", stdout: "pipe", stderr: "pipe" });
  const [stdout, stderr, status] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  if (status !== 0) {
    // Cargo reports every retry before the cause.
    throw new Error(`${command.join(" ")} failed: ${stderr.trim().split("\n").at(-1)?.trim()}`);
  }
  return output === "all" ? stdout + stderr : stdout;
}

await main();
