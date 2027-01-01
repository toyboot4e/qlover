# docs

Documentation of Qlover. [`website/`](../website/) shows the pages for users, with the descriptions below.

- [config.md](config.md): the configuration file, where plugins go, and dictionaries
- [firmware.md](firmware.md): how to translate on the keyboard itself, with QMK, ZMK or RMK
- [keys.md](keys.md): how a key press becomes text, and which Plover HID key each key of a keyboard stands for
- [nix.md](nix.md): how to install Qlover with plugins in Nix and Home Manager
- [platforms.md](platforms.md): what works on each platform
- [plugins.md](plugins.md): what a plugin has, and the commands that install and update it
- [plover-compat.md](plover-compat.md): what Qlover keeps from Plover, and what it drops
- [release.md](release.md): how to release a version on GitHub and crates.io
- [systems.md](systems.md): how to write a steno system, and its program
- [trouble_shooting.md](trouble_shooting.md): the permissions that Qlover needs, which it links to when it lacks one
- [ui.md](ui.md): the rules that the window of the GUI follows, and the tests that check them
- [updates.md](updates.md): how Qlover updates itself, and what it connects to for that

`just outdated` reports outdated dependencies and tools, and `just update` updates them without committing. That includes breaking updates, after which the code may need fixes.

`just mutants-main` looks for untested code in what changed on `main` since the last run, with [cargo-mutants](https://mutants.rs). `just mutants-fix` also lets Claude Code add the missing tests.
