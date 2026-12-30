# docs

Notes for qlover's developers. User documentation lives in [`website/`](../website/).

- [config.md](config.md): the configuration file, plugins and dictionaries
- [firmware.md](firmware.md): how to translate on the keyboard itself, with QMK, ZMK or RMK
- [keys.md](keys.md): how a key press becomes text, and which Plover HID key each key of a keyboard stands for
- [nix.md](nix.md): how to install qlover with plugins in Nix and Home Manager
- [platforms.md](platforms.md): what works on each platform
- [plover-compat.md](plover-compat.md): what qlover keeps from Plover, and what it drops
- [trouble_shooting.md](trouble_shooting.md): the permissions that qlover needs, which it links to when it lacks one
- [`adr/`](adr/): designs and surveys behind past decisions, to be dropped later

`just mutants-main` looks for untested code in what changed on `main` since the last run, with [cargo-mutants](https://mutants.rs). `just mutants-fix` also lets Claude Code add the missing tests.
