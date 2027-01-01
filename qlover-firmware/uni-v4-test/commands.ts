/** Runs commands, which Ctrl-C does not keep from cleaning up after. */

import { resolve } from "node:path";
import process from "node:process";
import { env, spawn, spawnSync } from "bun";

const REPOSITORY = resolve(import.meta.dir, "../..");

interface RunOptions {
  cwd?: string;
  env?: Record<string, string>;
}

/** Whether someone pressed Ctrl-C, which must not skip restoring the keyboard. */
let interrupted = false;
process.on("SIGINT", () => {
  interrupted = true;
});

export function checkInterrupted(): void {
  if (interrupted) {
    interrupted = false;
    throw new Error("interrupted");
  }
}

/** Runs a command that prints to the terminal. */
export async function run(command: string[], options: RunOptions = {}): Promise<void> {
  const child = spawn(command, {
    cwd: options.cwd ?? REPOSITORY,
    env: { ...env, ...options.env },
    stdio: ["inherit", "inherit", "inherit"],
  });
  const code = await child.exited;
  checkInterrupted();
  if (code !== 0) {
    throw new Error(`${command.slice(0, 2).join(" ")} failed (${code})`);
  }
}

/** Runs a command, and returns what it prints, or `undefined` if it fails. */
export function read(command: string[]): string | undefined {
  const { success, stdout } = spawnSync(command, { cwd: REPOSITORY, stderr: "ignore" });
  if (!success) {
    return undefined;
  }
  return stdout.toString();
}

export const ROOT = REPOSITORY;
