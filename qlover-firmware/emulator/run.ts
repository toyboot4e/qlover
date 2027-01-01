#!/usr/bin/env bun

/** Runs the engine with a table in QEMU, checks that it does the same as on this computer, and prints the memory that it takes. */

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import process from "node:process";
import { spawn } from "bun";

interface Board {
  machine: string;
  cpu: string[];
}

const ROOT = resolve(import.meta.dir, "../..");
const INCLUDE = join(import.meta.dir, "../include");
const MAIN = join(import.meta.dir, "main.c");
const TABLE_SOURCE = join(import.meta.dir, "table.S");
const IS_MAC = process.platform === "darwin";
const SECTION = /\.section .*/gu;
const TABLE_SYMBOL = /table/gu;

const DEFAULT_TARGET = "thumbv7em-none-eabihf";
const BOARDS = new Map<string, Board>([
  ["thumbv6m-none-eabi", { machine: "mps2-an385", cpu: ["-mcpu=cortex-m0plus"] }],
  [
    DEFAULT_TARGET,
    { machine: "mps2-an386", cpu: ["-mcpu=cortex-m4", "-mfpu=fpv4-sp-d16", "-mfloat-abi=hard"] },
  ],
]);

/** Runs a command, and returns what it prints. */
async function run(command: string[], stderr: "inherit" | "ignore" = "inherit"): Promise<string> {
  const child = spawn(command, { cwd: ROOT, stdout: "pipe", stderr });
  const [output, code] = await Promise.all([child.stdout.text(), child.exited]);
  if (code !== 0) {
    throw new Error(`${command[0]} failed (${code}): ${output}`);
  }
  return output;
}

function build(...options: string[]): Promise<string> {
  return run(["cargo", "build", "--quiet", "-p", "qlover-firmware", ...options]);
}

async function emulate(
  target: string,
  board: Board,
  flags: string[],
  out: string,
): Promise<string> {
  const program = join(out, "emulated.elf");
  const sources = [MAIN, join(import.meta.dir, "start.c"), TABLE_SOURCE];
  const library = `target/${target}/firmware/libqlover_firmware.a`;
  const options = ["-mthumb", "-Os", "-ffunction-sections", "-Wall", "-Wextra"];
  const script = ["-T", join(import.meta.dir, "board.ld")];
  const linking = ["-nostartfiles", "--specs=rdimon.specs", "-Wl,--gc-sections,-z,noexecstack"];
  const compiler = ["arm-none-eabi-gcc", ...board.cpu, ...options, ...flags];
  await run([...compiler, ...sources, library, ...linking, ...script, "-o", program]);
  const machine = ["-M", board.machine, "-nographic", "-semihosting"];
  return run(["qemu-system-arm", ...machine, "-kernel", program]);
}

async function runHere(flags: string[], out: string): Promise<string> {
  const program = join(out, "native");
  const object = join(out, "table.o");
  let source = TABLE_SOURCE;
  let libraries = ["-lpthread", "-ldl", "-lm"];
  if (IS_MAC) {
    source = join(out, "table.S");
    libraries = [];
    const text = readFileSync(TABLE_SOURCE, "utf8");
    writeFileSync(source, text.replace(SECTION, ".const").replace(TABLE_SYMBOL, "_table"));
  }
  await run(["cc", ...flags, "-c", source, "-o", object]);
  const library = "target/debug/libqlover_firmware.a";
  await run(["cc", ...flags, MAIN, object, library, ...libraries, "-o", program]);
  return run([program], "ignore");
}

async function main(): Promise<void> {
  const [tablePath, target = DEFAULT_TARGET, strokes = "2000"] = process.argv.slice(2);
  if (tablePath === undefined) {
    throw new Error("usage: run.ts <TABLE> [<TARGET>] [<STROKES>]");
  }
  const board = BOARDS.get(target);
  if (board === undefined) {
    throw new Error(`no board for ${target}`);
  }
  const out = join(ROOT, "target/emulator", target);
  mkdirSync(out, { recursive: true });
  await Promise.all([build("--profile", "firmware", "--target", target), build()]);

  const defines = ["HEAP_SIZE=200000", `STROKES=${strokes}`, `TABLE="${resolve(tablePath)}"`];
  const flags = ["-I", INCLUDE, ...defines.map((define) => `-D${define}`)];
  const [emulated, native] = await Promise.all([
    emulate(target, board, flags, out),
    runHere(flags, out),
  ]);
  const files = [join(out, "emulated.txt"), join(out, "native.txt")] as const;
  writeFileSync(files[0], emulated);
  writeFileSync(files[1], native);
  if (emulated !== native) {
    throw new Error(`the strokes differ: compare ${files.join(" with ")}`);
  }
  console.info(`${strokes} strokes do the same`);
}

try {
  await main();
} catch (error) {
  console.error(String(error));
  process.exitCode = 1;
}
