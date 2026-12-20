# Steno systems

Design of how qlover defines steno systems such as English Stenotype, Lapwing, StenoBee and Pinchord, where
they live, and how a user picks one.

Built so far: `system.toml` with keys, the Plover HID keymap, the undo stroke, suffix keys and default
dictionaries, read by `DataSystem`. English Stenotype is the builtin file `qlover/src/model/systems/english/system.toml`.
Profiles pick a system and fall back to its default dictionaries. Orthography rules, aliases and the word list
are in `system.toml`. Generic features and plugins are not built.

## Goals

- A new system needs no rebuild of qlover, and users need no Rust toolchain to install one.
- Systems are versioned apart from qlover, and an incompatible one fails to load with a clear error instead of
  misbehaving.
- English Stenotype works with no setup.
- Writing a system stays simple: most of a system is tables, not code.

## Three layers

| Layer | Holds | Written as |
|-------|-------|------------|
| Data | Keys, keymaps, undo stroke, orthography rules, default dictionaries | `system.toml` and dictionary files |
| Generic features | Logic that several systems share, such as bank dictionaries and affix keys | Rust in qlover, switched on by data |
| Plugins | Logic that only one system needs | WebAssembly modules |

A system starts as data. Logic that a second system also needs becomes a generic feature. Logic that stays
unique to one system goes to a plugin, instead of growing the data format into a programming language.

Systems as Rust crates that implement `StenoSystem` are rejected: each new or updated system would mean a rebuild
of qlover.

## Data: `system.toml`

A system is a folder with a `system.toml` and its assets. A sketch for English Stenotype:

```toml
format = 1
name = "English Stenotype"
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
  ['^(.*[aeiou]c) \^ ly$', '${1}ally'],  # artistic + ly = artistically
  # ...
]
aliases = { able = "ible", ability = "ibility" }
word_list = "american_english_words.txt"  # optional

[dictionaries]
default = ["user.json", "commands.json", "main.json", "builtin:numbers"]
```

- `format` is the version of the file format. qlover refuses a format it does not know, naming the format it
  supports. `version` is the version of the system itself, for users and package tools.
- Paths are relative to the system folder.
- Orthography rules use the syntax of the `regex` crate, which has no lookbehind, and `${1}` for groups. They match
  from the start in any case, as in Plover. The word list is looked up in the configuration directory, then in the
  system folder.
- A keymap lists the device keys of every steno key. Device keys left out press nothing, as Pinchord's spare
  `X` keys do.
- Only Plover HID keymaps are read today. The table form leaves room for others.

## Generic features

Each is a Rust feature of qlover that a system switches on in `system.toml`. Two are needed for Pinchord.

### Bank dictionaries

A dictionary that splits a stroke into banks of keys, looks each bank up in its own table and joins the results.
Pinchord spells every syllable this way, in `pinchord-31-4.py`, with the banks initials, vowels and finals.

```toml
[[dictionaries.banks]]
name = "pinchord-banks"
banks = ["T- S- P- W- H- R- &-", "A O I U ^", "-L -R -P -K -F -S -T -*"]
tables = "pinchord-banks.toml"
```

### Affix keys

Keys taken off a stroke before lookup, whose text wraps the translation of the rest. They apply only when the whole
stroke has no entry. Pinchord's extension does this for `#` and `+` before the word and `-e` and `-s` after it:

```toml
[[affix_keys]]
keys = "-s"
after = "{^~|^}s"

[[affix_keys]]
keys = "+-"
before = "{^}"
```

Plover's suffix keys are a narrower case: they fold off a key and look up the key alone. Both may end up as one
feature.

## Plugins

A plugin is a WebAssembly module that a system lists in `system.toml`. It implements one of a few hooks, such as
a dictionary lookup or a translation filter. The hook interface has a version of its own, which a plugin declares,
so qlover can refuse a plugin built for an interface it does not speak.

No system needs a plugin yet. The interface is designed when the first one does, from its real needs.

## Where systems live

- English Stenotype lives in this repository and is built into the binary, so that it works with no setup.
- Other systems live in their own repositories, or in one shared repository of systems, and are released apart
  from qlover. The `format` field, not the crate version, decides whether qlover can load them.

## Setting up a system

A profile names its system, either built in or by the path of its folder, relative to the configuration file:

```toml
[profiles.default]
system = "builtin:english"

[profiles.pinchord]
system = "systems/pinchord"
```

The system's default dictionaries load unless the profile lists `dictionaries` of its own. `system` defaults to
`builtin:english`. `qlover doctor` reads the system of every profile.

## Open questions

- Plover's English dictionaries and word list are GPL-2.0. Building them into qlover depends on qlover's license,
  which is not chosen yet.
- How users install a system: a folder they copy, a git URL that qlover fetches, or a package index.
- Whether a profile can override parts of its system, such as the keymap, without copying the folder.
- Whether systems keep the `#` digit notation of Plover JSON dictionaries, now that numbers live in dictionaries.
