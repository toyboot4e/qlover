import { build } from "../build.tsx";

const start = performance.now();
const count = await build();
console.info(`Built ${count} files in ${Math.round(performance.now() - start)} ms`);
