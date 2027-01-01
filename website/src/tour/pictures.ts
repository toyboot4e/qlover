import { Glob } from "bun";

const publicDir = new URL("../../public/", import.meta.url).pathname;

/** The pictures of `just tour`, which git leaves out. Without them, the windows are empty. */
export const pictures: ReadonlySet<string> = new Set(
  await Array.fromAsync(new Glob("tour/*.webp").scan({ cwd: publicDir })),
);
