# Configuration

Qlover reads `config.toml` in the default configuration directory:

- Linux: `$XDG_CONFIG_HOME/qlover` or `~/.config/qlover`
- macOS: `$XDG_CONFIG_HOME/qlover` or `~/Library/Application Support/qlover`
- Windows: `%APPDATA%\qlover`

## Portable

A folder `qlover-data` next to the program takes the place of the folders of the user, so that both can be carried on a USB drive or removed together:

```text
qlover (or qlover.exe)
qlover-data/
  config.toml
  plugins/
  systems/
  state.toml # whether steno is on and the welcome was dismissed
```

The welcome at the first start of the GUI and the TUI offers to create it, if Qlover can write there. To make Qlover portable later, create the folder and move `config.toml`, the dictionaries, `systems` and `plugins` into it. Dictionaries in the folder are written to `config.toml` by relative paths, so they are found wherever it goes. On macOS, the folder is next to the application if the program is in one. `--config` and `--config-dir` still pick another configuration.

## Fields

Every field in the config file is optional:

```toml
#:schema https://raw.githubusercontent.com/toyboot4e/qlover/main/schema/config.json
default_profile = "main"

[profiles.main]
system = "english" # or "qlover-defaults/english", with the name of the plugin
plover_hid = true # every Plover HID keyboard
gemini_pr = false # Gemini PR keyboards at every USB serial port
tx_bolt = false # the same for TX Bolt, in place of `gemini_pr`
passport = false # or Passport
procat = false # or ProCAT
stentura = false # or Stentura
serial_ports = [] # ports for these that are not USB, such as "/dev/ttyS0"
baud_rate = 9600 # speed of the serial ports, if not that of the protocol: 38400 for Passport, 9600 for the others
keyboard = false # stroke on every ordinary keyboard too
board = "steno-machine" # keyboard display, or "uni-v4", "mejiro-31", "jarne", "leversteno", "polyglot", "asterisk" (also Picosteno), "multisteno", "ecosteno", "jaffle", "keyboard"
chord_mode = "first-up" # or "all-keys-up", or "arpeggiate" for `keyboard`: space ends a stroke. Not for serial ports
double_tap_repeat = false # not for serial ports: a chord stroked, then held, repeats
repeat_delay_ms = 200
repeat_interval_ms = 30
dictionaries = ["user.json", "system:main.json", "builtin:numbers"] # first wins
space_placement = "before" # or "after"
start_capitalized = false
start_attached = false
undo_levels = 100 # strokes that undo can erase at least
key_delay_ms = 20 # wait after each key, for applications that miss keys
keyboard_layout = "us" # as "de" or "de(neo)", if the one that Qlover finds is wrong, only for uinput on Linux
unicode_input = false # type characters without a key by Ctrl+Shift+U, for IBus and Fcitx, only for uinput on Linux
log_strokes = false
log_translations = false
log_file = "strokes.log" # for both, relative to this file

[keymap.english.keyboard] # or `plover-hid`, `gemini-pr`, `tx-bolt` and so on: keys that differ from the system
"*" = ["t", "g", "b"]
A- = ["c", "space"]

[actions] # what `{@name}` does, in place of the plugin of the system
ime_on = { run = ["fcitx5-remote", "-o"] }

[app] # GUI, whichever profile is in use
language = "en" # or "ja"
appearance = "system" # or "light", "dark"
layout = "rows" # or "columns", which needs a wide window, or "auto" by the shape of the window
always_on_top = false
start_minimized = false
keep_running = false # or true, to stay in the menu bar or the system tray once the window closes, not on Wayland
check_updates = true # or false, to not look for new versions, which only the downloads of GitHub Releases do
```

The first line is for editors with [Tombi](https://github.com/tombi-toml/tombi) or [Taplo](https://github.com/tamasfe/taplo), which then complete and check the fields. Qlover writes it into a new file. A tag in place of `main` picks the fields of that version.

Without `default_profile`, Qlover starts with the profile `my profile`, or with `default` if the file has that, as earlier versions named it.

Every Plover HID keyboard is read, so there is nothing to set for one. See [platforms.md](platforms.md#machines) for the others.

A serial port is read as one protocol, so only one of `gemini_pr`, `tx_bolt`, `passport`, `procat` and `stentura` is on at a time. Turning one on in the GUI or the TUI turns off the others. If the file has several, the first of them in this order counts.

`chord_mode` and the settings of the repeat do nothing for the devices at serial ports, which send whole chords: they decide themselves when one is complete, and do not tell when keys are held. `arpeggiate` is for `keyboard` only, and Plover HID keyboards then wait for all keys to be up.

`keymap` has a table for each system and machine, which all profiles with the system share. A system has its name as in a profile, in quotes if it has a `/`. Each machine has its own keys: [keys.md](keys.md) names them. A steno key in it is pressed by the device keys listed and no others, and a device key moves to the steno key that lists it. An empty list leaves a steno key without any. The other keys stay as in the system. The settings of the GUI edit it too: click a key to pick what it presses. In the TUI, `k` lists the keys.

## Systems and plugins

`system` defaults to `english`. Qlover comes without systems. They come in plugins, such as [qlover-defaults](https://github.com/toyboot4e/qlover-defaults), which has English Stenotype, Lapwing, Pinchord and PSS, and [optional ones](plugins.md#sources), such as Mejiro. Install it with `qlover`, which needs `git` for it:

```sh
qlover plugin install https://github.com/toyboot4e/qlover-defaults
qlover plugin update # later
qlover plugin uninstall qlover-defaults # to remove it
```

The Plugins page in the settings of the GUI and the TUI (`u`) install, update, reinstall and uninstall plugins too.

The folder of plugins is:

- Linux: `$XDG_DATA_HOME/qlover/plugins` or `~/.local/share/qlover/plugins`
- macOS: `$XDG_DATA_HOME/qlover/plugins` or `~/Library/Application Support/qlover/plugins`
- Windows: `%APPDATA%\qlover\plugins`
- [Portable](#portable): `qlover-data/plugins` next to the program, instead of the above

`$QLOVER_PLUGINS` names another one to look in first. A package can have plugins in `plugins` next to the program, `../share/qlover/plugins` or `../Resources/plugins`, which come last. A system of your own is `my-steno.toml` or `my-steno/system.toml` in `systems` next to the configuration file. See [plugins.md](plugins.md) for what a plugin has, and [systems.md](systems.md) to write a system.

## Dictionaries

Dictionary files are Plover JSON, relative to the configuration file. Qlover creates new ones in `dict` next to it, and lists the files right in that folder among those to add. A `.modal` file of the plugin `plover-modal-dictionary` and a `.banks` file, which spells strokes by banks of keys, work too.

A profile's `dictionaries` list can name:

- `<path>`: a dictionary file relative to `config.toml`
- `system:<file>`: a dictionary in the folder of the system, which takes no new entries
- `plugin:<plugin>/<name>`: a dictionary that a plugin has for any system with its keys, or `plugin:<name>` if no other plugin has the name; it takes no new entries either
- `builtin:numbers`: translates `#` strokes to digits, as in `#SH` for `14`
- `builtin:empty`: has no entries
- `{ path = "main.json", enabled = false }`: read, but does not translate

Without `dictionaries`, the default dictionaries of the system are used. Picking another system in Qlover puts all of its default dictionaries, in their order, in the place of those of the system before it, or after the others if there are none.

Copy Plover's `american_english_words.txt` into the configuration directory to spell suffixes as Plover does with its word list, as in `{^able}` choosing between `-able` and `-ible`.

## Actions

`{@name}` in a dictionary, or from the program of a system, does the action of that name. The plugin of the system can have one, as the Mejiro systems have `ime_on` and `ime_off`, and `[actions]` replaces it for every system:

```toml
[actions]
ime_on = "Hangul"                                                            # keys, as in `{#…}`
ime_off = { linux = "Hangul_Hanja", windows = "Hangul_Hanja", macos = "Eisu_toggle" } # keys of each platform
lock = { run = ["loginctl", "lock-session"] }                                # a program and its arguments
calc = { run = { linux = ["gnome-calculator"], macos = ["open", "-a", "Calculator"] } } # a program of each platform
```

`run` starts the program itself, found on `PATH`, with its arguments as they are, and no shell. A script runs by the interpreter of its `#!` line, and one without it, or that is not executable, does not start. Typing waits until the program ends, for up to a second, so that the text after it reaches what it changed; one that takes longer goes on by itself.

For pipes, `&&` or variables, run a shell as the program. `sh` and `cmd` start in a moment, while `fish -c` reads `config.fish` first, which `--no-config` skips:

```toml
[actions]
note = { run = ["sh", "-c", "date +%T >> ~/strokes.txt"] }
ime_on = { run = { linux = ["sh", "-c", "fcitx5-remote -o || ibus engine mozc-jp"], windows = ["cmd", "/C", "my-ime.bat on"] } }
ime_off = { run = { linux = ["fish", "--no-config", "-c", "fcitx5-remote -c"] } }
```

An action that is not there, or does nothing on the platform, is skipped: the Messages tab, or the log without a window, tells it once, and the row of a dictionary counts the entries that name one. A program that does not start is skipped too, and the log tells it.

## Other configurations

- `--config <FILE>` or `--config-dir <DIR>` overrides the configuration file or its directory.
- `--profile <NAME>` overrides the default profile.
- `qlover config-dir` and `qlover config-file` print the directory and the file that Qlover uses, also with those options.
- `--version` prints the version, which also shows in the settings of the GUI and the help of the TUI.
- `--help` prints all commands and options.

## Changes and problems

`{PLOVER:set_config:'chord_mode':'arpeggiate','undo_levels':10}` changes settings of the profile and saves them, by their names above or by Plover's.

Problems do not keep Qlover from starting. It runs with the rest and shows the errors in its messages:

- An unknown field or an invalid value is ignored, and so is an invalid entry of a list, such as one dictionary, or a steno key of a keymap that does not fit the system. Its line stays in the file until you fix it, except that a change to a list or a keymap in the app writes the whole of it without the invalid entries.
- A file that is not TOML starts Qlover with the default settings, and is not written to until it is fixed. If Qlover runs already, it keeps the settings it has.
- A missing or invalid system or dictionary is left out.

`qlover doctor` checks the configuration and every system and dictionary it names, prints the problems and exits with status 1 if there are any. Before them, it prints in Markdown what a bug report needs: the version, platform, keyboard layout, devices, missing permissions and plugins, with `~` for the home directory.
