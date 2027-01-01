<!-- rumdl-disable MD033 MD041 -->

<p align="center">
    <img width="160" alt="Icon of Qlover: a white bird made of clover leaves, on a green steno key" src="qlover-gui/icons/app.svg" />
</p>

<h1 align="center">Qlover</h1>

<p align="center"><i>WIP stenography engine in Rust, compatible with <a href="https://github.com/opensteno/plover">Plover</a> dictionaries.</i></p>

<p align="center">
    <a href="https://github.com/toyboot4e/qlover/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/toyboot4e/qlover/actions/workflows/ci.yml/badge.svg?branch=main" /></a>
    <a href="https://github.com/toyboot4e/qlover/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/toyboot4e/qlover" /></a>
    <a href="LICENSE"><img alt="License: CC0-1.0" src="https://img.shields.io/badge/license-CC0--1.0-blue" /></a>
</p>

<!-- rumdl-enable MD033 MD041 -->

## Platforms

Qlover runs on macOS, Windows and Linux, with X11 or Wayland. It reads strokes from a Plover HID device, a Gemini PR device or the keyboard of the computer. See [docs/platforms.md](docs/platforms.md) for the permissions that these need.

It can also translate on the keyboard itself, with QMK, ZMK or RMK, though only QMK has run on a real keyboard so far. See [docs/firmware.md](docs/firmware.md).

## Running

Download it from the [releases](https://github.com/toyboot4e/qlover/releases/latest). This is the only form that [updates itself](docs/updates.md), once you confirm it.

| Platform            | File                                      | To install                                                                                                         |
|---------------------|-------------------------------------------|--------------------------------------------------------------------------------------------------------------------|
| macOS 11 or later   | `Qlover-…-macos.zip`                      | Move `Qlover.app` to the Applications folder, then [allow it](docs/trouble_shooting.md#macos-does-not-open-qlover) |
| Windows 10 or later | `Qlover-…-windows-….zip`                  | Unpack it to a folder that you can write to                                                                        |
| Linux               | `Qlover-…-linux-….tar.gz`, for glibc 2.36 | Unpack it to a folder that you can write to. It needs `libxkbcommon`, and `curl` to update                         |

On macOS, better install it with `curl`. It then opens without Open Anyway, which macOS only asks for after a download by a browser:

```sh
url=https://github.com/toyboot4e/qlover/releases/latest/download
version=$(curl -fsSL "$url/latest.json" | sed -n 's/.*"version": "\(.*\)".*/\1/p')
curl -fL -o /tmp/qlover.zip "$url/Qlover-$version-macos.zip" &&
  ditto -x -k /tmp/qlover.zip /Applications
```

Install with `cargo`:

```sh
cargo install --locked --git https://github.com/toyboot4e/qlover qlover-app
```

Run with Nix:

```sh
nix run github:toyboot4e/qlover#with-defaults        # GUI
nix run github:toyboot4e/qlover#with-defaults -- tui # TUI
```

`with-defaults` has the steno systems of [qlover-defaults](https://github.com/toyboot4e/qlover-defaults). See [docs/nix.md](docs/nix.md) to install Qlover with other plugins, also with Home Manager.

## Configuration

Qlover comes without steno systems. Install [qlover-defaults](https://github.com/toyboot4e/qlover-defaults), which has English Stenotype, Lapwing, Pinchord and Mejiro, with `qlover`, which needs `git` for it:

```sh
qlover plugin install https://github.com/toyboot4e/qlover-defaults
```

The GUI and the TUI change the settings and save them to `config.toml`, where every field is optional. `qlover doctor` checks it. A folder `qlover-data` next to the program makes Qlover [portable](docs/config.md#portable). See [docs/config.md](docs/config.md) for where the file is, its fields, plugins and dictionaries.

## Usage

`qlover` opens the GUI, and `qlover tui` runs the TUI. `qlover headless` runs without a window, and prints strokes and messages.

## Functionalities

`{PLOVER:lookup}`, `{PLOVER:add_translation}`, `{PLOVER:suggestions}`, `{PLOVER:configure}`, `{PLOVER:focus}`, `{PLOVER:reload_dictionaries}`, `{PLOVER:reload_config}` and `{PLOVER:reconnect_machine}` work as in Plover, but a terminal cannot focus itself.

`qlover send-command lookup` has the running Qlover do `{PLOVER:lookup}`, and any other of those commands, as `plover_send_command` does. It finds the Qlover that started with the same configuration directory.

## Development

### Setup

#### macOS and Linux

Install [Nix](https://nixos.org/download) and [nix-direnv](https://github.com/nix-community/nix-direnv), then run this in the repository:

```sh
direnv allow
```

#### Windows

Install these:

- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) with C++
- [Git for Windows](https://gitforwindows.org)
- [mise](https://mise.jdx.dev/installing-mise.html#windows), [activated](https://mise.jdx.dev/shell-setup.html) in Git Bash

Then run this in the repository, in Git Bash:

```sh
mise trust
mise install
```

Do not install the commit hook of hk, as it needs treefmt and nixfmt, which [`mise.toml`](mise.toml) lacks.

### Fast debug build

In the Nix shell, and with mise on Windows, `cargo` goes through [mbx](https://github.com/jdx/mr-boxington), which shares builds between worktrees. It moves `target` to its cache and links to it, unless `MBX_TARGET_VIEWS=0`. On Windows, the link needs Developer Mode, without which `target` stays where it is.

Debug builds link the large dependencies of the GUI dynamically, except on Windows, so that rebuilds are faster. `--no-default-features --features gui` links them statically, and `--no-default-features` alone builds Qlover without the GUI.

### Tests

`just test` runs the tests, and `just e2e` those that type on this computer. `just e2e-linux` runs the ones of Linux in Docker, with X11, Wayland and IBus.

`just run-test` runs the GUI with the test configuration and dictionaries in `qlover/testdata`. `just run-as windows` runs it with its window as on Windows, or on `linux` or `macos`: only what Qlover draws changes, not the frame of the window, the tray, the dialogs or typing. `just run-new` runs it as for a new user, without configuration or plugins, and `just run-without-git` does so without `git` too.

`just screenshots` saves pictures of every screen of the GUI to `screenshots`, wide and narrow, dark and light, without opening a window. `just screenshots-ci` takes those that differ by platform on GitHub, from the pushed `main`, and downloads them to `screenshots/ci`.

### Releasing

Run `just release-keys` once. It creates the key and the certificate that releases are signed by, and gives them to the workflow on GitHub. Back up the folder that it names, and commit `qlover-update/release.pub`.

`just release 0.2.0` commits and tags a version. Push `main` and the tag, and the [workflow](.github/workflows/release.yml) builds it. Approve its two jobs that use the keys, first to sign and then to draft the release. Qlover offers it to users once you publish the draft as the latest release.

Publishing the draft also starts the [workflow](.github/workflows/crates.yml) that publishes the crates to crates.io, once you approve it. A version there cannot be replaced, only yanked. crates.io knows the workflow as a [trusted publisher](https://crates.io/docs/trusted-publishing), which only a crate that exists can have, so publish the first version by hand with `cargo publish --workspace`. Then add the workflow `crates.yml` with the environment `release` to the settings of each crate.

## License

[CC0 1.0](LICENSE). Steno systems have licenses of their own.
