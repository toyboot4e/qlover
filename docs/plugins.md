# Plugins

A plugin is a folder that adds [steno systems](systems.md) and dictionaries to Qlover. Its name is the name of the folder. [config.md](config.md#systems-and-plugins) tells where plugins go, and [nix.md](nix.md) how to install them with Nix.

```text
qlover-defaults/
  plugin.toml
  english.toml
  lapwing.toml
  pinchord/system.toml
  sources/ # fetched by Qlover
```

`plugin.toml` lists what the plugin has. Qlover reads nothing else, so that scripts and tests can lie next to it:

```toml
#:schema https://raw.githubusercontent.com/toyboot4e/qlover/main/schema/plugin.json
[systems]
english = "english.toml"
lapwing = "lapwing.toml"
pinchord = "pinchord/system.toml"

[dictionaries]
numbers = "numbers/two-digits.json"
emoji = "emoji-data:dictionaries/emoji.json"

[actions]
ime_on = { linux = "Hangul", windows = "Hangul", macos = "Hiragana" }

[sources.lapwing-aio]
git = "https://github.com/aerickt/plover-lapwing-aio"
rev = "ba917719aedd6c781794251a7ae555addd434b48"

[sources.emoji-data]
git = "https://github.com/example/emoji-data"
rev = "0123456789abcdef0123456789abcdef01234567"
optional = true
description = "Emoji by their names"
```

Paths are relative to `plugin.toml`. No path of a plugin may leave its folder.

## Systems

The full name of a system is the name of the plugin and that in `[systems]`, as in `system = "qlover-defaults/english"`. A profile can name one in these ways, and the first that fits is used:

1. a system file, or the folder of a `system.toml`, relative to the configuration file
2. `<name>.toml` or `<name>/system.toml` in `systems` next to the configuration file. Having both is an error.
3. the full name of a system in a plugin
4. the name of a system that only one plugin has
5. the `name` in a system file, such as `English Stenotype`

If several plugins fit, Qlover picks none, and the error lists the full names. The GUI and the TUI save full names, so that another plugin does not change a profile.

## Dictionaries

`[dictionaries]` has dictionaries for any system with their keys, such as one of numbers or emoji. A profile names one as `plugin:<plugin>/<name>`, or `plugin:<name>` if no other plugin has the name. Outlines with keys that the system lacks are left out, and counted in the list of the dictionaries.

Dictionaries of plugins take no new entries, so that an update can replace them.

## Actions

`[actions]` has what `{@name}` does in the systems of the plugin, as keys in the syntax of `{#…}`, on every platform or on `linux`, `windows` and `macos` each. A plugin cannot run a program: only the [configuration](config.md#actions) of the user can, and its actions replace those of the plugin.

## Sources

`[sources]` pins git repositories of other projects, so that a plugin needs no copy of their files. The plugin and its system files name a file there as `<source>:<path>`, such as `lapwing-aio:plover_lapwing/dictionaries/lapwing-base.json`.

- `rev` is a full commit hash, so that everyone gets the same files.
- A name has letters, digits, `-`, `_` and `.`, and does not start with `-` or `.`, or end with `.`. `builtin`, `system` and `plugin` are taken.
- `optional = true` leaves a source out until the user asks for it, for a plugin with more than most users need. Its systems and dictionaries can be picked once it is there. The list of the plugins names beside a plugin only what needs no optional source. `description` tells what it is for.
- Qlover fetches sources into `sources/<name>` in the plugin, and only when told to. It refuses if `sources`, or the folder of a source in it, is a link. A package puts them there itself.

Qlover does not run Python, so what the Python dictionaries of a project write has to be in a file of the plugin.

## Commands

All but `uninstall` and `unfetch` need `git`:

| Command                                    | What it does                                                                                                |
|--------------------------------------------|-------------------------------------------------------------------------------------------------------------|
| `qlover plugin install <url>`              | Clones a plugin and fetches its sources                                                                     |
| `qlover plugin reinstall <url or name>`    | Does so in place of the plugin there, whose changes are lost                                                |
| `qlover plugin update [<name>]`            | Pulls one plugin or all, and fetches the sources whose commit changed                                       |
| `qlover plugin uninstall <name>`           | Removes a plugin with its changes, or only the link if it is one to another folder                          |
| `qlover plugin fetch <plugin> [<source>…]` | Fetches the sources of a plugin, given its name or folder, or only those named, as optional ones have to be |
| `qlover plugin unfetch <plugin> <source>`  | Removes an optional source                                                                                  |

- An installation that fails leaves nothing behind. A source that cannot be fetched is only a warning, as the other systems work without it.
- A reinstallation keeps the old plugin until the new one is complete.
- An update that fails does not stop those of other plugins.
- Updates and reinstallations keep the optional sources that are there, and fetch no others.
- After a `git pull` by hand, `qlover plugin fetch` brings the sources up to date.

The Plugins page of the GUI and the TUI (`u`) do the same, and ask before they replace or remove a plugin. They change only those in the folder that `install` uses.
