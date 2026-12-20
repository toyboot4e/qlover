import { write } from "bun";
import { cssModules, typings, typingsPath } from "../css-types.ts";

const paths = await cssModules();
await Promise.all(paths.map(async (path) => write(typingsPath(path), await typings(path))));
console.info(`Wrote the typings of ${paths.length} CSS modules`);
