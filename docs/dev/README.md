# dev

Documentation for working on Qlover itself, which the website leaves out.

- [release.md](release.md): how to release a version on GitHub and crates.io
- [feedback](../../feedback/README.md): the server that receives the feedback of users
- [ui.md](ui.md): the rules that the window of the GUI follows, and the tests that check them

`just outdated` reports outdated dependencies and tools, and `just update` updates them without committing. That includes breaking updates, after which the code may need fixes.

`just mutants-main` looks for untested code in what changed on `main` since the last run, with [cargo-mutants](https://mutants.rs). `just mutants-fix` also lets Claude Code add the missing tests.
