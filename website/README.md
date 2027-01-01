# website

The Qlover website: static pages rendered with React at build time, by Bun.

```sh
just dev    # builds, serves http://localhost:4321 and rebuilds on change
just build  # writes the site to dist/
just check  # Biome and tsc
just test   # bun test, with fast-check for the property tests
just fix    # formats and applies Biome's fixes
```

Docs pages are Markdown in `content/docs/`, with `title`, `description` and `order` in the
frontmatter. Each one is also served as Markdown at `/docs/<slug>.md` and listed in `/llms.txt`.

`just tour`, in the repository, takes the pictures of Qlover for the page "Get started", which git
leaves out. It needs an installed qlover-defaults. Without the pictures, the windows are empty.
