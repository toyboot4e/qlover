# Steno systems

Design of how Qlover defines steno systems such as English Stenotype, Lapwing, StenoBee and Pinchord, where
they live, and how a user picks one.

Built so far: `system.toml` with keys, the Plover HID keymap, the undo stroke, suffix keys, affix keys, orthography
and default dictionaries, read by `DataSystem`. Profiles pick a system and fall back to its default dictionaries.
[Plugins](plugins.md) bring systems and their programs. No system is part of Qlover: English Stenotype, Lapwing,
Pinchord and Mejiro live in [qlover-defaults](https://github.com/toyboot4e/qlover-defaults), and the tests use small ones in
`qlover/testdata/plugins/test`.

## Goals

- A new system needs no rebuild of Qlover, and users need no Rust toolchain to install one.
- Systems are versioned apart from Qlover, and an incompatible one fails to load with a clear error instead of
  misbehaving.
- English Stenotype works with no setup once the systems are installed with Qlover.
- Writing a system stays simple: most of a system is tables, not code.

## Three layers

| Layer            | Holds                                                                      | Written as                          |
|------------------|----------------------------------------------------------------------------|-------------------------------------|
| Data             | Keys, keymaps, undo stroke, orthography rules, default dictionaries        | `system.toml` and dictionary files  |
| Generic features | Logic that several systems share, such as bank dictionaries and affix keys | Rust in Qlover, switched on by data |
| Programs         | Logic that only one system needs                                           | WebAssembly modules                 |

A system starts as data. Logic that a second system also needs becomes a generic feature. Logic that stays
unique to one system goes to a program, instead of growing the data format into a programming language.

Systems as Rust crates that implement `StenoSystem` are rejected: each new or updated system would mean a rebuild
of Qlover.

## Data: `system.toml`

A system is a system file, here called `system.toml`, and its assets. A sketch:

```toml
format = 1
name = "My Steno"
version = "1.0.0"

keys = "# S- T- K- P- W- H- R- A- O- * -E -U -F -R -P -B -L -G -T -S -D -Z"
implicit_hyphen_keys = "A- O- * -E -U"
undo_stroke = "*"
suffix_keys = ["-Z", "-D", "-S", "-G"]

[keymaps.plover_hid]
"#" = ["#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8", "#9", "#A", "#B", "#C"]
"S-" = ["S1-", "S2-"]
"*" = ["*1", "*2", "*3", "*4"]
"T-" = ["T-"]
# ... one entry per key

[orthography]
rules = [
  ['^(.*[^aeiou])y \^ s$', '${1}ies'],  # city + s = cities
  # ...
]
aliases = { able = "ible", ability = "ibility" }
word_list = "american_english_words.txt"  # optional

[dictionaries]
default = ["commands.json", "main.json", "builtin:numbers"]
```

- `format` is the version of the file format, 1 or, for a system with a [program](#programs), 2. Qlover refuses a format
  it does not know, naming the formats it supports. `version` is the version of the system itself, for users and package tools.
- Paths are relative to the folder of the system file. A profile names a dictionary there as `system:main.json`. It
  takes no new entries, so that a new version of the system replaces it safely.
- Orthography rules use the syntax of the `regex` crate, which has no lookbehind, and `${1}` for groups. They match
  from the start in any case, as in Plover. The word list is looked up in the configuration directory, then in the
  folder of the system file.
- A keymap lists the device keys of every steno key. Device keys left out press nothing, as Pinchord's spare
  `X` keys do.
- The keys of Gemini PR and the keyboard stand for those of Plover HID. `[keymaps.gemini_pr]` and `[keymaps.keyboard]`
  list the steno keys that other keys press there, as Palantype needs, and leave the others as they are. The names are
  those of [keys.md](../keys.md).

## Generic features

Each is a Rust feature of Qlover that data switches on. Pinchord uses both.

### Bank dictionaries

A dictionary that splits a stroke into banks of keys, looks each bank up in its own table and joins the results.
Pinchord spells every syllable this way, with the banks initials, vowels and finals. The letters of its keys stand
for a chord without a text.

```json
[
  { "keys": "K- T- N- S- &-", "outputs": { "T": "t", "KT": "d" } },
  { "keys": "A E Y I", "outputs": { "A": "a" } },
  { "keys": "-M -L -N -T -*", "outputs": { "-T": "t" } }
]
```

It is a file with the extension `.banks`.

### Affix keys

Keys taken off a stroke before lookup, whose text wraps the translation of the rest. They apply only when the whole
stroke has no entry, and not to macros. Each chord of them has its text, with `""` for a stroke without any:

```toml
[affix_keys]
prefixes = { "" = "{}", "~" = "{}{-|}", "+" = "{^}", "~+" = "{^}{-|}" }
suffixes = { "-g" = "{^ing}", "-z" = "{^s}", "-gz" = "{^ings}" }
```

Plover's suffix keys are a narrower case: they fold off a key and look up the key alone. Both may end up as one
feature.

## Programs

A program is a WebAssembly module that a system file names, for logic such as the grammar of Mejiro.
[plugins.md](plugins.md#programs) has its interface.

## Where systems live

- Systems live in their own repositories, or in one shared repository of systems, and are released apart from
  Qlover. The `format` field, not the crate version, decides whether Qlover can load them.
- [qlover-defaults](https://github.com/toyboot4e/qlover-defaults) is data that Qlover reads at run time, under
  licenses of its own. Of Qlover, only the packages of the flake that end with `with-defaults` contain it.

## Setting up a system

A system comes in a plugin, or is one of the user in `systems` next to the configuration file.
[plugins.md](plugins.md) tells where plugins live and how a profile names a system:

```toml
[profiles.default]
system = "english"

[profiles.pinchord]
system = "pinchord"
```

The user changes the keymap of a system without a copy of the folder. The changes belong to the system and not to a profile, as they name its steno keys, and profiles with the same system and device would repeat them. They list only the steno keys that differ:

```toml
[keymap.english.plover-hid]
"*" = ["*1", "*2", "S2-"]
```

`*` gives up its other device keys, and `S2-` no longer presses `S-`.

The tables `gemini-pr` and `keyboard` do the same with the keys of those machines. Each machine starts from the keymap of the system, by the Plover HID key that each of its keys stands for.
The system's default dictionaries load unless the profile lists `dictionaries` of its own. `system` defaults to
`english`. `qlover doctor` reads the system of every profile.

## Open questions

- How a system adds a keyboard to show strokes on. The ones to pick from are builtin.
- Whether a profile can override more of its system than the keymap, without copying it.
- Whether systems keep the `#` digit notation of Plover JSON dictionaries, now that numbers live in dictionaries.
