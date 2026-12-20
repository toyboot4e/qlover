# website

The qlover website: static pages rendered with React at build time, by Bun.

```sh
bun install
bun run dev    # builds, serves http://localhost:4321 and rebuilds on change
bun run build  # writes the site to dist/
bun run check  # Biome and tsc
bun run test   # bun test, with fast-check for the property tests
bun run fix    # formats and applies Biome's fixes
```

Docs pages are Markdown in `content/docs/`, with `title`, `description` and `order` in the
frontmatter. Each one is also served as Markdown at `/docs/<slug>.md` and listed in `/llms.txt`.
