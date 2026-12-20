# Plover compatibility

What qlover keeps from Plover's English system (`plover/system/english_stenotype.py` and `plover_stroke`), and what
it drops.

## Kept

- The 23 keys `#STKPWHRAO*EUFRPBLGTSDZ` in steno order, with `A- O- * -E -U` as the implicit hyphen keys.
- Stroke notation: parsing and canonical rendering match `plover_stroke` for strokes without digits, as in `RR`
  parsed as `R-R`.

## Dropped

| Feature | Plover | Reason |
|---------|--------|--------|
| Machine keymaps other than Plover HID | Gemini PR, Keyboard, Passport, Stentura, TX Bolt, Treal | qlover reads Plover HID only. |

## Undecided

| Feature | Plover | Proposal |
|---------|--------|----------|
| Number key | `#` with `NUMBERS` turns `#S` into `1` in steno notation | Drop from the system. The Plover JSON loader rewrites digit notation such as `12K` into `#STK`, and numbers come from dictionary entries. |
| Feral number key | `#` anywhere in a stroke, as in `ST#`, from RTF/CRE | Drop. It is only parse-time leniency for imported dictionaries and does not move the key on the machine. |
| Orthography | Regex rules and `able`/`ible` aliases, checked against a 4.4 MB word list | A language module in the formatting layer, not the keyboard system. Rules first, word list optional. |
| Suffix keys | `-Z -D -S -G` folded off an untranslated stroke | Part of the translator. |
| Undo stroke | `*` undoes the last translation | Part of the translator, configurable per system. |
