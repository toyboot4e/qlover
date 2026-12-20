# qlover

WIP stenography engine in Rust, ported from [Plover](https://github.com/openstenoproject/plover).

## Platforms

Output works on:

| Platform | Backend | Needs |
|----------|---------|-------|
| macOS | Quartz events | Accessibility permission |
| Windows | `SendInput` | |
| Linux, X11 | XTEST | |
| Linux, Wayland | uinput | write access to `/dev/uinput`, `XKB_DEFAULT_LAYOUT` if not US |

## Running

Assumes Plover HID protocol.

```sh
nix run github:toyboot4e/qlover#qlover-tui
nix run github:toyboot4e/qlover#qlover-gui
```

Local development:

```sh
just run qlover-tui
just run qlover-gui
```

Reading `/dev/hidraw*` may need a udev rule granting your user access to the device.

## Configuration

qlover reads `<config dir>/qlover/config.toml`, where the config directory is `~/.config` on Linux, `~/Library/Application Support` on macOS and `%APPDATA%` on Windows. Every field is optional:

```toml
default_profile = "main"

[profiles.main]
chord_mode = "first-up" # or "all-keys-up"
dictionaries = ["user.json", "main.json"] # Plover JSON, relative to this file, first wins
numbers = true # builtin dictionary from `#` strokes to digits, after the files
```

Pass `--config <FILE>` and `--profile <NAME>` to override them. The TUI (`m`) and the GUI save the chord mode you switch to into the profile.

`just run-test qlover-tui` runs with the test configuration and dictionaries in `qlover/testdata`.
