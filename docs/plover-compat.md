# Plover compatibility

What qlover keeps from Plover's English system (`plover/system/english_stenotype.py`, `plover_stroke` and
`plover/translation.py`), and what it drops.

## Kept

- The 23 keys `#STKPWHRAO*EUFRPBLGTSDZ` in steno order, with `A- O- * -E -U` as the implicit hyphen keys.
- Stroke notation: parsing and canonical rendering match `plover_stroke` for strokes without digits, as in `RR`
  parsed as `R-R`.
- Plover JSON dictionaries: outlines are normalized on load, reading Plover's digits, so `12K` is stored as `#STK`.
  Every outline of Plover's `main.json` parses to the same keys as in Plover.
- Translation: the longest outline over recent strokes wins and replaces earlier translations, as in Plover.
- Suffix keys `-Z -D -S -G` are folded off a stroke that has no translation of its own, joining the outputs with
  a space.
- Undo: `*` takes back the last translation unless a dictionary maps it, and so does an `=undo` entry.
- Undo history of 100 strokes, Plover's default.
- Numbers: the builtin dictionary `builtin:numbers` translates each stroke of `#` with digit keys to its digits, as
  Plover writes an untranslated number stroke. A profile lists it among its dictionaries, or leaves it out.

## Dropped

| Feature | Plover | Reason |
|---------|--------|--------|
| Machine keymaps other than Plover HID | Gemini PR, Keyboard, Passport, Stentura, TX Bolt, Treal | qlover reads Plover HID only. |
| Digit rendering | `#S` rendered as `1` | Numbers belong in dictionaries, not in the system. Digits are only read when loading Plover dictionaries. |
| Feral number key | `#` anywhere in a stroke, as in `ST#`, from RTF/CRE | Only parse-time leniency for imported dictionaries. Where the number key sits on a machine is a keymap matter. |
| Undo with no history | Deletes the previous word with `Ctrl-BackSpace` or `Alt-BackSpace` | Undo does nothing when there is nothing to take back. |

## Undecided

| Feature | Plover | Proposal |
|---------|--------|----------|
| Formatting | `{^}`, `{&}`, `{-\|}`, spacing and capitalization | Next layer after the translator. Today dictionary text is shown as is. |
| Orthography | Regex rules and `able`/`ible` aliases, checked against a 4.4 MB word list | A language module of the formatting layer. Rules first, word list optional. |
| Prefix strokes | Outlines starting with `/`, only at the start of a word | Needs formatting to know where a word starts. |
| Legacy macro aliases | `{*}`, `{*!}`, `{*?}`, `{*+}` | Drop, keeping the `=name` forms. |
| Other macros | `=repeat_last_stroke`, `=retrospective_toggle_asterisk` and so on | Output as text for now. |
