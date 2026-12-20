---

title: Configuration
description: Profiles, dictionaries and chord modes in config.toml.
order: 2
---

qlover reads `<config dir>/qlover/config.toml`, where the config directory is `$XDG_CONFIG_HOME` if it is set to an absolute path on Linux or macOS, or else:

| Platform | Config directory                |
| -------- | ------------------------------- |
| Linux    | `~/.config`                     |
| macOS    | `~/Library/Application Support` |
| Windows  | `%APPDATA%`                     |

## Example

Every field is optional:

```toml
default_profile = "main"

[profiles.main]
chord_mode = "first-up" # or "all-keys-up"
dictionaries = ["user.json", "main.json", "builtin:numbers"] # first wins
```

## Dictionaries

Dictionary files are Plover JSON, relative to the configuration file. Earlier dictionaries win over
later ones.

`builtin:numbers` translates `#` strokes to digits, as in `#SH` for `14`. Without `dictionaries`,
only the builtin dictionaries are used.

## Chord modes

`first-up`, the default, sends a stroke as soon as any key is released. `all-keys-up` waits until every key
is released. The terminal frontend (`m`) and the GUI save the chord mode you switch to into the
profile.

## Command line

| Option             | Overrides              |
| ------------------ | ---------------------- |
| `--config <FILE>`  | The configuration file |
| `--profile <NAME>` | The default profile    |

## Checking the configuration

`qlover doctor` reads the configuration, loads every dictionary of every profile and prints the problems it finds, exiting with status 1 if there are any. It takes `--config` and `--profile` too, and `qlover-tui doctor` and `qlover-gui doctor` do the same.
