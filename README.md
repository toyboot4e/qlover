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

qlover reads `config.toml` in the default configuration directory:

- Linux: `$XDG_CONFIG_HOME/qlover` or `~/.config/qlover`
- macOS: `$XDG_CONFIG_HOME/qlover` or `~/Library/Application Support/qlover`
- Windows: `%APPDATA%\qlover`

Every field in the config file is optional:

```toml
default_profile = "main"

[profiles.main]
chord_mode = "first-up" # or "all-keys-up"
dictionaries = ["user.json", "main.json", "builtin:numbers"] # first wins
```

Dictionary files are Plover JSON, relative to the configuration file. `builtin:numbers` translates `#` strokes to digits, as in `#SH` for `14`. Without `dictionaries`, only the builtin dictionaries are used.

Pass `--config <FILE>` and `--profile <NAME>` to override the file and the default profile. The TUI (`m`) and the GUI save the chord mode you switch to into the profile.

`qlover doctor` checks the configuration and every dictionary it names, prints the problems and exits with status 1 if there are any. `qlover-tui doctor` and `qlover-gui doctor` do the same.

`just run-test qlover-tui` runs with the test configuration and dictionaries in `qlover/testdata`.
