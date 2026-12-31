//! Lookup of entries, and the windows that edit and list them.

use eframe::egui::{self, Align, Align2, Id, Layout, RichText, ScrollArea, TextEdit, Ui, vec2};
use qlover::{
    EntryField,
    config::DictionarySource,
    model::entries::{EntryFilter, FoundEntry},
    session::EntryError,
};

use super::{
    dictionaries::{LOCK_WIDTH, WHILE_READING, draw_lock, draw_undo_buttons, file_hint, last_edit},
    height_left,
    widgets::{
        LongText, ROW, ROW_GAP, SUGGESTION_TEXT, capitalized, card_title, counted, draw_answers,
        draw_items, draw_window_heading, drop_down, entered, field_margin, fixed_area, focus_field,
        framed_field, palette, set_label,
    },
};
use crate::app::{App, EditedEntry, LogTab, Window};

/// Height of the entries of a dictionary, if there are enough to scroll.
///
/// The window would otherwise keep the height that it had before they came.
const VIEW_HEIGHT: f32 = 400.0;

/// Widest list of the dictionaries in the heading of that window.
const VIEWED_WIDTH: f32 = 320.0;

/// Part of the width of a row in the lookup that the name of the dictionary takes at most.
const ENTRY_SOURCE: f32 = 0.25;

/// Height that a window of entries needs around its list: the title, the filter and the line below.
const AROUND_ENTRIES: f32 = 190.0;

/// Draws the fields of a text and an outline with the entries that start with them, or the entry
/// being changed, down to a height of the window. Returns the field with the focus.
pub(super) fn draw_lookup(app: &mut App, ui: &mut Ui, bottom: f32) -> Option<EntryField> {
    if app.edited.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.stop_editing();
    }
    if let Some(edited) = app.edited.take() {
        ui.set_min_height(height_left(ui, bottom));
        return draw_edited_entry(app, ui, edited);
    }
    let mut filter = std::mem::take(&mut app.lookup);
    let takes_focus = std::mem::take(&mut app.focus_lookup);
    let (changed, focus) = draw_filter(ui, &mut filter, takes_focus);
    app.lookup = filter;
    if changed {
        app.find_entries();
    }
    let (found, count) = &app.found_entries;
    ui.weak(if app.lookup.is_blank() {
        "Type how a text or an outline starts".to_owned()
    } else if app.session.dictionaries().is_empty() {
        "This profile has no dictionaries to look in".to_owned()
    } else if found.len() < *count {
        format!("First {} of {count} entries", found.len())
    } else {
        counted(*count, "entr", "y", "ies")
    });
    draw_entry_error(app, ui);
    let below = ROW + ui.spacing().item_spacing.y;
    let height = height_left(ui, bottom) - below;
    let mut child = fixed_area(ui, height);
    child.spacing_mut().interact_size.y = ROW;
    child.spacing_mut().item_spacing.y = ROW_GAP;
    child.shrink_clip_rect(child.max_rect());
    child.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    ScrollArea::vertical()
        .id_salt(LogTab::Lookup)
        .auto_shrink(false)
        .show(&mut child, |ui| draw_found_entries(app, ui));
    ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            draw_undo_buttons(app, ui, true);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let edit = last_edit(app);
                ui.add(egui::Label::new(RichText::new(edit).weak()).truncate());
            });
        });
    });
    focus
}

/// Draws why the last change of an entry failed, if it did.
fn draw_entry_error(app: &App, ui: &mut Ui) {
    if let Some(error) = &app.entry_error {
        ui.colored_label(palette(ui).bad, capitalized(error));
    }
}

/// Draws a text field of a window with its label.
fn field(ui: &mut Ui, label: &str, text: &mut String) -> egui::Response {
    let name = ui.label(label);
    let (margin, width) = (field_margin(ui), ui.available_width());
    let id = format!("{label} in {:?}", ui.layer_id());
    framed_field(ui, &id, TextEdit::singleline(text), margin, width).labelled_by(name.id)
}

/// Draws the fields of a text and an outline, one of which may take the focus, with what they map
/// to. Returns whether enter was pressed in one, and which one has the focus.
fn draw_entry_fields(
    app: &mut App,
    ui: &mut Ui,
    outline: &mut String,
    text: &mut String,
    takes_focus: bool,
) -> (bool, Option<EntryField>) {
    // While a window is open over an entry being changed, the engine describes that of the window.
    let (outline_info, text_info) = match app.window {
        Some(_) => ("", ""),
        None => (&*app.entry_info.0, &*app.entry_info.1),
    };
    let text_field = field(ui, "Text", text);
    ui.weak(text_info);
    let outline_field = field(ui, "Outline", outline);
    ui.weak(outline_info);
    if takes_focus {
        // The one filled in from the last stroke or word leaves the other to type.
        if outline.is_empty() && !text.is_empty() {
            focus_field(ui, &outline_field, outline);
        } else {
            focus_field(ui, &text_field, text);
        }
    }
    if outline_field.changed() || text_field.changed() {
        app.describe_entry(outline, text);
    }
    let enter = entered(ui, &outline_field) || entered(ui, &text_field);
    (enter, focused(&outline_field, &text_field))
}

/// Returns which of the fields of an outline and a text has the keyboard focus.
fn focused(outline: &egui::Response, text: &egui::Response) -> Option<EntryField> {
    if outline.has_focus() {
        Some(EntryField::Outline)
    } else {
        text.has_focus().then_some(EntryField::Text)
    }
}

/// Draws the entry being changed, and returns the field with the focus.
fn draw_edited_entry(app: &mut App, ui: &mut Ui, mut edited: EditedEntry) -> Option<EntryField> {
    let takes_focus = std::mem::take(&mut app.focus_lookup);
    let EditedEntry {
        entry,
        outline,
        text,
    } = &mut edited;
    let (enter, focus) = draw_entry_fields(app, ui, outline, text, takes_focus);
    let loads = app.loading().is_some();
    let source = &app.session.dictionaries()[entry.dictionary].source;
    ui.weak(format!("In {}", app.session.short_name(source)));
    let (saves, back) = draw_answers(ui, "Back", |ui| {
        ui.add_enabled(!loads, egui::Button::new("Save"))
            .on_disabled_hover_text(WHILE_READING)
            .clicked()
    });
    let done = ((saves || (enter && !loads)) && app.replace_entry(&edited)) || back;
    draw_entry_error(app, ui);
    if done {
        app.stop_editing();
    } else {
        app.edited = Some(edited);
    }
    focus
}

/// Draws the fields of a filter, the first of which may take the focus. Returns whether the filter
/// changed and the field with the focus.
fn draw_filter(
    ui: &mut Ui,
    filter: &mut EntryFilter,
    takes_focus: bool,
) -> (bool, Option<EntryField>) {
    ui.columns(2, |columns| {
        let text = field(&mut columns[0], "Text starts with", &mut filter.text);
        if takes_focus {
            focus_field(&columns[0], &text, &filter.text);
            text.scroll_to_me(None);
        }
        let outline = field(&mut columns[1], "Outline starts with", &mut filter.outline);
        let changed = outline.changed() || text.changed();
        (changed, focused(&outline, &text))
    })
}

/// Draws the text and the outline of an entry.
fn draw_entry_texts(ui: &mut Ui, entry: &FoundEntry) {
    let id = (ui.layer_id(), entry);
    LongText {
        width: ui.available_width() * SUGGESTION_TEXT,
        ..LongText::new(ui, ("text", id), &entry.text)
    }
    .show(ui);
    let outline = RichText::new(entry.outline.to_string()).monospace();
    let outline = outline.color(palette(ui).accent);
    LongText::new(ui, ("outline", id), outline).show(ui);
}

/// Returns the height of a list of entries, up to a limit, with which its window fits the screen.
fn entry_list_height(ui: &Ui, limit: f32) -> f32 {
    let screen = ui.ctx().content_rect().height();
    (screen - AROUND_ENTRIES).clamp(0.0, limit)
}

/// Draws the heading of the window of entries, with the list of the dictionaries to go to another
/// one. Returns the one that the user picks.
fn draw_viewed_list(
    app: &App,
    ui: &mut Ui,
    viewed: &DictionarySource,
    title: &str,
) -> Option<DictionarySource> {
    let mut picked = None;
    ui.add(egui::Label::new(card_title(ui, "Entries of")).selectable(false));
    ui.spacing_mut().combo_width = ui.available_width().min(VIEWED_WIDTH);
    let list = drop_down(ui, "viewed", app.session.short_name(viewed), |ui| {
        draw_items(ui, |ui, items| {
            for dictionary in app.session.dictionaries() {
                let source = &dictionary.source;
                let is_viewed = source == viewed;
                if items.draw(ui, is_viewed, app.session.short_name(source)) && !is_viewed {
                    picked = Some(source.clone());
                }
            }
        });
    });
    set_label(ui, &list, title);
    picked
}

/// Draws the entries of one dictionary, and returns the field with the focus.
fn draw_view(
    app: &mut App,
    ui: &mut Ui,
    source: &DictionarySource,
    filter: &mut EntryFilter,
) -> Option<EntryField> {
    let takes_focus = std::mem::take(&mut app.focus_window);
    let (changed, focus) = draw_filter(ui, filter, takes_focus);
    if changed {
        app.view_entries(source, filter);
    }
    let entries = app.viewed.as_deref().unwrap_or_default();
    let height = ui.text_style_height(&egui::TextStyle::Body);
    let list_height = entry_list_height(ui, VIEW_HEIGHT);
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    // A large dictionary has too many entries to draw them all.
    ScrollArea::vertical()
        .max_height(list_height)
        .min_scrolled_height(list_height)
        .auto_shrink(false)
        .show_rows(ui, height, entries.len(), |ui, rows| {
            for entry in &entries[rows] {
                let size = vec2(ui.available_width(), height);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_height(height);
                    draw_entry_texts(ui, entry);
                });
            }
        });
    ui.weak(match entries.len() {
        _ if app.viewed.is_none() => "Reading…".to_owned(),
        0 if filter.is_blank() => "No entries to list".to_owned(),
        count => counted(count, "entr", "y", "ies"),
    });
    focus
}

/// Draws a row for each entry found, with the buttons to change and remove it.
fn draw_found_entries(app: &mut App, ui: &mut Ui) {
    let mut edit = None;
    let mut remove = None;
    let loads = app.loading().is_some();
    for entry in &app.found_entries.0 {
        let Some(dictionary) = app.session.dictionaries().get(entry.dictionary) else {
            continue;
        };
        let writable = dictionary.source.writable().is_some();
        ui.horizontal(|ui| {
            let width = ui.available_width() * ENTRY_SOURCE;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = app.session.short_name(&dictionary.source);
                let read_only = if loads {
                    WHILE_READING.to_owned()
                } else {
                    format!("{name} is read-only")
                };
                let removes = ui.add_enabled(writable && !loads, egui::Button::new("×"));
                set_label(
                    ui,
                    &removes,
                    &format!("Remove {} → {}", entry.outline, entry.text),
                );
                let removes = removes
                    .on_hover_text("Remove from the file")
                    .on_disabled_hover_text(&read_only);
                if removes.clicked() {
                    remove = Some(entry.clone());
                }
                let edits = ui.add_enabled(writable && !loads, egui::Button::new("Edit"));
                if edits.on_disabled_hover_text(read_only).clicked() {
                    edit = Some(entry.clone());
                }
                // The names end at the same place whichever have it.
                let size = vec2(LOCK_WIDTH, ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_size(size);
                    if !writable {
                        draw_lock(ui);
                    }
                });
                LongText {
                    width,
                    from_end: true,
                    group: Some("sources"),
                    hint: file_hint(app, &dictionary.source),
                    ..LongText::new(ui, ("source", entry), RichText::new(name).weak())
                }
                .show(ui);
                if !dictionary.enabled {
                    ui.weak("Off:");
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    draw_entry_texts(ui, entry);
                });
            });
        });
    }
    if let Some(entry) = edit {
        app.edit_entry(entry);
    } else if let Some(entry) = remove {
        app.remove_entry(&entry);
    }
}

/// Draws the open window, as Plover's add-translation and dictionary tools, and returns its field
/// with the focus.
pub(super) fn draw_window(app: &mut App, ctx: &egui::Context) -> Option<EntryField> {
    let mut window = app.window.take()?;
    let title = match &window {
        Window::AddTranslation { .. } => "Add translation".to_owned(),
        Window::View { source, .. } => {
            format!("Entries of {}", app.session.short_name(source))
        }
    };
    // An entry being changed in the lookup would also take the key.
    let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    // A click beside an open list only closes the list, whose items can be outside of the window.
    let is_covered = egui::Popup::is_any_open(ctx);
    let width = match window {
        Window::View { .. } => 560.0,
        Window::AddTranslation { .. } => 400.0,
    };
    let mut focus = None;
    let mut picked = None;
    let shown = egui::Window::new(title.as_str())
        // The title changes as the user picks another dictionary.
        .id(Id::unique("window"))
        .title_bar(false)
        .resizable(false)
        .default_width(width)
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            close |= draw_window_heading(ui, |ui| match &window {
                Window::AddTranslation { .. } => {
                    ui.add(egui::Label::new(card_title(ui, &title)).truncate());
                }
                Window::View { source, .. } => picked = draw_viewed_list(app, ui, source, &title),
            });
            match &mut window {
                Window::AddTranslation {
                    outline,
                    text,
                    target,
                } => {
                    let enter;
                    let takes_focus = std::mem::take(&mut app.focus_window);
                    (enter, focus) = draw_entry_fields(app, ui, outline, text, takes_focus);
                    draw_target(app, ui, target);
                    let loads = app.loading().is_some();
                    let (adds, cancels) = draw_answers(ui, "Cancel", |ui| {
                        let can_add = target.is_some() && !loads;
                        ui.add_enabled(can_add, egui::Button::new("Add"))
                            .on_disabled_hover_text(if loads {
                                WHILE_READING
                            } else {
                                "No dictionary takes entries"
                            })
                            .clicked()
                    });
                    let adds = adds || (enter && !loads);
                    if adds {
                        app.save_entry(*target, outline, text);
                    }
                    close |= adds || cancels;
                }
                Window::View { source, filter } => {
                    if let Some(picked) = picked.take() {
                        *source = picked;
                        app.viewed = None;
                        app.view_entries(source, filter);
                    }
                    focus = draw_view(app, ui, source, filter);
                }
            }
        });
    // What the user typed is not lost by a click.
    let holds_text = matches!(
        &window,
        Window::AddTranslation { outline, text, .. } if !outline.is_empty() || !text.is_empty()
    );
    let place = shown.as_ref().map(|window| window.response.rect);
    let clicks_beside = ctx.input(|i| {
        let at = i.pointer.interact_pos().filter(|_| i.pointer.any_click());
        at.zip(place).is_some_and(|(at, place)| !place.contains(at))
    });
    if close || (clicks_beside && !is_covered && !holds_text) {
        app.close_window();
        return None;
    }
    // A window whose size changed moves back to the middle only when it is drawn again.
    if let Some(rect) = shown.map(|window| window.response.rect) {
        let id = Id::unique("last place of the window");
        let last = ctx.data(|d| d.get_temp::<egui::Rect>(id));
        ctx.data_mut(|d| d.insert_temp(id, rect));
        if last != Some(rect) {
            ctx.request_repaint();
        }
    }
    app.window = Some(window);
    focus
}

/// Draws the choice of the dictionary that takes a new entry.
fn draw_target(app: &App, ui: &mut Ui, target: &mut Option<usize>) {
    let name = |index: usize| {
        let source = &app.session.dictionaries()[index].source;
        app.session.short_name(source)
    };
    let Some(selected) = target else {
        ui.colored_label(
            palette(ui).bad,
            capitalized(&EntryError::NoDictionary.to_string()),
        );
        return;
    };
    ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        let label = ui.label("Add to");
        drop_down(ui, "target", name(*selected), |ui| {
            draw_items(ui, |ui, items| {
                for (index, _) in app.session.writable() {
                    if items.draw(ui, index == *selected, name(index)) {
                        *selected = index;
                    }
                }
            });
        })
        .labelled_by(label.id);
    });
}
