#!/usr/bin/env bun

/** Packs the files of a release, which `.github/workflows/release.yml` publishes. */

import { createHash } from "node:crypto";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import process from "node:process";
import { env } from "bun";
import { ROOT, run } from "./repository.ts";

const USAGE = `usage: release.ts version [TAG]
       release.ts pack PLATFORM BINARY DIRECTORY
       release.ts app DIRECTORY BINARY...
       release.ts sign APP DIRECTORY
       release.ts manifest DIRECTORY`;
const USAGE_ERROR = 2;

/** The platforms of `qlover-app`, each with the ending of its file. */
const ENDINGS: Record<string, string> = {
  macos: "zip",
  "windows-x86_64": "zip",
  "windows-aarch64": "zip",
  "linux-x86_64": "tar.gz",
  "linux-aarch64": "tar.gz",
};

const INFO_PLIST = "qlover-gui/macos/Info.plist";
const ICON = "qlover-gui/icons/app-macos.icns";
const EXECUTABLE = 0o755;
const LIBRARY = /(?<=^\t)\S+/gmu;
const SYSTEM_LIBRARY = /^\/(?:usr\/lib|System\/Library)\//u;

/** Environment variable with the folder of Windows. */
const SYSTEM_ROOT = "SystemRoot";
const IDENTITY = /\b[0-9A-F]{40}\b/u;
const VERSION = /(?<=^\[workspace\.package\]\nversion = ")[^"]+/mu;

const COMMANDS: Record<string, (...args: string[]) => Promise<void> | void> = {
  version: checkVersion,
  pack,
  app: buildApp,
  sign,
  manifest: writeManifest,
};

async function main(): Promise<void> {
  const [name = "", ...args] = process.argv.slice(2);
  const command = COMMANDS[name];
  if (command === undefined || args.length < command.length) {
    console.error(USAGE);
    process.exit(USAGE_ERROR);
  }
  await command(...args);
}

function version(): string {
  const found = VERSION.exec(readFileSync(join(ROOT, "Cargo.toml"), "utf8"))?.[0];
  if (found === undefined) {
    throw new Error("Cargo.toml has no version");
  }
  return found;
}

/** Prints the version, which has to be that of the tag if there is one. */
function checkVersion(tag = `v${version()}`): void {
  if (tag !== `v${version()}`) {
    throw new Error(`the tag is ${tag}, but the version is ${version()}`);
  }
  console.info(version());
}

/** Has no version, so that a link to the file of the latest release stays the same. */
function fileName(platform: string): string {
  const ending = ENDINGS[platform];
  if (ending === undefined) {
    throw new Error(`${platform} is none of ${Object.keys(ENDINGS).join(", ")}`);
  }
  return `Qlover-${platform}.${ending}`;
}

/** Packs a program for Linux in a folder, and one for Windows without, as Explorer adds one. */
async function pack(platform: string, binary: string, directory: string): Promise<void> {
  const out = join(resolve(directory), fileName(platform));
  const isWindows = platform.startsWith("windows");
  mkdirSync(directory, { recursive: true });
  await withFolder(async (folder) => {
    let [root, program] = [join(folder, "qlover"), "qlover"];
    if (isWindows) {
      [root, program] = [folder, "qlover.exe"];
    }
    mkdirSync(root, { recursive: true });
    copyFileSync(binary, join(root, program));
    chmodSync(join(root, program), EXECUTABLE);
    copyFileSync(join(ROOT, "LICENSE"), join(root, "LICENSE"));
    if (isWindows) {
      // The `tar` of Git, which bash finds first, does not write zip files.
      const tar = join(env[SYSTEM_ROOT] ?? "C:\\Windows", "System32", "tar.exe");
      await run([tar, "-a", "-cf", out, "-C", folder, program, "LICENSE"]);
    } else {
      await run(["tar", "-czf", out, "-C", folder, "qlover"]);
    }
  });
  console.info(out);
}

/** Builds `Qlover.app` of the programs for each processor. */
async function buildApp(directory: string, ...binaries: string[]): Promise<void> {
  const app = join(resolve(directory), "Qlover.app");
  rmSync(app, { recursive: true, force: true });
  const contents = join(app, "Contents");
  const resources = join(contents, "Resources");
  mkdirSync(join(contents, "MacOS"), { recursive: true });
  mkdirSync(resources);
  const program = join(contents, "MacOS", "qlover");
  await run(["lipo", "-create", "-output", program, ...binaries.map((path) => resolve(path))]);
  await checkLibraries(program);
  copyFileSync(join(ROOT, "LICENSE"), join(resources, "LICENSE"));
  const plist = readFileSync(join(ROOT, INFO_PLIST), "utf8").replaceAll("@VERSION@", version());
  writeFileSync(join(contents, "Info.plist"), plist);
  copyFileSync(join(ROOT, ICON), join(resources, "qlover.icns"));
  console.info(app);
}

/** Checks that a program only needs libraries of macOS, as those of Nix are not on other computers. */
async function checkLibraries(program: string): Promise<void> {
  const libraries = (await run(["/usr/bin/otool", "-L", program])).matchAll(LIBRARY);
  const others = [...libraries].map(([path]) => path).filter((path) => !SYSTEM_LIBRARY.test(path));
  if (others.length > 0) {
    throw new Error(`${program} needs ${others.join(", ")}`);
  }
}

/**
 * Signs an application by the certificate in `MACOS_CERTIFICATE`, and packs it. macOS knows it by
 * that certificate, and keeps its permissions as long as that stays the same.
 */
async function sign(app: string, directory: string): Promise<void> {
  const certificate = secret("MACOS_CERTIFICATE");
  const password = secret("MACOS_CERTIFICATE_PASSWORD");
  const out = join(resolve(directory), fileName("macos"));
  mkdirSync(directory, { recursive: true });
  await withFolder(async (folder) => {
    const file = join(folder, "certificate.p12");
    writeFileSync(file, Buffer.from(certificate, "base64"), { mode: 0o600 });
    const keychain = join(folder, "release.keychain-db");
    const security = (...args: string[]): Promise<string> => run(["/usr/bin/security", ...args]);
    await security("create-keychain", "-p", password, keychain);
    try {
      await security("unlock-keychain", "-p", password, keychain);
      const tool = ["-T", "/usr/bin/codesign"];
      await security("import", file, "-k", keychain, "-P", password, "-f", "pkcs12", ...tool);
      // Without this, macOS asks in a dialog whether `codesign` may use the key.
      const tools = ["-S", "apple-tool:,apple:", "-s", "-k", password];
      await security("set-key-partition-list", ...tools, keychain);
      const found = await security("find-identity", "-p", "codesigning", keychain);
      const identity = IDENTITY.exec(found)?.[0];
      if (identity === undefined) {
        throw new Error("MACOS_CERTIFICATE has no certificate to sign code with");
      }
      const by = ["--sign", identity, "--keychain", keychain];
      await run(["/usr/bin/codesign", "--force", "--timestamp=none", ...by, app]);
    } finally {
      await security("delete-keychain", keychain);
    }
  });
  await run(["/usr/bin/codesign", "--verify", "--strict", app]);
  const plain = ["--norsrc", "--noextattr", "--noqtn", "--noacl"];
  await run(["/usr/bin/ditto", "-c", "-k", ...plain, "--keepParent", app, out]);
  console.info(out);
}

function secret(name: string): string {
  const value = env[name];
  if (value === undefined || value === "") {
    throw new Error(`${name} is not set; \`just release-keys\` creates it`);
  }
  return value;
}

/** Writes `latest.json`, which Qlover finds the files of the newest version by. */
function writeManifest(directory: string): void {
  const files = Object.keys(ENDINGS).map((platform) => {
    const name = fileName(platform);
    const path = join(directory, name);
    if (!existsSync(path)) {
      throw new Error(`${path} is missing`);
    }
    const bytes = readFileSync(path);
    const sha256 = createHash("sha256").update(bytes).digest("hex");
    return [platform, { name, size: bytes.length, sha256 }];
  });
  const manifest = { version: version(), files: Object.fromEntries(files) };
  const indent = 2;
  writeFileSync(join(directory, "latest.json"), `${JSON.stringify(manifest, null, indent)}\n`);
}

async function withFolder(use: (folder: string) => Promise<void>): Promise<void> {
  const folder = mkdtempSync(join(tmpdir(), "qlover-release-"));
  try {
    await use(folder);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

await main();
