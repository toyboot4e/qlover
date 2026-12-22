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
system = "builtin:english" # or the folder of a system.toml
chord_mode = "first-up" # or "all-keys-up"
double_tap_repeat = false # Plover HID: a chord stroked, then held, repeats
repeat_delay_ms = 200
repeat_interval_ms = 30
dictionaries = ["user.json", "main.json", "builtin:numbers"] # first wins
space_placement = "before" # or "after"
start_capitalized = false
start_attached = false
```

`system` defaults to the builtin English Stenotype. Another system is a folder with a `system.toml`, relative to the configuration file; see [docs/systems.md](docs/systems.md).

Dictionary files are Plover JSON, relative to the configuration file. `builtin:numbers` translates `#` strokes to digits, as in `#SH` for `14`. Without `dictionaries`, the default dictionaries of the system are used, which for English Stenotype is `builtin:numbers` alone. A dictionary written as `{ path = "main.json", enabled = false }` is read but does not translate.

Copy Plover's `american_english_words.txt` into the configuration directory to spell suffixes as Plover does with its word list, as in `{^able}` choosing between `-able` and `-ible`.

Pass `--config <FILE>` or `--config-dir <DIR>`, and `--profile <NAME>`, to override the file or its directory and the default profile. While running, the TUI (`c`) and the GUI (the `config dir` field) switch to the `config.toml` of another directory and its default profile. The TUI (`m`) and the GUI save the chord mode you switch to into the profile. The TUI (`t`) and the GUI show strokes as Plover's paper tape. The TUI (`d`) and the GUI enable or disable dictionaries and save it to the profile. `{PLOVER:reload_dictionaries}`, `{PLOVER:reload_config}` and `{PLOVER:reconnect_machine}` work as in Plover. `{PLOVER:lookup}` and `{PLOVER:add_translation}` open Plover's lookup and add-translation windows in both, and new entries go to the first enabled dictionary file of the profile.

`qlover doctor` checks the configuration and every system and dictionary it names, prints the problems and exits with status 1 if there are any. `qlover-tui doctor` and `qlover-gui doctor` do the same.

`just run-test qlover-tui` runs with the test configuration and dictionaries in `qlover/testdata`.
