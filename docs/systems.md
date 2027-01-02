# Steno systems

A system has the keys of a steno theory, the keymaps and the rules of its spelling. It is a TOML file with the files that it names. Qlover comes without any: those of [qlover-defaults](https://github.com/toyboot4e/qlover-defaults) are examples. A system is either in a [plugin](plugins.md), or in `systems` next to the configuration file for one of your own.

What belongs where:

- **The system file** has what is data: keys, keymaps, spelling and default dictionaries.
- **Qlover** has logic that several systems share, which data turns on, such as [affix keys](#affix-keys) and [bank dictionaries](#bank-dictionaries).
- **[A program](#programs)** has the logic that only one system needs, so that the system file does not become a programming language, and no system needs a build of Qlover.

## The system file

```toml
#:schema https://raw.githubusercontent.com/toyboot4e/qlover/main/schema/system.json
name = "My Steno"
version = "1.0.0"

keys = "# S- T- K- P- W- H- R- A- O- * -E -U -F -R -P -B -L -G -T -S -D -Z"
implicit_hyphen_keys = "A- O- * -E -U"
undo_stroke = "*"
suffix_keys = ["-Z", "-D", "-S", "-G"]

[keymaps.plover_hid]
"#" = ["#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8", "#9", "#A", "#B", "#C"]
"S-" = ["S1-", "S2-"]
"T-" = ["T-"]
"*" = ["*1", "*2", "*3", "*4"]
# ... and the other keys

[orthography]
rules = [
  ['^(.*[^aeiou])y \^ s$', '${1}ies'], # city + s = cities
]
aliases = { able = "ible", ability = "ibility" }
word_list = "american_english_words.txt"

[dictionaries]
default = ["commands.json", "main.json", "builtin:numbers"]
```

Only `name`, `version`, `keys` and `keymaps.plover_hid` are needed. Paths are relative to the system file, and `<source>:<path>` is a file in a [source](plugins.md#sources) of the plugin. The [schema](../schema/system.json) lists every field.

- `keys` are in steno order. `implicit_hyphen_keys` are those that need no hyphen in an outline, which have to be next to each other in `keys`.
- `undo_stroke` takes back the last translation unless a dictionary has the stroke.
- `suffix_keys` are taken off a stroke that has no translation, and looked up alone. The first that gives one is used.
- `default` lists the dictionaries of a profile without `dictionaries`, the first taking precedence. A profile names a file of its system as `system:main.json`.

`qlover doctor` reads the system of every profile, and tells what is wrong with it.

## Keymaps

`[keymaps.plover_hid]` lists the device keys that press each steno key, by the names of [keys.md](keys.md#plover-hid). A device key that is not listed presses nothing, and one may not press two steno keys.

The keys of the other machines stand for those of Plover HID, so most systems need no more. `[keymaps.gemini_pr]`, `[keymaps.tx_bolt]`, `[keymaps.passport]`, `[keymaps.procat]`, `[keymaps.stentura]` and `[keymaps.keyboard]` list the steno keys that other keys press there, by the names of those machines, and leave the others as they are.

The user changes keymaps in the [configuration](config.md#fields), without a copy of the system.

## Orthography

`rules` spell a word with a suffix, such as `{^s}`. Each has a pattern for `<word> ^ <suffix>` and its replacement, with `${1}` for a group. A pattern has the syntax of the [`regex`](https://docs.rs/regex) crate, which has no lookaround. It matches from the start, in any case.

With a word list, the most common word that the rules spell is used, and `aliases` names suffixes to try in place of others. Without one, or if it has none of the words, the first rule that matches is used. Each word in the list has its rank after it, lower for a more common one. Qlover looks for the file next to the configuration file first, then in the system, and goes on without it.

## Affix keys

Keys whose text wraps the translation of the rest of a stroke, for a stroke that no dictionary has:

```toml
[affix_keys]
prefixes = { "" = "{}", "~" = "{}{-|}", "+" = "{^}", "~+" = "{^}{-|}" }
suffixes = { "-g" = "{^ing}", "-z" = "{^s}", "-gz" = "{^ings}" }
```

Each chord of the keys has its text. `""` is the text of a stroke without any of them. Macros, such as `=undo`, take no affixes.

## Bank dictionaries

A dictionary with the extension `.banks` spells a stroke by its parts, as Pinchord does. Each bank has some keys and a text for their chords:

```json
[
  { "keys": "K- T- N- S- &-", "outputs": { "T": "t", "KT": "d" } },
  { "keys": "A E Y I", "outputs": { "A": "a" } },
  { "keys": "-M -L -N -T -*", "outputs": { "-T": "t" } }
]
```

The texts are joined in the order of the banks. The letters of its keys stand for a chord without a text. A stroke with a key in no bank has no translation.

## Programs

Some systems cannot be written as data. [Mejiro](https://github.com/JEEBIS27/Mejiro_Engine), for Japanese, conjugates verbs, carries grammar from one stroke to the next, and rewrites the text of the stroke before. Such a system names a WebAssembly module:

```toml
program = "mejiro.wasm"
program_options = { output = "romaji" }
```

Qlover builds nothing, so the plugin has to have the compiled module. `program_options` has any values, which the program gets with each request.

Qlover asks the program for a stroke that no dictionary translates, so that the user can override it. Its answer has:

- `output`, in the syntax of dictionaries. `{:erase:<n>}` rewrites the text before, and `=undo` and `=repeat_last_translation` run as from a dictionary. Without an output, the stroke writes nothing and leaves nothing to undo.
- `state`, which Qlover keeps with the translation, so that undo restores the one before.
- `mode`, which undo leaves alone, such as whether to type romaji.

The program also learns whether its own text is right before the cursor, and whether there is anything to undo. It keeps nothing itself: the same request has the same answer.

Two functions are optional. One turns the text to type into keys, as an input method reads keys and not text, and can hold back the end of it until more follows, and can do [actions](plugins.md#actions) in between. The other finds the outlines of a text.

Requests and replies are JSON. [`wasm.rs`](../qlover/src/model/program/wasm.rs) lists the functions, and [`program.rs`](../qlover-core/src/program.rs) the fields. A program declares the version of the interface that it is for, and another one does not load. It imports nothing, so it reaches neither files nor the network. It has up to 64 MB of memory, and a call that runs for about a second is stopped, which leaves the stroke untranslated.

Keyboards cannot [run these programs](firmware.md#differences-from-the-desktop).
