import { existsSync, watch } from "node:fs";
import { extname } from "node:path";
import { file, serve, spawn } from "bun";
import { distDir } from "../build.tsx";

const root = new URL("../../", import.meta.url);
const watched = ["src", "public", "pictures", "../docs"];
const port = 4321;
const debounceMs = 50;

// Builds in a child process, so that every build imports the pages afresh.
async function rebuild(): Promise<void> {
  const child = spawn(["bun", "run", "src/bin/build.ts"], {
    cwd: root.pathname,
    stdout: "inherit",
    stderr: "inherit",
  });
  await child.exited;
}

let timer: Timer | undefined;
// One build would delete the files that another is writing.
let builds = Promise.resolve();

function scheduleRebuild(): void {
  clearTimeout(timer);
  timer = setTimeout(() => {
    builds = builds.then(rebuild).catch((error: unknown) => {
      console.error(error);
    });
  }, debounceMs);
}

function candidates(pathname: string): readonly string[] {
  if (pathname.endsWith("/")) {
    return [`${pathname}index.html`];
  }
  return [pathname, `${pathname}/index.html`];
}

async function respond(request: Request): Promise<Response> {
  const lookups = candidates(new URL(request.url).pathname).map(async (candidate) => {
    const url = new URL(`.${decodeURIComponent(candidate)}`, distDir);
    const found =
      url.href.startsWith(distDir.href) && extname(candidate) !== "" && (await file(url).exists());
    return { url, found };
  });
  const hit = (await Promise.all(lookups)).find((lookup) => lookup.found);
  if (hit !== undefined) {
    return new Response(file(hit.url));
  }
  return new Response(file(new URL("404.html", distDir)), { status: 404 });
}

await rebuild();
for (const dir of watched.map((path) => new URL(path, root))) {
  // Git leaves the pictures out.
  if (existsSync(dir)) {
    watch(dir, { recursive: true }, scheduleRebuild);
  }
}
const server = serve({ hostname: "localhost", port, fetch: respond });
console.info(`Serving ${server.url.href}`);
