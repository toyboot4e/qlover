---

title: Configuration
description: Profiles, dictionaries and chord modes in config.toml.
order: 2
---

Qlover reads `<config dir>/qlover/config.toml`, where the config directory is `$XDG_CONFIG_HOME` if it is set to an absolute path on Linux or macOS, or else:

| Platform | Config directory                |
|----------|---------------------------------|
| Linux    | `~/.config`                     |
| macOS    | `~/Library/Application Support` |
| Windows  | `%APPDATA%`                     |

## Portable

A folder `qlover-data` next to the program takes the place of the folders of the user. It has `config.toml`,
`plugins` and `systems`, so you can carry Qlover with its settings on a USB drive. The GUI offers to create it at
the first start.

## Example

Every field is optional:

```toml
default_profile = "main"

[profiles.main]
system = "english" # or "lapwing", "pinchord"
plover_hid = true # every Plover HID keyboard
gemini_pr = false # Gemini PR keyboards at every USB serial port
keyboard = false # stroke on every ordinary keyboard too
board = "steno-machine" # or "uni-v4", "asterisk", "multisteno", "jarne", "keyboard" and more
chord_mode = "first-up" # or "all-keys-up"
dictionaries = ["user.json", "system:main.json", "builtin:numbers"] # first wins
```

## Dictionaries

Dictionary files are Plover JSON, relative to the configuration file. Earlier dictionaries win over
later ones.

`system:main.json` is the file `main.json` in the folder of the system, `plugin:my-plugin/emoji` is the
dictionary `emoji` of the plugin `my-plugin`, and `builtin:numbers` translates `#` strokes to digits, as in `#SH` for `14`. Without `dictionaries`, the default dictionaries of the system
are used.

## Systems

Qlover comes without systems. They come in plugins, such as
[qlover-defaults](https://github.com/toyboot4e/qlover-defaults), which has English Stenotype, Lapwing, Pinchord
and Mejiro. Install it with `qlover`, which needs `git` for it:

```sh
qlover plugin install https://github.com/toyboot4e/qlover-defaults
qlover plugin update # later
qlover plugin uninstall qlover-defaults # to remove it
```

The Plugins page in the settings of the GUI and the terminal frontend (`u`) install, update, reinstall and uninstall plugins too.

It goes into the folder of plugins:

| OS      | Folder of plugins                              |
|---------|------------------------------------------------|
| Linux   | `~/.local/share/qlover/plugins`                |
| macOS   | `~/Library/Application Support/qlover/plugins` |
| Windows | `%APPDATA%\qlover\plugins`                     |

If `$XDG_DATA_HOME` is set to an absolute path on Linux or macOS, the folder is `$XDG_DATA_HOME/qlover/plugins`.
If Qlover is portable, it is `qlover-data/plugins`. The environment variable `QLOVER_PLUGINS` names another folder to look in first.

`system` is the name of a system, such as `"english"`, with the plugin if several have it, as in
`"qlover-defaults/english"`. A system of your own is `my-steno.toml` or `my-steno/system.toml` in `systems` next
to the configuration file.

## Machines

Qlover reads several devices at once. Every keyboard that speaks the Plover HID protocol is read once it is
plugged in, unless `plover_hid = false`. `gemini_pr = true` reads keyboards that speak Gemini PR, by opening
every USB serial port, which can restart another device there, such as an Arduino.
`keyboard = true` turns every ordinary keyboard into a steno machine too, also an external one, with Plover's default keymap.
Its letters, digits and punctuation are then strokes in every application until you turn off steno. Keys held
with a modifier work as usual.

`board` picks the keyboard that the frontends show strokes on.

## Chord modes

`first-up`, the default, sends a stroke as soon as any key is released. `all-keys-up` waits until every key
is released. Neither is for Gemini PR, whose keyboards decide themselves when a chord is complete. The terminal frontend (`m`) and the GUI save the chord mode you switch to into the
profile.

## Command line

| Option               | Overrides                            |
|----------------------|--------------------------------------|
| `--config <FILE>`    | The configuration file               |
| `--config-dir <DIR>` | The directory of `config.toml`       |
| `--profile <NAME>`   | The default profile                  |

`qlover config-dir` and `qlover config-file` print the directory and the file that Qlover uses, also with these options.

## Checking the configuration

Qlover starts even if the system or a dictionary of the profile is missing or invalid. It runs with the rest and shows the errors in its messages.

`qlover doctor` reads the configuration, loads every dictionary of every profile and prints the problems it finds, exiting with status 1 if there are any. It takes `--config` and `--profile` too.
