<!-- rumdl-disable MD033 MD041 -->

<p align="center">
    <img width="160" alt="Icon of Qlover: a white bird made of clover leaves, on a green steno key" src="qlover-gui/icons/app.svg" />
</p>

<h1 align="center">Qlover</h1>

<p align="center"><i>WIP stenography engine in Rust, compatible with <a href="https://github.com/opensteno/plover">Plover</a> dictionaries.</i></p>

<p align="center"><a href="https://qlover.app/"><b>qlover.app</b></a>: first steps, demo and docs</p>

<p align="center">
    <a href="https://github.com/toyboot4e/qlover/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/toyboot4e/qlover/actions/workflows/ci.yml/badge.svg?branch=main" /></a>
    <a href="https://github.com/toyboot4e/qlover/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/toyboot4e/qlover" /></a>
    <a href="https://crates.io/crates/qlover-app"><img alt="crates.io" src="https://img.shields.io/crates/v/qlover-app" /></a>
    <a href="LICENSE"><img alt="License: CC0-1.0" src="https://img.shields.io/badge/license-CC0--1.0-blue" /></a>
</p>

<!-- rumdl-enable MD033 MD041 -->

## Platforms

Qlover runs on macOS, Windows and Linux, with X11 or Wayland. It reads strokes from a Plover HID device, a serial device that speaks Gemini PR, TX Bolt, Passport or the protocol of ProCAT or Stentura writers, or the keyboard of the computer. See [docs/platforms.md](docs/platforms.md) for the permissions that these need.

It can also translate on the keyboard itself, with QMK, ZMK or RMK, though only QMK has run on a real keyboard so far. See [docs/firmware.md](docs/firmware.md).

## Running

Download it from the [releases](https://github.com/toyboot4e/qlover/releases/latest). This is the only form that [updates itself](docs/updates.md), once you confirm it.

| Platform            | File                                      | To install                                                                                                         |
|---------------------|-------------------------------------------|--------------------------------------------------------------------------------------------------------------------|
| macOS 11 or later   | `Qlover-macos.zip`                        | Move `Qlover.app` to the Applications folder, then [allow it](docs/trouble_shooting.md#macos-does-not-open-qlover) |
| Windows 10 or later | `Qlover-windows-….zip`                    | Unpack it to a folder that you can write to                                                                        |
| Linux               | `Qlover-linux-….tar.gz`, for glibc 2.36   | Unpack it to a folder that you can write to. It needs `libxkbcommon`, and `curl` to update                         |

On macOS, better install it with `curl`. It then opens without Open Anyway, which macOS only asks for after a download by a browser:

```sh
curl -fL -o /tmp/qlover.zip \
  https://github.com/toyboot4e/qlover/releases/latest/download/Qlover-macos.zip &&
  ditto -x -k /tmp/qlover.zip /Applications
```

Install with `cargo`:

```sh
cargo install --locked qlover-app
```

Run with Nix:

```sh
nix run github:toyboot4e/qlover#with-defaults        # GUI
nix run github:toyboot4e/qlover#with-defaults -- tui # TUI
```

`with-defaults` has the steno systems of [qlover-defaults](https://github.com/toyboot4e/qlover-defaults). See [docs/nix.md](docs/nix.md) to install Qlover with other plugins, also with Home Manager.

## Configuration

Qlover comes without steno systems. Install [qlover-defaults](https://github.com/toyboot4e/qlover-defaults), which has English Stenotype, Lapwing, Pinchord and PSS, with `qlover`, which needs `git` for it:

```sh
qlover plugin install https://github.com/toyboot4e/qlover-defaults
```

Other systems in it, such as Mejiro, are downloaded once you check them in the settings, or by `qlover plugin fetch qlover-defaults mejiro`.

The GUI and the TUI change the settings and save them to `config.toml`, where every field is optional. `qlover doctor` checks it and prints what a bug report needs. A folder `qlover-data` next to the program makes Qlover [portable](docs/config.md#portable). See [docs/config.md](docs/config.md) for where the file is, its fields, plugins and dictionaries.

## Usage

Run `qlover` for the GUI, `qlover tui` for the TUI, or `qlover headless` to run without a window and print strokes and messages. Other subcommands include:

- `qlover doctor`: check the configuration, systems and dictionaries, and print environment details
- `qlover config-dir` / `qlover config-file`: print the configuration directory or file path
- `qlover plugin …`: install, update, reinstall, uninstall, fetch or unfetch plugins (see [docs/plugins.md](docs/plugins.md))
- `qlover export <file>`: write a profile as a table for keyboard firmware (see [docs/firmware.md](docs/firmware.md))
- `qlover send-command <cmd>`: send a Plover command to a running Qlover

Pass `--help` for all options, including `--config`, `--config-dir` and `--profile`.

## Plover commands

`{PLOVER:lookup}`, `{PLOVER:add_translation}`, `{PLOVER:suggestions}`, `{PLOVER:configure}`, `{PLOVER:focus}`, `{PLOVER:reload_dictionaries}`, `{PLOVER:reload_config}` and `{PLOVER:reconnect_machine}` work as in Plover, but a terminal cannot focus itself.

`qlover send-command lookup` has the running Qlover do `{PLOVER:lookup}`, and any other of those commands, as `plover_send_command` does. It finds the Qlover that started with the same configuration directory.

See [docs/plover-compat.md](docs/plover-compat.md) for what Qlover keeps from Plover, what it adds and what it drops.

## Documentation

See [docs/README.md](docs/README.md) for the user documentation (also published on [qlover.app](https://qlover.app/)), and [docs/dev/README.md](docs/dev/README.md) for contributor documentation.

## Development

See [docs/dev/README.md](docs/dev/README.md) for setup (Nix on macOS and Linux, mise on Windows), fast debug builds, tests and workspace layout. See [docs/dev/release.md](docs/dev/release.md) for releasing.

## License

[CC0 1.0](LICENSE). Steno systems have licenses of their own.
