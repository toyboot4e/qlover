import { build, plugin } from "bun";

const entry = "/css-module.ts";
const cssModulePattern = /\.module\.css$/u;

// Bun scopes CSS modules only when it bundles them, and imports them as empty objects at run time,
// so the pages would render without their classes.
plugin({
  name: "css-modules",
  setup(builder) {
    builder.onLoad({ filter: cssModulePattern }, async ({ path }) => {
      const result = await build({
        entrypoints: [entry],
        files: { [entry]: `export { default } from ${JSON.stringify(path)};` },
        target: "bun",
        throw: false,
      });
      const script = result.outputs.find((output) => output.kind === "entry-point");
      if (!result.success || script === undefined) {
        throw new AggregateError(result.logs, `Failed to bundle ${path}`);
      }
      return { loader: "js", contents: await script.text() };
    });
  },
});
