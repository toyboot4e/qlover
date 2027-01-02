# Plover compatibility

What Qlover keeps from Plover's English system (`plover/system/english_stenotype.py`, `plover_stroke`,
`plover/translation.py` and `plover/formatting.py`), and what it drops.

## Kept

### Engine and formatting

- The 23 keys `#STKPWHRAO*EUFRPBLGTSDZ` in steno order, with `A- O- * -E -U` as the implicit hyphen keys.
- Stroke notation: parsing and canonical rendering match `plover_stroke` for strokes without digits, as in `RR`
  parsed as `R-R`.
- Translation: the longest outline over recent strokes wins and replaces earlier translations, as in Plover.
- Suffix keys `-Z -D -S -G` are folded off a stroke that has no translation of its own, joining the outputs with
  a space.
- Macros: `=repeat_last_stroke`, `=retro_toggle_asterisk`, `=retro_delete_space` and `=retro_insert_space`,
  also under their `retrospective_` names and the older `{*}`, `{*!}`, `{*?}` and `{*+}`. An unknown `=name` translates to nothing; Plover raises an error.
- Prefix strokes: outlines starting with `/`, as in `/S`, match only when the previous translation finished its word.
- Macros and prefix strokes match Plover's translator and formatter on random dictionaries and strokes.
- Undo: `*` takes back the last translation unless a dictionary maps it, and so does an `=undo` entry. It goes on
  past translations that wrote nothing, as in Plover.
- Undo history of 100 strokes, Plover's default, or `undo_levels`. `key_delay_ms` waits after each key, as Plover's time
  between key presses does.
- Formatting: dictionary text with attach `{^}`, glue `{&}`, carry capitalization `{~|}`, punctuation `{.}` `{,}`,
  cases `{-|}` `{>}` `{<}` and their retro forms, `{$}`, `{MODE:…}`, `{*(…)}`, `{#…}`, `{PLOVER:…}`, the generic
  `{:name:arg}` form and escaped braces. The edits it makes match Plover's formatter on random dictionaries and strokes.
- Conditionals: `{=pattern/then/else}` writes `then` when the text after it matches the pattern from its start, else
  `else`, and changes its choice when the next text arrives or is undone, as in Plover. Patterns use the syntax of the
  `regex` crate, which lacks lookarounds and backreferences; such a pattern never matches, where Plover would accept it.
  A backslash that escapes neither `/` nor `\` is plain text, so `\w` works in a pattern, where Plover splits the
  argument at it.
- Typing into the focused application, with key combinations `{#…}` in Plover's key names, which are those of X11
  keysyms. [platforms.md](platforms.md#keys-without-characters) lists the keys that type no character.
- Output settings: `space_placement = "before"` or `"after"`, `start_capitalized` and `start_attached` in a profile,
  as Plover's output settings.

### Dictionaries and orthography

- Plover JSON dictionaries: outlines are normalized on load, reading Plover's digits, so `12K` is stored as `#STK`.
  Every outline of Plover's `main.json` parses to the same keys as in Plover.
- Disabled dictionaries: `{ path = "main.json", enabled = false }` in a profile keeps a dictionary loaded but out of
  lookups, suggestions and the longest outline, as an unchecked dictionary in Plover. The TUI (`d`) and the GUI switch
  dictionaries on and off and save it to the profile.
- Deleted entries: `{plover:deleted}`, in any case, makes its outline translate to nothing and hides the entries of
  later dictionaries, in lookups and suggestions alike, as in Plover.
- Orthography: suffixes such as `{^ing}` join the previous word by the rules of the system, as in `cat` to
  `catting`. The English rules live in its `system.toml`. With Plover's `american_english_words.txt` in the
  configuration directory, candidates and the `able`/`ible` aliases are checked against it as in Plover; without it,
  the first rule that matches wins. Both match Plover's `add_suffix` with the same rules.
- Numbers: the builtin dictionary `builtin:numbers` translates each stroke of `#` with digit keys to its digits, as
  Plover writes an untranslated number stroke. A profile lists it among its dictionaries, or leaves it out.
- Plover's `main.json` and `commands.json` are in the English system of [qlover-defaults](https://github.com/toyboot4e/qlover-defaults).
- Plugins that Lapwing needs: `=repeat_last_translation:<n>` of `plover-last-translation`, `{:stitch:…}` and
  `{:stitch_last_word:…}` of `plover-stitching`, and `.modal` dictionaries of `plover-modal-dictionary`.

### Commands and configuration

- `{PLOVER:resume}`, `{PLOVER:suspend}` and `{PLOVER:toggle}` switch typing on and off, as do the TUI and the GUI, which remember it for the next run.
  `{PLOVER:quit}` quits, even while typing is off. Other engine commands are skipped.
- Reloading: `{PLOVER:reload_dictionaries}` reads the dictionaries of the profile again, keeping the translations
  that undo can erase. `{PLOVER:reload_config}` reads the configuration file again and applies the profile, and keeps
  the translations unless the profile switched systems; a file that fails to load leaves everything as it was.
  `{PLOVER:reconnect_machine}` reloads the dictionaries and reconnects to the device. The TUI, the GUI and
  `qlover headless` take them. As in Plover, `reload_config` loads a system again only when the profile names another
  one.
- `{PLOVER:suggestions}` shows the suggestions, `{PLOVER:configure}` opens the settings of the profile, and `{PLOVER:focus}` brings the
  GUI to the front.
- `{PLOVER:set_config:…}` changes settings of the profile, all of them or none if one is not valid. It takes the names
  of the configuration file, and Plover's `space_placement`, `time_between_key_presses`, `enable_stroke_logging`,
  `enable_translation_logging`, `machine_type` and `system_name` with their values. Other options of Plover are errors.
  The `machine_type` `Keyboard` turns the keyboard on, and that of any other machine of Qlover turns it off. Neither
  turns other machines on or off.
- `qlover send-command <command>` runs an engine command in the running Qlover, as `plover_send_command` does. Plover
  runs once per user; Qlover listens once per configuration directory.
- Plugins, which bring systems and dictionaries, can be installed, updated and uninstalled in the TUI (`u`) and the GUI,
  which offer a new user the first one.
- Profiles, which Plover lacks, can be switched, added, copied, renamed, moved and removed in the TUI (`p`) and the
  GUI, which also list the devices.

### Interface

- Lookup and adding translations: `{PLOVER:lookup}` and `{PLOVER:add_translation}` open windows in the TUI and the GUI,
  except that lookup is a tab in the GUI, which takes the focus and lists entries as the dictionary editor below. Unlike
  in Plover, lookup also has a field for an outline, which finds its text.
  As in Plover, strokes write into the focused field with a fresh translation state, the outline field writes steno
  joined by `/` with only undo and command entries translating, lookup in the TUI lists Plover's suggestions, and new entries
  go at once to the first enabled dictionary file, or to another one that the user picks. The file keeps its order and
  takes Plover's format. The fields start with the last stroke or word.
- Dictionary editor: the TUI (`f`) and the GUI (the tab of the lookup) list the entries of all dictionaries whose
  outline and text start with what the user types, whole matches first and then in steno order, and change and remove
  those of JSON files. Both undo and redo changes, in the TUI with `ctrl+z` and `ctrl+y`. Unlike Plover, the start of a text matches in any case, and each
  change is saved at once.
- Suggestions: the TUI and the GUI list the outlines of the last words after each stroke, as Plover's suggestions window
  does. The words match Plover's on random dictionaries and strokes.
- Dictionaries can be enabled, added at any place, created, renamed, removed and moved in the TUI and the GUI, which save
  them to the profile, tell which ones could not be read or have entries that do not fit the system, and list the
  entries of each.
- Paper tape: the TUI (`t`) and the GUI show strokes as Plover's paper tape, each key in its column under the keys
  of the system, or in steno notation as Plover's raw style. Plover sizes the columns by the display width of the
  keys; Qlover gives each key one column.
- Saving the paper tape: the TUI (`w`) and the GUI write the strokes shown to `paper-tapes/steno-notes-<time>.txt` next to the
  configuration file, where Plover asks for a file.
- Stroke log: `log_strokes` and `log_translations` in a profile append to `log_file`, `strokes.log` by default, in
  Plover's format and with its limits of 10 MB a file and nine full files. Strokes with the number key are written without digits.
- Application: `start_minimized` in the table `app`, for the GUI, and a tray icon. On Linux, the desktop needs
  a host for `StatusNotifierItem`, which GNOME has as an extension, and closing the window on Wayland quits.

### Machines and keymaps

- Double-tap repeat: `double_tap_repeat`, `repeat_delay_ms` and `repeat_interval_ms` in a profile, as Plover HID's
  machine options. A chord stroked, then pressed again and held past the delay, repeats at each interval, and chords
  and repeats match Plover's machine loop on random key reports in both chord modes. One difference: in all-keys-up
  mode Plover strokes a repeated chord once more when it is released, against its own comment; Qlover does not. The
  keyboard repeats too, and the devices at serial ports do not.
- Machines: Plover HID, one of Gemini PR, TX Bolt, Passport, ProCAT and Stentura, and the keyboard, all at once, where
  Plover has one machine at a time. The keys and the keymaps match Plover's; all go through the Plover HID keymap of the
  system. A malformed Passport packet is dropped, where it stops Plover's machine. A Stentura writer that does not
  answer is asked again until it does, where Plover gives up, and its strokes arrive without waiting for the next
  answer. ProCAT has a keymap of its own, where Plover has that of TX Bolt. The keyboard is captured only as long as
  typing is on, and keys held with a modifier pass. `chord_mode = "arpeggiate"` strokes the keys pressed one after
  another once the space bar follows.
- Keymap: the table `keymap` changes which device keys press a steno key, for each system and machine as in Plover, and
  so do the TUI (`k`) and the GUI.

## Added

- `{:erase:<n>}` erases the last characters and attaches the next text, for the programs of systems. Undo restores them.
- `{@name}` does an action: keys that a plugin has for each platform, or keys or a program of the configuration. See
  [plugins.md](plugins.md#actions) and [config.md](config.md#actions).
- Key names of the keys that Windows and macOS have, such as `Henkan_Mode`, `KP_Add` and `F24`, where Plover has only
  some of them there.

## Dropped

| Feature              | Plover                                                             | Reason                                                                                                         |
|----------------------|--------------------------------------------------------------------|----------------------------------------------------------------------------------------------------------------|
| Treal                | A keymap for the machine of a plugin                               | Plover itself does not read the device.                                                                        |
| Serial parameters    | Parity, stop bits, flow control and so on of a port                | Each has Plover's default. Only the speed can change, in the settings or by `baud_rate` in a profile.          |
| Digit rendering      | `#S` rendered as `1`                                               | Numbers belong in dictionaries, not in the system. Digits are only read when loading Plover dictionaries.      |
| Feral number key     | `#` anywhere in a stroke, as in `ST#`, from RTF/CRE                | Only parse-time leniency for imported dictionaries. Where the number key sits on a machine is a keymap matter. |
| RTF/CRE dictionaries | Reads and writes `.rtf` dictionaries of CAT software               | Qlover reads Plover JSON dictionaries only.                                                                    |
| Other key names      | Every X11 keysym on Linux, as `dead_acute` or `XF86Calculator`     | Each key name works on every platform, or is skipped and told. A character is written as itself.               |
| Undo with no history | Deletes the previous word with `Ctrl-BackSpace` or `Alt-BackSpace` | Undo does nothing when there is nothing to take back.                                                          |

## Not yet

Plover features that Qlover lacks but does not drop:

- Dictionaries: Plover's word list is not built in.
- Application: errors, the TUI and the command line in other languages than English. The GUI is in English and Japanese.
- Plugins: metas, macros, commands and extensions. [Programs](systems.md#programs) of systems cover a part of these. Qlover
  does not run Python, so Python dictionaries have to be converted.
