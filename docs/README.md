# docs

Notes for qlover's developers. User documentation lives in [`website/`](../website/).

`just mutants-main` looks for untested code in what changed on `main` since the last run, with [cargo-mutants](https://mutants.rs). `just mutants-fix` also lets Claude Code add the missing tests.
