# Plover compatibility

What qlover keeps from Plover's English system (`plover/system/english_stenotype.py`, `plover_stroke`,
`plover/translation.py` and `plover/formatting.py`), and what it drops.

## Kept

- The 23 keys `#STKPWHRAO*EUFRPBLGTSDZ` in steno order, with `A- O- * -E -U` as the implicit hyphen keys.
- Stroke notation: parsing and canonical rendering match `plover_stroke` for strokes without digits, as in `RR`
  parsed as `R-R`.
- Plover JSON dictionaries: outlines are normalized on load, reading Plover's digits, so `12K` is stored as `#STK`.
  Every outline of Plover's `main.json` parses to the same keys as in Plover.
- Disabled dictionaries: `{ path = "main.json", enabled = false }` in a profile keeps a dictionary loaded but out of
  lookups, suggestions and the longest outline, as an unchecked dictionary in Plover. The TUI (`d`) and the GUI switch
  dictionaries on and off and save it to the profile.
- Deleted entries: `{plover:deleted}`, in any case, makes its outline translate to nothing and hides the entries of
  later dictionaries, in lookups and suggestions alike, as in Plover.
- Translation: the longest outline over recent strokes wins and replaces earlier translations, as in Plover.
- Suffix keys `-Z -D -S -G` are folded off a stroke that has no translation of its own, joining the outputs with
  a space.
- Macros: `=repeat_last_stroke`, `=retro_toggle_asterisk`, `=retro_delete_space` and `=retro_insert_space`,
  also under their `retrospective_` names. An unknown `=name` translates to nothing; Plover raises an error.
- Prefix strokes: outlines starting with `/`, as in `/S`, match only when the previous translation finished its word.
- Macros and prefix strokes match Plover's translator and formatter on random dictionaries and strokes.
- Undo: `*` takes back the last translation unless a dictionary maps it, and so does an `=undo` entry. It goes on
  past translations that wrote nothing, as in Plover.
- Undo history of 100 strokes, Plover's default.
- Formatting: dictionary text with attach `{^}`, glue `{&}`, carry capitalization `{~|}`, punctuation `{.}` `{,}`,
  cases `{-|}` `{>}` `{<}` and their retro forms, `{$}`, `{MODE:…}`, `{*(…)}`, `{#…}`, `{PLOVER:…}`, the generic
  `{:name:arg}` form and escaped braces. The edits it makes match Plover's formatter on random dictionaries and strokes.
- Conditionals: `{=pattern/then/else}` writes `then` when the text after it matches the pattern from its start, else
  `else`, and changes its choice when the next text arrives or is undone, as in Plover. Patterns use the syntax of the
  `regex` crate, which lacks lookarounds and backreferences; such a pattern never matches, where Plover would accept it.
- Typing into the focused application, with key combinations `{#…}` in Plover's key names. `{PLOVER:resume}`,
  `{PLOVER:suspend}` and `{PLOVER:toggle}` switch typing on and off, as do the TUI and the GUI; the switch is not saved.
  `{PLOVER:quit}` quits, even while typing is off. Other engine commands are skipped.
- Reloading: `{PLOVER:reload_dictionaries}` reads the dictionaries of the profile again, keeping the translations
  that undo can erase. `{PLOVER:reload_config}` reads the configuration file again and applies the profile, and keeps
  the translations unless the profile switched systems; a file that fails to load leaves everything as it was.
  `{PLOVER:reconnect_machine}` reloads the dictionaries and reconnects to the device. The CLI, the TUI and the GUI all
  take them. As in Plover, `reload_config` loads a system again only when the profile names another one.
- Lookup and adding translations: `{PLOVER:lookup}` and `{PLOVER:add_translation}` open windows in the TUI and the GUI.
  As in Plover, strokes write into the focused field with a fresh translation state, the outline field writes steno
  joined by `/` with only undo and command entries translating, lookup lists Plover's suggestions, and new entries
  go to the first enabled dictionary file of the profile, at once, as Plover picks one by default. The file keeps its order and takes Plover's format. Plover
  fills the fields with the last stroke or word; qlover opens them empty.
- Orthography: suffixes such as `{^ing}` join the previous word by the rules of the system, as in `cat` to
  `catting`. The English rules live in its `system.toml`. With Plover's `american_english_words.txt` in the
  configuration directory, candidates and the `able`/`ible` aliases are checked against it as in Plover; without it,
  the first rule that matches wins. Both match Plover's `add_suffix`.
- Paper tape: the TUI (`t`) and the GUI show strokes as Plover's paper tape, each key in its column under the keys
  of the system, or in steno notation as Plover's raw style. Plover sizes the columns by the display width of the
  keys; qlover gives each key one column.
- Double-tap repeat: `double_tap_repeat`, `repeat_delay_ms` and `repeat_interval_ms` in a profile, as Plover HID's
  machine options. A chord stroked, then pressed again and held past the delay, repeats at each interval, and chords
  and repeats match Plover's machine loop on random key reports in both chord modes. One difference: in all-keys-up
  mode Plover strokes a repeated chord once more when it is released, against its own comment; qlover does not.
- Output settings: `space_placement = "before"` or `"after"`, `start_capitalized` and `start_attached` in a profile,
  as Plover's output settings.
- Numbers: the builtin dictionary `builtin:numbers` translates each stroke of `#` with digit keys to its digits, as
  Plover writes an untranslated number stroke. A profile lists it among its dictionaries, or leaves it out.

## Dropped

| Feature | Plover | Reason |
|---------|--------|--------|
| Machine keymaps other than Plover HID | Gemini PR, Keyboard, Passport, Stentura, TX Bolt, Treal | qlover reads Plover HID only. |
| Digit rendering | `#S` rendered as `1` | Numbers belong in dictionaries, not in the system. Digits are only read when loading Plover dictionaries. |
| Feral number key | `#` anywhere in a stroke, as in `ST#`, from RTF/CRE | Only parse-time leniency for imported dictionaries. Where the number key sits on a machine is a keymap matter. |
| Legacy macro aliases | `{*}`, `{*!}`, `{*?}`, `{*+}` | None of Plover's dictionaries use them. The `=name` forms remain. |
| RTF/CRE dictionaries | Reads and writes `.rtf` dictionaries of CAT software | qlover reads Plover JSON dictionaries only. |
| Undo with no history | Deletes the previous word with `Ctrl-BackSpace` or `Alt-BackSpace` | Undo does nothing when there is nothing to take back. |

## Not yet

Plover features that qlover lacks but does not drop:

- Dictionaries: Plover's `main.json`, `commands.json` and word list are not bundled, since they are under the GPL and
  qlover has no license yet. There is no dictionary editor and no way to add or remove dictionaries while running.
- Engine commands: `{PLOVER:focus}`, `{PLOVER:configure}`, `{PLOVER:suggestions}` and `{PLOVER:set_config:…}`, and
  `plover_send_command`.
- Settings: undo levels (fixed at 100), the delay between key presses, the keyboard layout of the output.
- Tools: the live suggestions window, stroke and translation logs, saving the paper tape, add-translation fields that
  start with the last stroke or word, and a choice of dictionary when adding an entry.
- Application: a settings window, a tray icon, starting minimized, the on-screen stroke display, the light or dark
  appearance and translated messages.
- Plugins: Python dictionaries, metas, macros, commands, extensions and the plugin manager, which wait for the choice of
  a scripting runtime.
