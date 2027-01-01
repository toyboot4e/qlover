#!/usr/bin/env bun

/** Reports what is outdated in this repository, and updates it. */

import { globSync } from "node:fs";
import process from "node:process";
import { findCrates, updateRequirements } from "./crates.ts";
import {
  latestRelease,
  type Outdated,
  outdated,
  ROOT,
  read,
  revision,
  run,
  write,
} from "./repository.ts";

interface Source {
  title: string;
  find: () => Promise<Outdated[]>;
  update?: () => Promise<void>;
}

type Groups = Record<string, string | undefined>;

interface FlakeNode {
  locked?: { rev: string };
  original?: { owner: string; repo: string; ref?: string; rev?: string };
}
interface FlakeLock {
  nodes: Record<string, FlakeNode>;
}

const SHORT = 10;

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
        console.info(`Updating: ${title}`);
        // biome-ignore lint/performance/noAwaitInLoops: the updates write the same files.
        await attempt(title, update);
      }
    }
    console.info("");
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
    console.error(`${title}: ${error}`);
    process.exitCode = 1;
    return undefined;
  }
}

function show({ title }: Source, found: Outdated[]): void {
  if (found.length === 0) {
    console.info(`${title}: up to date`);
    return;
  }
  console.info(`${title}: ${found.length} outdated`);
  const width = Math.max(...found.map(({ name }) => name.length));
  for (const { name, current, latest } of found) {
    console.info(`  ${name.padEnd(width)}  ${current} -> ${latest}`);
  }
}

/** Leaves out the inputs that `flake.nix` pins to a commit. */
function findInputs(): Promise<Outdated[]> {
  const { nodes }: FlakeLock = JSON.parse(read("flake.lock"));
  const inputs = Object.entries(nodes).flatMap(([name, { locked, original }]) => {
    if (locked && original && original.rev === undefined) {
      return [{ name, locked, original }];
    }
    return [];
  });
  return outdated(inputs, async ({ name, locked, original: { owner, repo, ref } }) => {
    let branch = "HEAD";
    if (ref !== undefined) {
      branch = `refs/heads/${ref}`;
    }
    const head = await revision(`https://github.com/${owner}/${repo}`, branch);
    return { name, current: locked.rev.slice(0, SHORT), latest: head.slice(0, SHORT) };
  });
}

function findMbx(): Promise<Outdated[]> {
  const { version: current } = read(MBX).match(MBX_VERSION)?.groups ?? {};
  if (current === undefined) {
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
  const targets = [...source.matchAll(MBX_BINARY)].map(
    ({ groups: { target = "" } = {} }) => target,
  );
  const hashes = new Map(
    await Promise.all(
      targets.map(async (target): Promise<[string, string]> => {
        const url = `${MBX_URL}/releases/download/v${found.latest}/mbx-${target}.tar.gz`;
        const output = await run(["nix", "store", "prefetch-file", "--json", url], "stdout");
        const { hash }: { hash: string } = JSON.parse(output);
        return [target, hash];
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

function packageName({ dependency, manager, tool }: Groups = {}): string {
  return dependency ?? manager ?? tool ?? "";
}

function findPackages(): Promise<Outdated[]> {
  const used = [PACKAGE_JSON, ...workflows()].flatMap((path) => [
    ...read(path).matchAll(NPM_PACKAGE),
  ]);
  const packages = new Map(
    used.map(({ groups }) => {
      const name = packageName(groups);
      const { version: current = "" } = groups ?? {};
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
  const latest = new Map(
    found.map(({ name, current, latest: newer }) => [`${name}@${current}`, newer]),
  );
  for (const path of [PACKAGE_JSON, ...workflows()]) {
    write(
      path,
      read(path).replace(NPM_PACKAGE, (match, ...rest) => {
        const groups: Groups = rest.at(-1);
        const { start, version } = groups;
        const newer = latest.get(`${packageName(groups)}@${version}`);
        if (newer === undefined) {
          return match;
        }
        return `${start}${newer}`;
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
  const { version }: { version: string } = JSON.parse(await response.text());
  return version;
}

await main();
