# qlover

WIP stenography engine in Rust that learns from [Plover](https://github.com/openstenoproject/plover).

## Platforms

Output works on:

| Platform | Backend | Needs |
|----------|---------|-------|
| macOS | Quartz events | [Accessibility permission](#permissions) |
| Windows | `SendInput` | |
| Linux, X11 | XTEST | |
| Linux, Wayland | uinput | [write access to `/dev/uinput`](#permissions), `XKB_DEFAULT_LAYOUT` if not US |

Strokes come from one of these machines:

| Machine | Device | Needs |
|---------|--------|-------|
| `plover-hid` | Plover HID protocol over USB | Linux: [access to `/dev/hidraw*`](#permissions) |
| `gemini-pr` | Gemini PR protocol over a serial port | Linux: [access to the port](#permissions), often by the group `dialout` or `uucp` |
| `keyboard` | The keyboard of the computer, with Plover's default keymap | macOS: [Accessibility permission](#permissions). Linux: [read access to `/dev/input`, write access to `/dev/uinput`](#permissions) |

While `keyboard` is the machine and output is on, its letters, digits and punctuation are strokes in every application. Keys held with a modifier work as usual, and so do all keys once `Enable steno` is off, with `ctrl+o` in the TUI. The GUI and the TUI remember it for the next run, in `state.toml` in `$XDG_STATE_HOME/qlover`, or else in the state or local data directory of the platform.

## Permissions

qlover detects the permissions that it lacks and tells how to grant them: the GUI and the TUI above everything else, `qlover` in its log. It checks again every second, so most take effect without a restart. Hiding the advice, with its button or `g` in the TUI, leaves a short notice that brings it back.

| Platform | Permission | For | Detected | Granted by |
|----------|------------|-----|----------|------------|
| macOS | Accessibility | output, `keyboard` | yes | System Settings → Privacy & Security → Accessibility, which the GUI opens |
| Windows | none | | | |
| Windows | same rights as the focused window | output, `keyboard` | no | running qlover as administrator too |
| Linux, X11 | none | output | | |
| Linux, Wayland or console | write access to `/dev/uinput` | output | yes | udev rule |
| Linux | write access to `/dev/uinput` | `keyboard` | yes | udev rule |
| Linux | read access to `/dev/input/event*` | `keyboard` | yes | group `input`, then a new login |
| Linux | access to `/dev/hidraw*` | `plover-hid` | yes | udev rule for the device |
| Linux | access to the serial port | `gemini-pr` | yes | the group of the port, then a new login |

On macOS, the permission belongs to the application that started qlover. With `cargo run` that is usually the terminal, so another terminal needs it again.

On Linux, qlover shows the command to run, but never runs it. The udev rules are:

```udev
# /etc/udev/rules.d/70-qlover-uinput.rules
KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
# /etc/udev/rules.d/70-qlover-<vendor>-<product>.rules, with the USB IDs of the device
KERNEL=="hidraw*", ATTRS{idVendor}=="<vendor>", ATTRS{idProduct}=="<product>", TAG+="uaccess"
```

The number of the file must be below 73, or udev ignores `uaccess`. On NixOS, add the rules with `services.udev.packages`, as `services.udev.extraRules` come too late.

The group `input` lets every program that you run read your keyboard, so join it only for the machine `keyboard`.

## Running

```sh
nix run github:toyboot4e/qlover-systems # GUI, with English Stenotype, Lapwing and Pinchord
nix run github:toyboot4e/qlover-systems -- tui # TUI
nix run github:toyboot4e/qlover-systems#qlover-tui # TUI, built without the GUI
nix run github:toyboot4e/qlover # GUI, without systems
```

Local development:

```sh
git clone https://github.com/toyboot4e/qlover-systems ../qlover-systems
cargo run -p qlover-app -- plugin fetch ../qlover-systems # its dictionaries
just run # GUI, with these systems
just run tui
```

In the Nix shell, `cargo` goes through [mbx](https://github.com/jdx/mr-boxington), which shares builds between worktrees. It moves `target` to its cache and links to it, unless `MBX_TARGET_VIEWS=0`.

## Configuration

qlover reads `config.toml` in the default configuration directory:

- Linux: `$XDG_CONFIG_HOME/qlover` or `~/.config/qlover`
- macOS: `$XDG_CONFIG_HOME/qlover` or `~/Library/Application Support/qlover`
- Windows: `%APPDATA%\qlover`

Every field in the config file is optional:

```toml
default_profile = "main"

[profiles.main]
system = "english" # or "qlover-systems/english", with the name of the plugin
machine = "plover-hid" # or "gemini-pr", "keyboard"
serial_port = "/dev/ttyACM0" # Gemini PR: the only USB one if left out
board = "steno-machine" # keyboard display, or "uni-v4", "polyglot", "asterisk", "mejiro-31", "keyboard"
chord_mode = "first-up" # or "all-keys-up", or "arpeggiate" for the keyboard: space ends a stroke
double_tap_repeat = false # not for Gemini PR: a chord stroked, then held, repeats
repeat_delay_ms = 200
repeat_interval_ms = 30
dictionaries = ["user.json", "system:main.json", "builtin:numbers"] # first wins
space_placement = "before" # or "after"
start_capitalized = false
start_attached = false
undo_levels = 100 # strokes that undo can erase at least
key_delay_ms = 0 # wait after each key, for applications that miss keys
log_strokes = false
log_translations = false
log_file = "strokes.log" # for both, relative to this file

[profiles.main.keymap] # device keys of the steno keys that differ from the system
"*" = ["*1", "*2", "S2-"]

[app] # GUI, whichever profile is in use
appearance = "system" # or "light", "dark"
always_on_top = false
start_minimized = false
keep_running = true # in the menu bar or the system tray once the window closes, not on Linux
```

`keymap` names the keys of a Plover HID device, which the other machines report their keys by too. A steno key in it is pressed by the device keys listed and no others, and a device key moves to the steno key that lists it. An empty list leaves a steno key without any. The other keys stay as in the system.

`system` defaults to `english`. qlover comes without systems. They come in plugins, such as [qlover-systems](https://github.com/toyboot4e/qlover-systems), which has English Stenotype, Lapwing and Pinchord. Install it with `qlover`, which needs `git` for it:

```sh
qlover plugin install https://github.com/toyboot4e/qlover-systems
qlover plugin update # later
```

The folder of plugins is:

- Linux: `$XDG_DATA_HOME/qlover/plugins` or `~/.local/share/qlover/plugins`
- macOS: `$XDG_DATA_HOME/qlover/plugins` or `~/Library/Application Support/qlover/plugins`
- Windows: `%APPDATA%\qlover\plugins`

`$QLOVER_PLUGINS` names another one to look in first. A system of your own is `my-steno.toml` or `my-steno/system.toml` in `systems` next to the configuration file. See [docs/plugins.md](docs/plugins.md) for plugins, and [docs/systems.md](docs/systems.md) to write a system.

Dictionary files are Plover JSON, relative to the configuration file. A `.modal` file of the plugin `plover-modal-dictionary` and a `.banks` file, which spells strokes by banks of keys, work too. `system:<file>` is a dictionary in the folder of the system, which takes no new entries. `builtin:numbers` translates `#` strokes to digits, as in `#SH` for `14`, and `builtin:empty` has no entries and holds the place of a dictionary to pick later. Without `dictionaries`, the default dictionaries of the system are used. A dictionary written as `{ path = "main.json", enabled = false }` is read but does not translate.

Copy Plover's `american_english_words.txt` into the configuration directory to spell suffixes as Plover does with its word list, as in `{^able}` choosing between `-able` and `-ible`.

Pass `--config <FILE>` or `--config-dir <DIR>`, and `--profile <NAME>`, to override the file or its directory and the default profile. `--version` prints the version, which also shows in the settings of the GUI and the help of the TUI.

`qlover` opens the GUI, or the TUI if built without the GUI. `qlover tui` runs the TUI, and `qlover headless` only prints strokes and messages.

The TUI and the GUI show the last stroke on a steno keyboard, the outlines of your last words, and the strokes made, also as Plover's paper tape. Both can:

- look up the outlines of a text and the text of an outline, and add translations to any enabled dictionary file, starting from the last stroke or word
- find the entries of the dictionaries by the start of their outline or text, change and remove them, and undo that
- enable, add, remove and reorder dictionaries, and save that to the profile
- change the settings of the profile above and save them to it; the default dictionaries of a system give way to those of the next one
- switch to another profile, make it the default one, add one with the default settings or as a copy of the profile in use, rename, reorder and remove them
- save the strokes shown to a text file next to the configuration file
- list the Plover HID devices and USB serial ports plugged in, and pick one
- switch to the `config.toml` of another directory and its default profile

The profile, the protocol, the device, the keyboard and the dictionaries show without opening the settings. In the GUI, the connection at the top opens the list of the devices, and typing the start of a name finds it in any list that drops down. Press `?` in the TUI for its keys. What its screen shows also takes clicks, or `Tab`, the arrow keys and `Enter`; most terminals select text with the mouse while `Shift` or `Option` is held. `Cmd+,`, or `Ctrl+,` outside macOS, opens the settings of the GUI, and `Cmd+W` closes its window on macOS. The GUI adds dictionary files that you open or drop on its window, reorders them as you drag them or press `Alt` and an arrow key on the selected one, puts another one in the place of any with its button `Change`, and follows the light or dark appearance of the system unless you pick one in its settings. Its log has a tab for strokes and one for messages, which counts the errors that you have not seen.

On macOS and Windows, closing the window of the GUI leaves it running in the menu bar or the system tray, unless `keep_running` is off. The menu of the icon shows the window, disables steno, reconnects the device and quits, and the icon is faint while steno is disabled. With `start_minimized`, the GUI starts with only the icon. Starting the GUI again with the same configuration directory shows the window of the one that runs.

`{PLOVER:lookup}`, `{PLOVER:add_translation}`, `{PLOVER:suggestions}`, `{PLOVER:configure}`, `{PLOVER:focus}`, `{PLOVER:reload_dictionaries}`, `{PLOVER:reload_config}` and `{PLOVER:reconnect_machine}` work as in Plover, but a terminal cannot focus itself.

`{PLOVER:set_config:'chord_mode':'arpeggiate','undo_levels':10}` changes settings of the profile and saves them, by their names above or by Plover's.

A profile with a missing or invalid system or dictionary does not keep qlover from starting: it runs with the rest and shows the errors in its messages.

`qlover doctor` checks the configuration and every system and dictionary it names, prints the problems and exits with status 1 if there are any.

`qlover send-command lookup` has the running qlover do `{PLOVER:lookup}`, and any other of those commands, as `plover_send_command` does. It finds the qlover that started with the same configuration directory.

`just run-test` runs the GUI with the test configuration and dictionaries in `qlover/testdata`. `just run-as windows` runs it with its window as on Windows, or on `linux` or `macos`: only what qlover draws changes, not the frame of the window, the tray, the dialogs or typing.

Debug builds link the large dependencies of the GUI dynamically, except on Windows, so that rebuilds are faster. `--no-default-features --features gui` links them statically, and `--no-default-features` alone builds qlover without the GUI.

## License

[CC0 1.0](LICENSE). Steno systems have licenses of their own.
