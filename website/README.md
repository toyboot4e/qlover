# website

The Qlover website, [qlover.app](https://qlover.app/): static pages rendered with React at build time, by Bun.

```sh
just dev    # builds, serves http://localhost:4321 and rebuilds on change
just build  # writes the site to dist/
just check  # Biome and tsc
just test   # bun test, with fast-check for the property tests
just fix    # formats and applies Biome's fixes
just deploy # puts the site on qlover.app
```

Docs pages are those of [`docs/`](../docs/) that `src/docs.ts` lists, with the descriptions of its
README. Each one is also served as Markdown at `/docs/<slug>.md` and listed in `/llms.txt`.

`just tour`, in the repository root, takes the pictures of Qlover for each desktop, which git leaves
out. It needs an installed qlover-defaults. Without the pictures, the windows are empty. `just serve`,
in the repository root, runs `just website::dev`, and meanwhile takes them if they are missing or older
than the code.

`just deploy` uploads the site to Cloudflare as static files, once `node_modules/.bin/cf auth login` has logged in. It takes the pictures first, so it needs an installed qlover-defaults too. `just deploy --dry-run` uploads nothing.
