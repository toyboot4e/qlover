import { Glob, Image } from "bun";

const sourceDir = new URL("../../pictures/", import.meta.url).pathname;

async function sourceNames(): Promise<readonly string[]> {
  try {
    return await Array.fromAsync(new Glob("*/*.png").scan({ cwd: sourceDir }));
  } catch {
    return [];
  }
}

/**
 * The paths that the pictures of `just tour`, which git leaves out, are served at, with their
 * sources. Without them, the windows are empty.
 */
export const pictures: ReadonlyMap<string, string> = new Map(
  (await sourceNames()).map((name) => [
    `tour/${name.replace(".png", ".webp")}`,
    `${sourceDir}${name}`,
  ]),
);

/** Lossless, as lossy ones differ around the same text, which shimmers from one to the next. */
export function convertPicture(source: string): Promise<Uint8Array> {
  return new Image(source).webp({ lossless: true }).bytes();
}
