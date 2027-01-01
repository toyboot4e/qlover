#!/usr/bin/env bun

/**
 * Creates the keys that releases are signed by, and gives them to the workflow of this repository.
 *
 * They stay in a folder of the user, as GitHub does not give them back. Run it again to only send
 * them.
 */

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import process from "node:process";
import { env, spawn } from "bun";
import { ROOT, run } from "./repository.ts";

const PRIVATE_FOLDER = 0o700;
const PRIVATE_FILE = 0o600;
/** macOS would take the application for another one once the certificate is renewed. */
const DAYS = "10950";
const PASSWORD_BYTES = 24;
const ENVIRONMENT = "release";
const TAGS = "v*";

const CONFIG_HOME = "XDG_CONFIG_HOME";
const CONFIG = env[CONFIG_HOME] ?? join(homedir(), ".config");
const DIR = join(CONFIG, "qlover-release");
const KEY = join(DIR, "minisign.key");
const PUBLIC_KEY = join(DIR, "minisign.pub");
const CERTIFICATE = join(DIR, "macos.p12");
const PASSWORD = join(DIR, "macos.password");

async function main(): Promise<void> {
  mkdirSync(DIR, { recursive: true, mode: PRIVATE_FOLDER });
  if (!existsSync(KEY)) {
    await run(["minisign", "-G", "-E", "-W", "-p", PUBLIC_KEY, "-s", KEY]);
  }
  writeFileSync(join(ROOT, "qlover-update/release.pub"), readFileSync(PUBLIC_KEY));
  if (!existsSync(CERTIFICATE)) {
    await createCertificate();
  }
  console.info(`The keys are in ${DIR}. Back them up: without them, users have to update by hand.`);
  if (process.argv.includes("--local")) {
    return;
  }
  await protectEnvironment();
  await send("MINISIGN_KEY", readFileSync(KEY, "utf8"));
  await send("MACOS_CERTIFICATE", readFileSync(CERTIFICATE).toString("base64"));
  await send("MACOS_CERTIFICATE_PASSWORD", readFileSync(PASSWORD, "utf8"));
  console.info("The workflow has them. Commit qlover-update/release.pub.");
}

/** Lets only jobs for the tags of releases read the keys, each once the user of `gh` approves it. */
async function protectEnvironment(): Promise<void> {
  const environment = `repos/{owner}/{repo}/environments/${ENVIRONMENT}`;
  const policies = `${environment}/deployment-branch-policies`;
  const user = (await run(["gh", "api", "user", "--jq", ".id"], "stdout")).trim();
  const fields = [
    "reviewers[][type]=User",
    `reviewers[][id]=${user}`,
    // The one who pushes the tag is also the one who approves.
    "prevent_self_review=false",
    "deployment_branch_policy[protected_branches]=false",
    "deployment_branch_policy[custom_branch_policies]=true",
  ];
  const typed = fields.flatMap((field) => ["-F", field]);
  await run(["gh", "api", "--method", "PUT", environment, ...typed]);
  const names = '.branch_policies[] | select(.type == "tag") | .name';
  const found = await run(["gh", "api", policies, "--jq", names], "stdout");
  if (!found.split("\n").includes(TAGS)) {
    const policy = ["-f", `name=${TAGS}`, "-f", "type=tag"];
    await run(["gh", "api", "--method", "POST", policies, ...policy]);
  }
}

async function createCertificate(): Promise<void> {
  const password = Buffer.from(crypto.getRandomValues(new Uint8Array(PASSWORD_BYTES)));
  writeFileSync(PASSWORD, password.toString("hex"), { mode: PRIVATE_FILE });
  const [key, certificate] = [join(DIR, "macos.key"), join(DIR, "macos.crt")];
  // macOS does not read the files of OpenSSL 3, but those of the LibreSSL that it comes with.
  const openssl = "/usr/bin/openssl";
  const config = join(DIR, "macos.cnf");
  writeFileSync(
    config,
    `[req]
distinguished_name = name
x509_extensions = extensions
prompt = no
[name]
CN = Qlover
[extensions]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
`,
  );
  const files = ["-keyout", key, "-out", certificate];
  const kind = ["-x509", "-newkey", "rsa:3072", "-nodes", "-days", DAYS];
  await run([openssl, "req", ...kind, "-config", config, ...files]);
  const from = ["-inkey", key, "-in", certificate, "-name", "Qlover"];
  const to = ["-out", CERTIFICATE, "-passout", `file:${PASSWORD}`];
  await run([openssl, "pkcs12", "-export", ...from, ...to]);
}

/** Sets a secret of the workflow, without it showing among the processes. */
async function send(name: string, value: string): Promise<void> {
  const child = spawn(["gh", "secret", "set", name, "--env", ENVIRONMENT], {
    cwd: ROOT,
    stdin: new Blob([value]),
    stdout: "inherit",
    stderr: "inherit",
  });
  if ((await child.exited) !== 0) {
    throw new Error(`${name} not set`);
  }
}

await main();
