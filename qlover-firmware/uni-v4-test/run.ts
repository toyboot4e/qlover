#!/usr/bin/env bun

/** Tests the engine on a real Uni v4, through QMK. Nobody has to touch the keyboard. */

import {
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
} from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import process from "node:process";
import { env, sleep, which } from "bun";
import { checkInterrupted, ROOT, read, run } from "./commands.ts";

const USAGE = `Tests the engine on a real Uni v4, through QMK. Nobody has to touch the keyboard.

Usage: run.ts <COMMAND> [<TABLE>]

  all      saves the flash, then does \`flash\` and \`test\`, and restores the flash, even on failure
  build    builds the firmware only, which needs no keyboard
  backup   saves the whole flash, with the dictionaries and settings of Javelin
  flash    builds the firmware and puts it on the keyboard, once there is a backup
  test     compares the keyboard with this computer
  keys     tells someone to press every key
  restore  puts the last backup on the keyboard

Without a table of \`qlover export\`, \`build\`, \`flash\` and \`all\` export the default profile.
STROKES and SEED change what \`test\` strokes.`;

const { XDG_DATA_HOME: dataHome, STROKES: strokes = "2000", SEED: seed = "1", ...variables } = env;
const FLASH_16_MB = /flash size: *16384K/u;

const QMK_VERSION = "0.35.2";
const QMK_CLI = "qmk@1.2.0";
const QMK_URL = "https://github.com/qmk/qmk_firmware";
const QMK_SUBMODULES = ["chibios", "chibios-contrib", "pico-sdk", "printf", "lufa"];

const OUT = join(ROOT, "target/uni-v4");
const QMK = join(OUT, "qmk_firmware");
const TABLE = join(OUT, "qlover.bin");
const FIRMWARE = join(OUT, "firmware.uf2");
/** `cargo clean` must not delete the backups. */
const BACKUPS = join(dataHome ?? join(homedir(), ".local/share"), "qlover-uni-v4");

const TOOLS = ["picotool", "arm-none-eabi-gcc", "make", "uvx"];
const TOOL_PACKAGES = ["picotool", "gcc-arm-embedded", "gnumake", "uv"];
/** Set once the tools come from Nix, so that a missing one does not start this script forever. */
const HAS_TOOLS = "QLOVER_UNI_V4_TOOLS";

const BOOTLOADER_DEADLINE_MS = 120_000;
const POLL_MS = 500;

function host(...args: string[]): string[] {
  return [
    "cargo",
    "run",
    "--quiet",
    "-p",
    "qlover-firmware",
    "--example",
    "uni-v4-test",
    "--",
    ...args,
  ];
}

function inBootloader(): boolean {
  return read(["picotool", "info"]) !== undefined;
}

/** Restarts the keyboard into its bootloader, and returns the firmware that it had, if known. */
async function enterBootloader(): Promise<string | undefined> {
  if (inBootloader()) {
    return undefined;
  }
  const firmware = read(host("bootloader"))?.trim();
  if (firmware === undefined) {
    console.info("Hold B, tap R, then release B. Waiting for 2 minutes.");
  }
  const deadline = Date.now() + BOOTLOADER_DEADLINE_MS;
  while (!inBootloader()) {
    checkInterrupted();
    if (Date.now() > deadline) {
      throw new Error("the keyboard did not enter its bootloader");
    }
    // biome-ignore lint/performance/noAwaitInLoops: it waits for the keyboard.
    await sleep(POLL_MS);
  }
  return firmware;
}

/** Starts the firmware that the keyboard has. */
function leaveBootloader(): void {
  read(["picotool", "reboot"]);
}

function lastBackup(): string | undefined {
  if (!existsSync(BACKUPS)) {
    return undefined;
  }
  const names = readdirSync(BACKUPS).filter((name) => name.endsWith(".bin"));
  const last = names.sort().at(-1);
  if (last === undefined) {
    return undefined;
  }
  return join(BACKUPS, last);
}

async function backup(): Promise<void> {
  if ((await enterBootloader()) !== "javelin") {
    leaveBootloader();
    throw new Error("the keyboard did not run Javelin, so there is nothing to save");
  }
  mkdirSync(BACKUPS, { recursive: true });
  const time = new Date().toISOString().replaceAll(/[-:]|\..*/gu, "");
  const file = join(BACKUPS, `${time}.bin`);
  // An incomplete file must not count as a backup.
  const part = `${file}.part`;
  try {
    await run(["picotool", "save", "--all", "--verify", part, "-t", "bin"]);
  } catch (error) {
    rmSync(part, { force: true });
    leaveBootloader();
    throw error;
  }
  renameSync(part, file);
  console.info(`saved to ${file}`);
}

async function restore(): Promise<void> {
  const file = lastBackup();
  if (file === undefined) {
    throw new Error(`no backup in ${BACKUPS}`);
  }
  await enterBootloader();
  const options = ["--update", "--verify", "--execute"];
  await run(["picotool", "load", ...options, file, "-t", "bin", "-o", "0x10000000"]);
  console.info(`restored ${file}`);
}

async function fetchQmk(): Promise<void> {
  if (read(["git", "-C", QMK, "describe", "--tags"])?.trim() !== QMK_VERSION) {
    rmSync(QMK, { recursive: true, force: true });
    const options = ["--quiet", "--depth", "1", "--branch", QMK_VERSION];
    await run(["git", "-c", "advice.detachedHead=false", "clone", ...options, QMK_URL, QMK]);
  }
  const paths = QMK_SUBMODULES.map((name) => `lib/${name}`);
  const options = ["--quiet", "--init", "--depth", "1", "--jobs", "4"];
  await run(["git", "-C", QMK, "submodule", "update", ...options, ...paths]);
}

/** Copies this repository into QMK, which does not find modules behind links. */
function copyModule(): void {
  const list = read(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"]);
  if (list === undefined) {
    throw new Error("git does not list the files");
  }
  for (const file of list.split("\0")) {
    const from = join(ROOT, file);
    // Git lists deleted files too.
    if (file && existsSync(from) && statSync(from).isFile()) {
      const to = join(QMK, "modules/toyboot4e/qlover", file);
      mkdirSync(dirname(to), { recursive: true });
      // Make and Cargo go by the times.
      cpSync(from, to, { preserveTimestamps: true });
    }
  }
}

async function build(table: string | undefined): Promise<void> {
  mkdirSync(OUT, { recursive: true });
  if (table === undefined) {
    await run(["cargo", "run", "--quiet", "-p", "qlover-app", "--", "export", TABLE]);
  } else if (resolve(table) !== TABLE) {
    copyFileSync(table, TABLE);
  }
  await fetchQmk();
  copyModule();

  const keymap = join(QMK, "keyboards/stenokeyboards/the_uni/keymaps/qlover_test");
  const builtTable = join(keymap, "qlover.bin");
  // Make does not know that the module contains the table.
  if (!(existsSync(builtTable) && readFileSync(builtTable).equals(readFileSync(TABLE)))) {
    rmSync(join(QMK, ".build"), { recursive: true, force: true });
  }
  cpSync(join(import.meta.dir, "keymap"), keymap, { recursive: true, preserveTimestamps: true });
  copyFileSync(TABLE, builtTable);

  const built = join(QMK, "stenokeyboards_the_uni_rp_2040_qlover_test.uf2");
  rmSync(built, { force: true });
  const target = ["-kb", "stenokeyboards/the_uni/rp_2040", "-km", "qlover_test"];
  await run(["uvx", "--quiet", QMK_CLI, "compile", ...target], {
    cwd: QMK,
    env: Object.fromEntries([
      ["QMK_HOME", QMK],
      ["SKIP_GIT", "yes"],
    ]),
  });
  copyFileSync(built, FIRMWARE);
  console.info(`built ${FIRMWARE}`);
}

async function flash(): Promise<void> {
  if (lastBackup() === undefined) {
    throw new Error(`no backup in ${BACKUPS}, so run \`backup\` first`);
  }
  await enterBootloader();
  const info = read(["picotool", "info", "--device"]) ?? "";
  if (!FLASH_16_MB.test(info)) {
    leaveBootloader();
    throw new Error(`the firmware is for a flash of 16 MB:\n${info}`);
  }
  await run(["picotool", "load", "--update", "--verify", "--execute", FIRMWARE]);
}

async function test(): Promise<void> {
  await run(host("test", TABLE, strokes, seed));
}

async function all(table: string | undefined): Promise<void> {
  // Errors of the build should come before the keyboard changes.
  await build(table);
  await run(["cargo", "build", "--quiet", "-p", "qlover-firmware", "--example", "uni-v4-test"]);
  await backup();
  try {
    await flash();
    await test();
  } finally {
    await restore();
  }
}

const COMMANDS = new Map<string, (table: string | undefined) => Promise<void>>(
  Object.entries({
    all,
    build,
    backup: async () => {
      await backup();
      leaveBootloader();
    },
    flash: async (table) => {
      await build(table);
      await flash();
    },
    test,
    keys: () => run(host("keys")),
    restore,
  }),
);

/** Runs this script again with the tools from Nix. */
function runWithTools(args: string[]): Promise<void> {
  const packages = TOOL_PACKAGES.map((tool) => `nixpkgs#${tool}`);
  const script = [process.execPath, import.meta.path, ...args];
  return run(["nix", "shell", "--inputs-from", ROOT, ...packages, "-c", ...script], {
    env: { [HAS_TOOLS]: "1" },
  });
}

async function main(): Promise<void> {
  const [name = "", ...rest] = process.argv.slice(2);
  const start = COMMANDS.get(name);
  if (start === undefined || rest.length > 1) {
    throw new Error(USAGE);
  }
  const [givenTable] = rest.map((path) => resolve(path));
  if (variables[HAS_TOOLS] !== undefined || TOOLS.every((tool) => which(tool) !== null)) {
    await start(givenTable);
  } else {
    await runWithTools(process.argv.slice(2).map((arg, i) => [arg, givenTable][i] ?? arg));
  }
}

try {
  await main();
} catch (error) {
  console.error(String(error));
  process.exitCode = 1;
}
