# dev

Documentation for working on Qlover itself, which the website leaves out.

## Guides and components

- [ui.md](ui.md): the rules that the window of the GUI follows, and the tests that check them
- [release.md](release.md): how to release a version on GitHub and crates.io
- [feedback](../../feedback/README.md): the server that receives the feedback of users
- [website](../../website/README.md): the static site published to qlover.app
- [qlover-firmware](../../qlover-firmware/README.md): the steno engine for keyboard firmware
- [schema](../../schema/README.md): the JSON Schemas generated from the `qlover` crate
- [zephyr](../../zephyr/README.md): the Zephyr module manifest for ZMK

## Workspace

| Path                                             | Content                                                    |
|--------------------------------------------------|------------------------------------------------------------|
| [`qlover-core`](../../qlover-core)               | Translation engine shared by the desktop and firmware      |
| [`qlover`](../../qlover)                         | Configuration, plugins, machines, output and CLI           |
| [`qlover-app`](../../qlover-app)                 | The `qlover` binary, headless mode, feedback and updater   |
| [`qlover-gui`](../../qlover-gui)                 | The GUI (with [`dylib`](../../qlover-gui/dylib) for debug) |
| [`qlover-tui`](../../qlover-tui)                 | The TUI                                                    |
| [`qlover-firmware`](../../qlover-firmware)       | C library, QMK, ZMK and RMK adapters, emulator and tests   |

## Setup

### macOS and Linux

Install [Nix](https://nixos.org/download) and [nix-direnv](https://github.com/nix-community/nix-direnv), then run this in the repository:

```sh
direnv allow
```

### Windows

Install these:

- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) with C++
- [Git for Windows](https://gitforwindows.org)
- [mise](https://mise.jdx.dev/installing-mise.html#windows), [activated](https://mise.jdx.dev/shell-setup.html) in Git Bash

Then run this in the repository, in Git Bash:

```sh
mise trust
mise install
```

Do not install the commit hook of hk, as it needs treefmt and nixfmt, which [`mise.windows.toml`](../../mise.windows.toml) lacks.

## Fast debug build

In the Nix shell, and with mise on Windows, `cargo` goes through [mbx](https://github.com/jdx/mr-boxington), which shares builds between worktrees. It moves `target` to its cache and links to it, unless `MBX_TARGET_VIEWS=0`. On Windows, the link needs Developer Mode, without which `target` stays where it is.

Debug builds link the large dependencies of the GUI dynamically, except on Windows, so that rebuilds are faster. `--no-default-features --features gui` links them statically, and `--no-default-features` alone builds Qlover without the GUI.

## Tests and checks

- `just test` runs the unit and integration tests with nextest, then the doctests.
- `just e2e` runs the tests that type on this computer. `just e2e-linux` runs the ones of Linux in Docker, with X11, Wayland and IBus.
- `just check` runs the linters of the commit hook on all files, then `just check-targets` for the other targets. `just fix` applies the formatters and lint fixes.
- `just links` checks that links in Markdown files, sources and the website resolve.
- `just schema` regenerates the JSON Schemas in [`schema/`](../../schema/README.md).

### Running and screenshots

- `just run-test` runs the GUI with the test configuration and dictionaries in `qlover/testdata`.
- `just run-as windows` runs it with its window as on Windows, or on `linux` or `macos`: only what Qlover draws changes, not the frame of the window, the tray, the dialogs or typing.
- `just run-new` runs it as for a new user, without configuration or plugins, and `just run-without-git` does so without `git` too.
- `just screenshots` saves pictures of every screen of the GUI to `screenshots`, wide and narrow, dark and light, without opening a window.
- `just screenshots-ci` takes those that differ by platform on GitHub, from the pushed `main`, and downloads them to `screenshots/ci`.

### Maintenance

`just outdated` reports outdated dependencies and tools, and `just update` updates them without committing. That includes breaking updates, after which the code may need fixes.

`just mutants-main` looks for untested code in what changed on `main` since the last run, with [cargo-mutants](https://mutants.rs). `just mutants-fix` also lets Claude Code add the missing tests.
