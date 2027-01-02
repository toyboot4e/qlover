# UI

Rules that the window of the GUI follows. A new control follows them too, or this page says why not. The colors and shapes are in [`theme.rs`](../../qlover-gui/src/theme.rs), and the drawing is in [`view/`](../../qlover-gui/src/view/), a file for each part of the window, with what they share in [`widgets/`](../../qlover-gui/src/view/widgets/).

Names in parentheses are the helpers that apply a rule, or the tests in [`test.rs`](../../qlover-gui/src/app/test.rs) that check it. A rule without a test needs a look at `just screenshots`.

## Languages

- Text is in the Fluent files of [`i18n/`](../../qlover-gui/i18n/), a folder for each language, and shows by `fl!`. Errors, and what the library tells of a dictionary or a change of an entry, are in English alone. ast-grep finds text in the code of the window (`no-hardcoded-text`), and every language has every message. (`every_language_has_the_messages_of_english`)
- A message is a whole sentence or label, as the order of words differs by language.
- A new language is a folder in `i18n/` and a value of `Language` in [`app.rs`](../../qlover/src/config/app.rs).

## Invariants

These hold in every window from 420 points wide, whatever the names, files and devices are.

- **Nothing moves by itself.** Strokes, devices and errors do not move what the user aims at. What changes its width at any time, such as the connection, fills the space that the rest leaves. (`controls_stay_where_they_are`)
- **The list of the keyboards previews them.** The one under the pointer or with the focus shows in the place of the current one. Nothing below moves. (`the_list_of_keyboards_previews_them`)
- **Nothing leaves the window.** A list that drops down is as wide as what is selected, and cuts it where there is no room. (`a_long_dictionary_stays_in_the_window_of_a_translation`)
- **The user picks the layout.** The keyboard is above the tabs, or beside them if the user picks columns, in the settings or by the button in the bar. The layout can follow the shape of the window as well, which an “A” on the button tells. Columns that the user picks always stay, so the window widens for them and does not get narrower (`the_window_is_wide_enough_for_columns`), and the shape of a narrow window gives rows. Its bar has the button if the name of the profile leaves room. The choices have the symbols of the button. The tabs are as high whichever is open, so that the window does not scroll by itself. (`the_layout_follows_the_shape_of_the_window_or_the_setting`, `the_tabs_are_as_high_whichever_is_open`, `a_button_of_the_bar_picks_the_layout`)
- **The bar and the tabs stay on one line.** The names of the devices take the room that is left and end in “…”, and only become a dot without room for two letters. (`the_bar_cuts_the_names_of_the_devices`) The names of tabs share the space that is left, so that they are easy to click. The bar is the same while the settings are open, whose pages are tabs in their card. (`the_bar_stays_on_one_line`, `the_tabs_fit_on_one_line`)
- **Text that is cut can be read.** A path, an outline or an entry stays on one line and scrolls sideways (`LongText`). Anything else that is cut shows in full under the pointer. (`long_texts_scroll_sideways`)
- **Nothing is lost by one click.** What removes data can be undone, or asks first. See [Undo and confirmation](#undo-and-confirmation).
- **Every control has a name in words**, also if it shows only a symbol. (`every_control_has_a_name`)

## Undo and confirmation

- What can be undone does not ask. This holds for the list of the dictionaries and for their entries.
- What cannot be undone asks in a dialog that says so (`confirm`): removing a profile, resetting a keymap, and replacing or uninstalling a plugin.
- A click anywhere on the row of a dictionary turns it on or off, as its checkbox does, unless it drags the row or closes a menu. (`a_click_on_a_dictionary_turns_it_on_or_off`) It does not select the row: only the keys, a drag or the menu do. The row lights up under the pointer, also on its buttons, which do not select or drag it, and the window of its entries does not leave it selected. (`the_selected_dictionary_follows_the_keys`, `the_buttons_of_a_dictionary_do_not_grab_its_row`)
- A name changes in its place, by a button, F2 or the menu, and that of a profile also by a double click. (`a_profile_is_renamed_in_its_place`, `a_dictionary_is_renamed_in_its_row`) A name that a profile cannot have has a `bad` outline with the reason below it, and enter does nothing until it changes. (`a_profile_name_that_is_not_saved_tells_why`)
- A new profile is not in use until the user picks it. A copy is, at once. (`a_new_profile_needs_a_name`, `a_profile_is_copied_then_removed_once_confirmed`)
- The changes of the dictionaries and of their entries share one history, and the last change is undone first. (`entries_and_dictionaries_are_undone_in_order`)
- Whether Qlover starts at login is up to the system, so the entry there is the setting, and not one in the configuration, which other computers may share. (`starting_at_login_is_a_setting`)
- A shortcut is never the only way. Undo and Redo are buttons wherever such a change is made, and tell under the pointer what they would change (`draw_undo_buttons`). Away from the list of the dictionaries, the last edit stands beside them, as nothing else there tells what they are about (`last_edit`).
- The history forgets the entries once the session is read again, as by another profile. (`reading_the_configuration_again_forgets_the_changes_of_entries`)

## Layout

- A card starts with a heading (`draw_heading`) or with tabs (`draw_tab_row`). Both are equally high and have a line below from edge to edge, so that they line up in cards and columns side by side. A page below tabs has no heading that repeats its tab.
- A section inside a card has a smaller heading (`draw_section`), and so has each group of settings (`draw_group`). A plain label is only for a control beside it.
- What applies to several settings is beside the heading above them, such as the devices that they are for, not a note below. (`settings_tell_which_devices_they_are_for`)
- What is in a card starts at its margin. Only what belongs to the row or heading above is indented: a device below its kind, and radio buttons below the name of their setting.
- Buttons, text fields and lists that drop down are 28 points high (`ROW`).
- What has a short name is larger than its text, to be easy to click. All that is in the bar is 36 points high (`BAR_ROW`) and can be clicked from the top of the bar to its bottom (`fill_bar`). (`the_controls_of_the_bar_fill_it`) The steno keys to pick from are about as large as the keys of the keymap. (`the_steno_keys_to_pick_are_as_large_as_those_of_the_keymap`)
- The buttons of a row are at its right, in the same order in each row.
- A text field has its buttons at the right, and enter does what the button that takes the text does (`draw_field_row`).
- A window or dialog has a heading with a cross, and closes by the cross, the button to cancel, escape or a click beside it (`draw_window_heading`). A new translation stays open beside a click once the user typed something. (`a_click_beside_a_window_closes_it`)
- The card of the settings hangs from their button, which looks like a tab of it while they are open. It fills the window. It shows at once, as does what was there when it closes, as a fade would flash. (`the_settings_hang_from_their_button`, `the_settings_open_and_close_at_once`, `the_settings_fill_the_window`)
- What the user changes while stroking is outside the settings: the devices in the bar, and the dictionaries in a tab that names the profile. What belongs to the whole application, as the plugins, is only in the settings.
- A list is in one place. Where else it belongs, a line sums it up with a button that leads to it, as the dictionaries in the settings of a profile. (`the_settings_of_a_profile_lead_to_its_dictionaries`)
- The controls below the list of the lookup and of the dictionaries stay at the end of what shows of their tab while the window scrolls. The list above them gets shorter, down to one row. (`the_controls_below_the_lists_stay_in_sight`)
- The name of what the user picked elsewhere has the `accent` color in a heading, as that of the profile above its dictionaries, so that it does not read as a part of the sentence (`with_picked_name`).
- The list of the profiles in the settings always notes the default one, in a `weak` color, as the note is no part of the name. (`the_default_profile_is_told_from_the_others`)
- The profiles and their settings scroll by themselves if they are beside each other, below the names of the sections. (`each_column_of_the_settings_scrolls_by_itself`)
- The settings close by their button and by escape, once nothing is over them. (`escape_closes_the_settings_after_what_is_over_them`)
- What shows over the bottom of the window, as a missing permission or a new version, has the outline, corners and margin of one notice (`NOTICE_MARGIN`), and the rows of a popup are as close as those of the settings (`POPUP_MARGIN`, `DENSE_GAP`).
- Tabs are not directly below other tabs. What only picks what to look at, as the protocol and the system of a keymap, is a list that drops down above it, beside its name: radio buttons and checkboxes change settings.
- The button that acts is the last one at the right, after the one that cancels or goes back (`draw_answers`). In a confirmation, it is red. (`dialogs_have_the_button_that_acts_last`)

## Controls

- The row of a checkbox, a radio button or a profile that has it alone can be clicked anywhere, and lights up under the pointer (`check_row`, `choice_row`). So can that of an optional source of a plugin, and of the title that opens their list (`collapsing_row`). It is as high as a button. (`the_whole_row_of_a_checkbox_is_clickable`, `the_whole_row_of_a_profile_is_clickable`)
- A click in the row of a number starts to type it (`light_row`). (`the_whole_row_of_a_number_is_clickable`)
- What can be clicked looks so: a button has a frame, also in a popup, where egui leaves it out (`show_frames`). Tabs, links, lists that drop down and their items have none. Neither does what is in the bar, which has a soft color behind it while it is open or under the pointer (`soft`).
- A link has the color of links and is underlined before the pointer is on it (`draw_link`). (`links_look_like_links`)
- One of a few choices is picked by radio buttons, each in its own row (`choice_row`), where the settings mark the default, and one of many from a list that drops down (`drop_down`). It has no frame, wherever it is: what is selected and an arrow, with a soft color behind it under the pointer, as in the bar (`soft_control`). Its items are rows as high as a button without gaps between them, and one that stands with its name in a row opens by a click anywhere in the row (`drop_down_row`). A list opens on its current item, and typing finds others. (`the_whole_row_of_an_item_is_clickable`, `a_list_opens_on_its_current_item`, `an_item_of_a_list_is_found_by_typing`)
- Among the steno keys to pick for a key, the default has the `waiting` color behind it until it is picked, as a note would push the others out of their columns. Its name for screen readers has the note. (`a_click_on_a_key_changes_what_it_presses`)
- A disabled button tells why under the pointer (`on_disabled_hover_text`), unless its label does, as "Installing…".
- What cannot be changed says so where it is listed, before the user tries: a read-only dictionary has a lock next to its name. (`read_only_dictionaries_are_marked`)
- A dictionary or system that could not be read says so wherever its name shows as the one in use, with the reason under the pointer, and not only in the log. (`dictionaries_that_cannot_be_read_are_marked`, `a_system_that_cannot_be_read_is_marked`)
- The row of a dictionary counts the entries that do not fit the keys of the system, with one of them under the pointer. It is only `bad` if none fits, as a few are common. (`skipped_entries_are_counted`) Those that the keyboard layout lacks keys for are counted too.
- A symbol replaces a label only where space is short, as the gear of the settings does in a narrow bar. It then tells what it does under the pointer, and has a name for screen readers (`set_label`).
- A text field without a label beside it shows its name under the pointer, as its hint goes away once the user types.

## Colors

One color means one thing. All are in `Palette`, in dark and light.

| Color     | Meaning                                                                                           |
|-----------|---------------------------------------------------------------------------------------------------|
| `accent`  | What is open, selected or pressed; headings                                                       |
| `focus`   | Outline of what has the keyboard focus                                                            |
| `hover`   | What the pointer is on                                                                            |
| `good`    | What works                                                                                        |
| `waiting` | What waits, such as a device that is not plugged in, and the default among the steno keys to pick |
| `bad`     | What failed, and the button that loses data                                                       |
| `weak`    | Hints, notes, paths and what is off                                                               |

A state has the same color wherever it shows. The dot of a device and that of the bar both get theirs from `Health` (`health_color`). A device that made no stroke yet is `good`, as it is read.

## Text

- A label, hint, note or error starts with a capital letter. Text that the TUI shares is in lower case, and the GUI changes its first letter (`capitalized`).
- Names stay as they are: profiles, systems, files, keyboard layouts and keys. So does the log in the Messages tab, which the TUI shares.
- "…" at the end of a button means that it asks for more before it acts, by a dialog or a field. "Add translation…" has it, and "Undo" does not. "Installing…" and "Reading…" tell that something is under way instead.
- A number agrees with what it counts: "1 stroke", "2 strokes" (`counted`).
- The same action has the same label everywhere, such as "Open folder" beside a path. Without a path, the label names the folder, as in "Open dictionary folder".
- The application is Qlover, and its command is `qlover`.

## Known exceptions

- How sending feedback ended shows below its button and scrolls into view, as it would otherwise be out of sight in most windows. (`the_result_scrolls_into_view`)
- "Install" has no "…", though it asks if the plugin is there already.
- A new version shows over the bottom of the window, as a missing permission does, and not in a dialog, so that it interrupts nobody who strokes. Its button acts at once, as it names all that it does. It stays until the user puts it off. (`the_notice_stays_in_the_window`, `a_version_is_installed_once_the_user_asks`)
- While files from another application are over the window, all of it tells what dropping them does (`show_drop_target`). (`files_dragged_from_another_application_become_dictionaries`)
- While files are read, a line runs along the top edge of the window over whatever is open (`show_loading`). Nothing else changes its look, as the window can still be used: another profile takes the place of the one being read, and a change waits for the profile that shows (`when_in_use`). Only the rows of the dictionaries, the entries and Undo are disabled, as they are about to be others. (`reading_files_shows_everywhere`, `the_window_can_be_used_while_a_profile_is_read`)
- A path shows `~` for the home directory, and the file of a plugin shows from the name of the plugin on (`shorten_home`, `file_hint`).
- A lock marks what is read-only wherever its name shows (`draw_lock`). (`the_lookup_marks_read_only_entries`)
- The lookup, the suggestions and the window of entries have a solid scroll bar beside their rows. Elsewhere, it floats over the contents.
