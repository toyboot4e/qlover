# Plugins

Design of how Qlover finds and reads plugins: folders that add steno systems, their programs, and dictionaries to it.

Built so far: plugins with systems, [dictionaries](#dictionaries), their [sources](#sources) and their
[programs](#programs).

## Goals

- Installing a plugin is one command, and nothing more than putting a folder in place.
- [qlover-defaults](https://github.com/toyboot4e/qlover-defaults) is a plugin like any other.
- One plugin can hold several systems that share files, and plugins can use the same names for their systems.
- A plugin can wrap files of another project without a copy of them.
- A system can bring logic of its own, which cannot harm the computer.

## Layout

A plugin is a folder with a `plugin.toml`. The name of the folder is the name of the plugin.

```text
<data>/qlover/plugins/
  qlover-defaults/
    plugin.toml
    english.toml
    lapwing.toml
    pinchord/system.toml
<config>/qlover/systems/
  my-steno.toml
```

`plugin.toml` names the systems that the plugin provides, each with its system file:

```toml
#:schema https://raw.githubusercontent.com/toyboot4e/qlover/main/schema/plugin-1.json
format = 1

[systems]
english = "english.toml"
lapwing = "lapwing.toml"
pinchord = "pinchord/system.toml"
```

- A system file is what [systems.md](systems.md) calls `system.toml`. It can have any name, and needs no folder of its
  own.
- Paths in `plugin.toml` are relative to it. Paths in a system file, and `system:<file>` in a profile, are relative to
  the folder of the system file, so systems in one folder share files. No path in these files may leave the plugin.
- Qlover reads only what is listed, so sources, scripts and tests can lie next to it.
- `format` is the version of the file format, apart from that of system files. Qlover refuses a format it does not
  know, naming the format it supports.

The first line is optional, and has editors complete and check the fields. The one of a system file is
`#:schema https://raw.githubusercontent.com/toyboot4e/qlover/main/schema/system-1.json`.
The number in the name of a schema is the `format`, 2 for a system with a [program](#programs).

A system of one's own needs no plugin: it is `my-steno.toml` or `my-steno/system.toml` in `systems` next to the
configuration file. Having both is an error.

## Where plugins live

Qlover looks for plugins in these folders, in order:

1. `$QLOVER_PLUGINS`
2. `<data>/qlover/plugins`, or `qlover-data/plugins` next to the program if `qlover-data` exists
3. `plugins` next to the program, or `../share/qlover/plugins` or `../Resources/plugins` from there

If two of them have a plugin of the same name, the first is used.

`<data>` is `$XDG_DATA_HOME` if it is set to an absolute path on Linux or macOS, or else:

| OS      | Data directory                  |
|---------|---------------------------------|
| Linux   | `~/.local/share`                |
| macOS   | `~/Library/Application Support` |
| Windows | `%APPDATA%`                     |

Plugins are data that the user downloads, not configuration, so they stay out of the configuration directory, which
may be under version control. On macOS and Windows both directories are the same by default, and the names `plugins`
and `systems` keep them apart.

Users should not have to work out the path. When a system is not found, the error gives the command to run:

```sh
qlover plugin install https://github.com/toyboot4e/qlover-defaults
```

## Names of systems

The full name of a system in a plugin is the name of the plugin and the key in `[systems]`, so a system file can
move without breaking profiles:

```toml
[profiles.default]
system = "qlover-defaults/english"
```

A profile can leave out the plugin. `system = "english"` is, in order:

1. a system of one's own: a path relative to the configuration file, or a system in `systems` next to it
2. the only system `english` among all plugins
3. a system with that name in its system file, such as `English Stenotype`, as Plover names systems

If several plugins have an `english`, Qlover picks none and the error lists their full names. The GUI and the TUI show
and save full names, so installing another plugin does not change a profile set there.

## Dictionaries

A plugin can have dictionaries that belong to no system of its own, such as one of numbers or emoji:

```toml
format = 1

[dictionaries]
numbers = "numbers/two-digits.json"
emoji = "emoji-data:dictionaries/emoji.json"
```

- A path is relative to `plugin.toml`, or in a [source](#sources), and stays in the plugin.
- A profile names one as `plugin:<plugin>/<name>`. It can leave out the plugin if no other has the name. The GUI and the
  TUI list them with those of the system, and save full names.
- It takes no new entries, so that a new version of the plugin replaces it safely.
- Switching the system keeps it. Outlines with keys that the system lacks are left out, with a warning.

## Sources

Most files of a system often come from another project, such as the dictionaries of Lapwing. `plugin.toml` can pin that
project instead of copying the files:

```toml
format = 1

[systems]
lapwing = "lapwing.toml"

[sources.lapwing-aio]
git = "https://github.com/aerickt/plover-lapwing-aio"
rev = "ba917719aedd6c781794251a7ae555addd434b48"
```

A system file names a file there by the source and the path in it:

```toml
[dictionaries]
default = ["lapwing-aio:plover_lapwing/dictionaries/lapwing-base.json"]
```

- `rev` is a full commit hash, so everyone gets the same files, and a new version of a source is a change to the plugin.

- The name of a source has letters, digits, `-`, `_` and `.`. `builtin`, `system` and
  `plugin` are taken by dictionaries.

- Qlover fetches sources into `sources/<name>` in the folder of the plugin, and only when told to. A system whose
  source is missing is an error with the command to run.

- `optional = true` leaves a source out until the user asks for it, so that a plugin can offer many systems without a
  large download. Its systems and dictionaries are listed once it is there. `description` tells what it is for:

  ```toml
  [sources.palantype]
  git = "https://github.com/morinted/plover_palantype"
  rev = "52b1fee7da67a804829bad0e6ab1613da2b1d40f"
  optional = true
  description = "Palantype, for English"
  ```

- The configuration does not say which sources to have: it names a system, and an error tells how to fetch what is
  missing.

- A package, such as one of Nix, puts the files in `sources/<name>` itself.

Qlover does not run Python, so tables generated from the Python dictionaries of a project stay in the plugin.

## Commands

All but `uninstall` run `git`, which has to be installed:

- `qlover plugin install <url>` clones a plugin into `<data>/qlover/plugins` and fetches its sources. If that
  fails, it leaves nothing behind, but a source that cannot be fetched is only a warning: what does not need it works.
- `qlover plugin reinstall <url>` does so in place of the plugin there, which stays until the new one is complete. Its
  changes are lost. The name of an installed plugin works in place of the URL, and clones it from where it came from.
- `qlover plugin update [<name>]` pulls the plugins there, or one of them, and fetches the sources whose commit changed.
  One that fails does not stop the others.
- `qlover plugin uninstall <name>` removes a plugin there, with its changes. Of a link to a folder elsewhere, it removes
  only the link.
  Updates and reinstallations keep the optional sources that are there, and fetch no others.
- `qlover plugin fetch <plugin> [<source>…]` fetches the sources of a plugin, given its name or any folder, such as a
  checkout to work on. An optional source has to be named, and then only the named ones are fetched.
- `qlover plugin unfetch <plugin> <source>` removes an optional source.

The GUI installs, reinstalls, updates and uninstalls plugins with these commands, and asks before it replaces or removes
one. Below each plugin are its optional sources, with a checkbox to fetch or remove each. More than eight are in a list to
open. How a fetch or removal ended shows below them.

After a `git pull` by hand, `qlover plugin fetch` brings the sources up to date.

## Programs

Some systems cannot be written as data. [Mejiro](https://github.com/JEEBIS27/Mejiro_Engine), for Japanese, conjugates
verbs, carries grammar from one stroke to the next, and rewrites the text of the stroke before.

A program is a WebAssembly module that a system file names, and that systems of the plugin can share:

```text
mejiro/
  plugin.toml
  Cargo.toml, src/
  mejiro.wasm
  romaji.toml
  kana.toml
```

```toml
format = 2
program = "mejiro.wasm"
program_options = { output = "romaji" }
```

A system with a program needs format 2 of system files, so that an older Qlover refuses it with a clear error. Qlover
builds nothing: a plugin ships its compiled module. `program_options` has any values, which the program gets with each
request.

### Interface

Qlover asks the program to translate a stroke when no dictionary has a translation, so that users can override it. The
answer has:

- `output`, in the syntax of dictionaries. `{:erase:<n>}` rewrites the text before, and `=undo` and
  `=repeat_last_translation` run as from a dictionary. Without an output, the stroke only changes the mode.
- `state`, which Qlover keeps with the translation, so that undo restores the one before.
- `mode`, which undo leaves alone, such as whether to type romaji.

The program also learns whether its own text is right before the cursor. It keeps nothing itself, and the same request
has to have the same answer.

Two more functions are optional. One turns the text to type into keys, as an input method for Japanese reads keys and not
text, and can hold back the end of it until more follows. The other finds the outlines of a text.

- Requests and replies are JSON. The documentation of `qlover::model::program::wasm` lists the functions and fields.
- The interface has a version, which the program declares.
- A program imports nothing, so it has no access to files or the network. A call that runs for too long is stopped, and
  the stroke is untranslated then.

## Open questions

- Whether the TUI can install and update plugins too.
- Whether suggestions and the search for entries ask programs too, which can take a while for each stroke.
- What else a plugin can provide, such as shapes of the keyboard display.
