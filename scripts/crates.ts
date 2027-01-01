/** Finds and updates the crates of this workspace. */

import { join } from "node:path";
import { TOML } from "bun";
import { type Outdated, read, run } from "./repository.ts";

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

const CRATE =
  /^ *(?:Updating|Unchanged) (?<name>\S+) v(?<current>\S+)(?: -> v(?<compatible>\S+))?(?: \(available: v(?<latest>[^\s,)]+).*\))?$/gmu;
const PLAIN_VERSION = /^\d/u;

/** Returns a crate if it has another version. */
function crate(name: string, current: string, latest: string | undefined): Outdated[] {
  if (latest === undefined) {
    return [];
  }
  return [{ name, current, latest }];
}

/** Returns the crates that the workspace asks for, with the versions, without its own. */
function requirements(): [string, string][] {
  const { workspace } = parseToml<Workspace>("Cargo.toml");
  return workspace.members
    .map((member) => parseToml<CargoToml>(join(member, "Cargo.toml")))
    .flatMap((manifest) => [manifest, ...Object.values(manifest.target ?? {})])
    .flatMap((table) => [
      table.dependencies,
      table["dev-dependencies"],
      table["build-dependencies"],
    ])
    .flatMap((dependencies) => Object.entries(dependencies ?? {}))
    .flatMap(([name, value]): [string, string][] => {
      if (typeof value === "string") {
        return [[name, value]];
      }
      if (value.path !== undefined) {
        return [];
      }
      return [[name, value.version ?? ""]];
    });
}

/** Parses a file whose tables are known. */
function parseToml<T>(path: string): T {
  // biome-ignore lint/nursery/noUnsafeTypeAssertion: Cargo checks its files.
  return TOML.parse(read(path)) as T;
}

export async function findCrates(wanted: CrateKind): Promise<Outdated[]> {
  const raisable = new Set(
    requirements()
      .filter(([, version]) => PLAIN_VERSION.test(version))
      .map(([name]) => name),
  );
  const output = await run(["cargo", "update", "--dry-run", "--verbose", "--color", "never"]);
  return [...output.matchAll(CRATE)].flatMap(({ groups = {} }) => {
    const { name = "", current = "", compatible, latest } = groups;
    if (wanted === "compatible") {
      return crate(name, current, compatible);
    }
    if (raisable.has(name) !== (wanted === "breaking")) {
      return [];
    }
    return crate(name, compatible ?? current, latest);
  });
}

/** Leaves requirements such as `~1.0` alone, as they hold a crate back on purpose. */
export async function updateRequirements(): Promise<void> {
  const held = requirements().filter(([, version]) => !PLAIN_VERSION.test(version));
  const exclude = [...new Set(held.map(([name]) => name))].flatMap((name) => ["--exclude", name]);
  await run(["cargo", "upgrade", "--incompatible", "allow", "--compatible", "ignore", ...exclude]);
}
