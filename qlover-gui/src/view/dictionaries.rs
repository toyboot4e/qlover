//! List of the dictionaries, with undoing their changes.

use eframe::egui::{
    self, Frame, Id, Key, KeyboardShortcut, Modifiers, RichText, ScrollArea, Sense, TextEdit, Ui,
    pos2, vec2,
};
use qlover::config::{DictionarySource, shorten_home};

use super::{
    height_left,
    widgets::{
        ActionButton, LongText, ROW, ROW_GAP, check_row, draw_field_row, draw_items, fixed_area,
        focus_came, palette, show_frames, split_row,
    },
};
use crate::app::{App, DictionaryAction, EMPTY, LogTab, Reading};

/// Seconds that a dictionary takes to slide to its new place.
const ROW_SLIDE: f32 = 0.18;

/// Shortcut that undoes a change of the dictionaries.
const UNDO_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);

/// Shortcut that does an undone change of the dictionaries again.
const REDO_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

/// Height of the row of a dictionary, for buttons of full size.
const DICTIONARY_ROW: f32 = 32.0;

/// What the order of the dictionaries is for.
const DICTIONARY_ORDER: &str = "The first one with the longest outline wins";

/// Why a change of what is being read again is not possible.
pub(super) const WHILE_READING: &str = "Wait until the files are read";

/// What a read-only dictionary means for the user.
const READ_ONLY: &str = "Read-only: its entries cannot be added, changed or removed here";

/// Narrowest inside of a card with the path of a new dictionary beside all buttons.
const WIDE_PATH: f32 = 510.0;

/// Space around the list of the available dictionaries.
const MENU_MARGIN: i8 = 8;

/// Room for the lock of a read-only dictionary.
pub(super) const LOCK_WIDTH: f32 = 18.0;

/// Draws the dictionaries, which scroll, above the controls to add one, which stay at a height of
/// the window.
pub(super) fn draw_dictionaries(app: &mut App, ui: &mut Ui, bottom: f32) {
    let mut area = fixed_area(ui, height_left(ui, bottom));
    let profile = app.shown_profile();
    let title = if matches!(app.loading(), Some(Reading::Profile(_))) {
        format!("Loading the dictionaries of {profile}…")
    } else {
        format!("Dictionaries of {profile}")
    };
    let narrow = area.available_width() < WIDE_PATH;
    area.horizontal(|ui| {
        split_row(
            ui,
            |ui| {
                draw_create_button(app, ui);
                if !narrow {
                    draw_folder_button(app, ui);
                }
            },
            |ui| {
                ui.add(egui::Label::new(title).truncate())
                    .on_hover_text(DICTIONARY_ORDER);
            },
        );
    });
    // As high as they were last drawn, which depends on the width.
    let id = area.scope_id().with("controls");
    let controls = area.data(|d| d.get_temp::<f32>(id)).unwrap_or_default();
    let gap = area.spacing().item_spacing.y;
    let height = (area.available_height() - controls - gap).max(DICTIONARY_ROW);
    ScrollArea::vertical()
        .id_salt(LogTab::Dictionaries)
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink(false)
        .show(&mut area, |ui| draw_dictionary_list(app, ui));
    let drawn = area.scope(|ui| draw_new_dictionary(app, ui));
    let drawn = drawn.response.rect.height();
    if (drawn - controls).abs() >= 1.0 {
        area.data_mut(|d| d.insert_temp(id, drawn));
        area.ctx()
            .request_discard("the controls were laid out for another height");
    }
}

/// Row that the user drags in a list.
#[derive(Debug, Clone, Copy, Default)]
struct Drag {
    /// Distance from the top of the row to where the pointer holds it.
    grip: f32,
    /// Position of the row in the list, in rows.
    position: f32,
}

/// Returns the position of a row while the user drags one over another.
fn position_during_drag(row: usize, from: usize, to: usize) -> usize {
    if from < row && row <= to {
        row - 1
    } else if to <= row && row < from {
        row + 1
    } else {
        row
    }
}

/// Draws the dictionaries, which the user drags to change their order.
fn draw_dictionary_list(app: &mut App, ui: &mut Ui) {
    let names = app.session.dictionaries().iter();
    let names = names
        .map(|d| app.session.config().source_name(&d.source))
        .collect::<Vec<_>>();
    if names.is_empty() {
        ui.weak("No dictionaries");
        return;
    }
    let list = ui.scope_id();
    let ids = names
        .iter()
        .map(|name| list.with(("row", name)))
        .collect::<Vec<_>>();
    let height = DICTIONARY_ROW + ROW_GAP;
    let last = names.len() - 1;
    let size = vec2(ui.available_width(), height * names.len() as f32);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());

    let mut action = None;
    // The rows are about to be those of other dictionaries.
    let loads = app.loading().is_some();
    let ctx = ui.ctx().clone();
    let held = |id: Option<egui::Id>| ids.iter().position(|row| Some(*row) == id);
    let mut dragged = None;
    if let Some(from) = held(ctx.dragged_id())
        && let (Some(pointer), Some(origin)) =
            ctx.input(|i| (i.pointer.interact_pos(), i.pointer.press_origin()))
    {
        let grip = ctx.data(|d| d.get_temp::<Drag>(list)).map_or_else(
            || origin.y - area.top() - height * from as f32,
            |drag| drag.grip,
        );
        let position = ((pointer.y - grip - area.top()) / height).clamp(0.0, last as f32);
        ctx.data_mut(|d| d.insert_temp(list, Drag { grip, position }));
        dragged = Some((from, position));
    } else if let Some(drag) = ctx.data_mut(|d| d.remove_temp::<Drag>(list))
        && let Some(from) = held(ctx.drag_stopped_id())
    {
        dragged = Some((from, drag.position));
        let to = drag.position.round() as usize;
        action = (from != to).then_some(DictionaryAction::Move(from, to));
    }

    // The dragged row is drawn last, over the others.
    let from = dragged.map(|(from, _)| from);
    let rows = (0..names.len()).filter(|i| Some(*i) != from).chain(from);
    for i in rows {
        let position = match dragged {
            Some((from, position)) if from == i => {
                ctx.animate_value_with_time(ids[i].with("slide"), position, 0.0)
            }
            _ => {
                let to = dragged.map_or(i, |(from, position)| {
                    position_during_drag(i, from, position.round() as usize)
                });
                ctx.animate_value_with_time(ids[i].with("slide"), to as f32, ROW_SLIDE)
            }
        };
        let top = area.top() + height * position;
        let row =
            egui::Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), DICTIONARY_ROW));
        // Scrolling moves the rows under the pointer, so it waits until the user drags one out.
        if from == Some(i)
            && let Some(pointer) = ctx.pointer_interact_pos()
            && !ui.clip_rect().y_range().contains(pointer.y)
        {
            // The space around it, which scrolling adds, may lie beyond the end of the list.
            ui.scroll_to_rect(row.shrink2(ui.spacing().item_spacing), None);
        }
        let builder = egui::UiBuilder::new().max_rect(row).id_salt(&names[i]);
        // A scope would have what is below the list follow the row drawn last.
        let mut child = ui.new_child(builder);
        if loads {
            child.disable();
        }
        let asked = draw_dictionary(app, &mut child, i, (list, &ids), from == Some(i));
        action = action.or(asked);
    }
    if let Some(action) = action.filter(|_| !loads) {
        app.change_dictionaries(action);
    }
}

/// Returns where the file of a dictionary is, from the name of its plugin on if it is in one, or
/// `None` for a dictionary without a file.
pub(super) fn file_hint(app: &App, source: &DictionarySource) -> Option<String> {
    if let DictionarySource::File(path) = source {
        return (*source != EMPTY).then(|| shorten_home(path));
    }
    let path = app.session.system_path(source)?;
    let plugins = app.session.config().plugins_dirs();
    let inside = plugins
        .iter()
        .find_map(|dir| path.strip_prefix(dir.path()).ok());
    Some(inside.map_or_else(
        || shorten_home(&path),
        |inside| inside.display().to_string(),
    ))
}

/// Draws the mark of a dictionary that takes no changes of its entries.
pub(super) fn draw_lock(ui: &mut Ui) {
    let lock = egui::Label::new(RichText::new("🔒").color(palette(ui).weak));
    let lock = ui.add(lock.selectable(false));
    ui.ctx()
        .accesskit_node_builder(lock.id, |node| node.set_value("Read-only"));
    lock.on_hover_text(READ_ONLY);
}

/// Draws the row of a dictionary, which has an [`Id`] among those of the list.
///
/// Returns the change that the user asks for by its buttons or by the keys, if any.
fn draw_dictionary(
    app: &mut App,
    ui: &mut Ui,
    index: usize,
    (list, ids): (egui::Id, &[egui::Id]),
    dragged: bool,
) -> Option<DictionaryAction> {
    let dictionary = &app.session.dictionaries()[index];
    let (source, enabled) = (dictionary.source.clone(), dictionary.enabled);
    let name = app.session.short_name(&source);
    let row = ui.interact(ui.max_rect(), ids[index], Sense::click_and_drag());
    if takes_selection(ui, list, &row) {
        app.selected_dictionary = Some(source.clone());
    }
    let selected = app.selected_dictionary.as_ref() == Some(&source);
    row.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, selected, &name)
    });
    let by_key = take_row_keys(ui, &row, index, ids, enabled);
    paint_row(ui, &row, selected, dragged);
    let cursor = if dragged {
        egui::CursorIcon::Grabbing
    } else {
        egui::CursorIcon::Grab
    };
    let mut by_menu = None;
    row.on_hover_and_drag_cursor(cursor).context_menu(|ui| {
        by_menu = draw_dictionary_menu(app, ui, index);
        if by_menu.is_some() {
            // A key only closes the innermost menu by itself, if any.
            egui::Popup::close_all(ui.ctx());
        }
    });
    let by_button = draw_dictionary_contents(app, ui, index, ids[index]);
    by_key.or(by_menu).or(by_button)
}

/// Gives the row that the user grabs the keyboard focus. Returns whether the row is the one that
/// they go on with, by the pointer or by the keys, which scroll to it.
fn takes_selection(ui: &Ui, list: egui::Id, row: &egui::Response) -> bool {
    let grabbed = row.clicked() || row.drag_started() || row.secondary_clicked();
    if grabbed {
        row.request_focus();
    }
    let came = focus_came(ui, list, row);
    if came && !grabbed {
        row.scroll_to_me(None);
    }
    came || grabbed
}

/// Takes the keys that change the dictionary of the row with the keyboard focus, or move the focus
/// to the row next to it. Returns the change.
fn take_row_keys(
    ui: &Ui,
    row: &egui::Response,
    index: usize,
    ids: &[egui::Id],
    enabled: bool,
) -> Option<DictionaryAction> {
    let has_menu = row.context_menu_opened();
    let had_menu = ui.data_mut(|d| {
        let id = row.id.with("menu");
        std::mem::replace(d.get_temp_mut_or(id, false), has_menu)
    });
    if had_menu && !has_menu && !ui.input(|i| i.pointer.any_click()) {
        // The keys closed the menu, and go on with the row.
        row.request_focus();
    }
    // The open menu takes the keys.
    if !row.has_focus() || has_menu {
        return None;
    }
    let arrows = egui::EventFilter {
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(row.id, arrows));
    // The row that gets the focus next is not to see the same key.
    let pressed = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
    let mut action = None;
    let above = index.checked_sub(1);
    let below = Some(index + 1).filter(|below| *below < ids.len());
    for (key, next) in [(Key::ArrowUp, above), (Key::ArrowDown, below)] {
        if pressed(Modifiers::ALT, key) {
            action = next.map(|next| DictionaryAction::Move(index, next));
        } else if pressed(Modifiers::NONE, key)
            && let Some(next) = next
        {
            ui.memory_mut(|m| m.request_focus(ids[next]));
            ui.ctx().request_repaint();
        }
    }
    if pressed(Modifiers::NONE, Key::Space) {
        action = Some(DictionaryAction::Enable(index, !enabled));
    } else if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
        action = Some(DictionaryAction::Remove(index));
    }
    action
}

/// Paints what is behind a row.
fn paint_row(ui: &Ui, row: &egui::Response, selected: bool, dragged: bool) {
    let fill = |color| ui.painter().rect_filled(row.rect, 6.0, color);
    if dragged {
        fill(palette(ui).key);
    }
    if selected {
        fill(ui.visuals().selection.bg_fill);
    } else if row.hovered() {
        fill(palette(ui).key);
    }
}

/// Draws the buttons of a dictionary at the right of its row, and what it is in the space left.
///
/// Returns the change that the user asks for, if any.
fn draw_dictionary_contents(
    app: &App,
    ui: &mut Ui,
    index: usize,
    id: egui::Id,
) -> Option<DictionaryAction> {
    let dictionary = &app.session.dictionaries()[index];
    let height = std::mem::replace(&mut ui.spacing_mut().interact_size.y, ROW);
    let buttons = |ui: &mut Ui| {
        ui.add_space(4.0);
        let remove = ActionButton::new("×")
            .label(format!(
                "Remove {}",
                app.session.short_name(&dictionary.source)
            ))
            .hint("Remove, keeping the file");
        let removes = remove.clicked(ui);
        let replaces = draw_replacements(app, ui, index);
        let view = ActionButton::new("View").hint("List its entries");
        if view.clicked(ui) {
            Some(DictionaryAction::View(index))
        } else if removes {
            Some(DictionaryAction::Remove(index))
        } else {
            replaces
        }
    };
    let (toggled, asked) = split_row(ui, buttons, |ui| {
        // A checkbox without a label is as wide as it is high.
        ui.spacing_mut().interact_size.y = height;
        ui.add_space(4.0);
        let mut enabled = dictionary.enabled;
        let check = ui.checkbox(&mut enabled, "");
        let name = draw_dictionary_name(app, ui, &dictionary.source, id);
        let toggled = check.changed();
        check.labelled_by(name.id);
        toggled.then_some(DictionaryAction::Enable(index, enabled))
    });
    toggled.or(asked)
}

/// Draws the name of a dictionary in the row with an [`Id`], with a lock if it is read-only, and
/// the folder of a file. Returns the name.
fn draw_dictionary_name(
    app: &App,
    ui: &mut Ui,
    source: &DictionarySource,
    id: egui::Id,
) -> egui::Response {
    let weak = palette(ui).weak;
    let text = if *source == EMPTY {
        RichText::new("Empty").color(weak)
    } else {
        RichText::new(app.session.short_name(source))
    };
    let is_read_only = source.writable().is_none();
    let lock = if is_read_only {
        LOCK_WIDTH + ui.spacing().item_spacing.x
    } else {
        0.0
    };
    // Clicks and drags are for the row.
    let name = LongText {
        width: ui.available_width() - lock,
        selectable: false,
        group: Some("dictionaries"),
        hint: file_hint(app, source),
        ..LongText::new(ui, ("dictionary", id), text)
    };
    let name = name.show(ui);
    if is_read_only {
        draw_lock(ui);
    }
    // The name of a file elsewhere is its path.
    if let DictionarySource::File(path) = source
        && let Some(dir) = path.parent()
        && dir.starts_with(app.session.config().dir())
    {
        let dir = RichText::new(shorten_home(dir)).color(weak);
        LongText {
            selectable: false,
            from_end: true,
            hint: file_hint(app, source),
            ..LongText::new(ui, ("folder", id), dir)
        }
        .show(ui);
    }
    name
}

/// Draws the dictionaries that can take a place in the list, and returns the one that the user
/// picks, or `Some(None)` for a file to ask for.
fn draw_candidates(app: &App, ui: &mut Ui) -> Option<Option<String>> {
    let mut picked = None;
    draw_items(ui, |ui, items| {
        let unused = app.session.unused_dictionaries();
        let any = !unused.is_empty();
        for name in unused {
            if items.draw(ui, false, app.short_name(&name)) {
                picked = Some(Some(name));
            }
        }
        if any {
            ui.separator();
        }
        if items.draw(ui, false, "Open…") {
            picked = Some(None);
        }
    });
    picked
}

/// Draws the list that drops down to put another dictionary in the place of one, and returns what
/// the user asks for.
fn draw_replacements(app: &App, ui: &mut Ui, index: usize) -> Option<DictionaryAction> {
    let list = egui::ComboBox::from_id_salt("replacement")
        .width(0.0)
        .show_ui(ui, |ui| draw_candidates(app, ui));
    let hint = "Put another dictionary in its place";
    list.response.on_hover_text(hint);
    Some(replacement(index, list.inner??))
}

/// Returns the action that puts a dictionary, or a file to ask for, in the place of another one.
fn replacement(index: usize, picked: Option<String>) -> DictionaryAction {
    match picked {
        Some(name) => DictionaryAction::Replace(index, name),
        None => DictionaryAction::ReplaceWithFile(index),
    }
}

/// Draws the menu of a dictionary that a right click opens, and returns what the user asks for.
fn draw_dictionary_menu(app: &App, ui: &mut Ui, index: usize) -> Option<DictionaryAction> {
    let last = app.session.dictionaries().len() - 1;
    let enabled = app.session.dictionaries()[index].enabled;
    let mut action = None;
    for (label, at) in [("Insert above", index), ("Insert below", index + 1)] {
        let menu = ui.menu_button(label, |ui| draw_candidates(app, ui));
        if let Some(picked) = menu.inner.flatten() {
            action = Some(match picked {
                Some(name) => DictionaryAction::Insert(at, name),
                None => DictionaryAction::InsertFile(at),
            });
        }
    }
    let menu = ui.menu_button("Change to", |ui| draw_candidates(app, ui));
    if let Some(picked) = menu.inner.flatten() {
        action = Some(replacement(index, picked));
    }
    ui.separator();
    let mut command = |ui: &mut Ui, possible, label, asked| {
        // Only the moves are ever disabled.
        let button = ActionButton::new(label).enabled(possible, "It is at the end already");
        if button.clicked(ui) {
            action = Some(asked);
        }
    };
    command(ui, true, "View entries", DictionaryAction::View(index));
    let toggle = if enabled { "Disable" } else { "Enable" };
    command(ui, true, toggle, DictionaryAction::Enable(index, !enabled));
    let above = DictionaryAction::Move(index, index.saturating_sub(1));
    command(ui, index > 0, "Move up", above);
    let below = DictionaryAction::Move(index, index + 1);
    command(ui, index < last, "Move down", below);
    ui.separator();
    command(ui, true, "Remove", DictionaryAction::Remove(index));
    action
}

/// Returns what the button to undo is about, for where nothing else tells it.
pub(super) fn last_edit(app: &App) -> String {
    match app.next_edit(false) {
        Some(edit) => format!("Last edit: {edit}"),
        None => "No dictionary edits to undo".to_owned(),
    }
}

/// Draws the buttons that undo the last change of the dictionaries or their entries and do it
/// again, in a row from the right or from the left.
pub(super) fn draw_undo_buttons(app: &mut App, ui: &mut Ui, from_right: bool) {
    let mut buttons = [
        ("Undo", UNDO_SHORTCUT, false),
        ("Redo", REDO_SHORTCUT, true),
    ];
    if from_right {
        buttons.reverse();
    }
    for (label, shortcut, redo) in buttons {
        let edit = app.next_edit(redo);
        let shortcut = ui.ctx().format_shortcut(&shortcut);
        let hint = format!("{label} ({shortcut}): {}", edit.unwrap_or_default());
        let disabled = if app.loading().is_some() {
            WHILE_READING.to_owned()
        } else {
            format!("Nothing to {}", label.to_lowercase())
        };
        let button = ActionButton::new(label)
            .hint(hint)
            .enabled(edit.is_some(), disabled);
        if button.clicked(ui) {
            app.edit_again(redo);
        }
    }
}

/// Draws the field and the buttons that add a dictionary, and below them the buttons that change
/// the entries or undo a change.
fn draw_new_dictionary(app: &mut App, ui: &mut Ui) {
    let named = !app.new_dictionary.trim().is_empty();
    let mut path = std::mem::take(&mut app.new_dictionary);
    let edit = TextEdit::singleline(&mut path).hint_text("Path, or drop files here");
    let add = ActionButton::new("Add").enabled(named, "Enter a path first");
    // Some buttons get a row of their own before the path gets too short.
    let narrow = ui.available_width() < WIDE_PATH;
    let asked = draw_field_row(ui, "Dictionary path", edit, |ui| {
        if !narrow {
            draw_available_dictionaries(app, ui);
        }
        let open = ActionButton::new("Open…").hint("Pick dictionary files");
        if open.clicked(ui) {
            app.open_dictionaries();
        }
        add.clicked(ui)
    });
    if narrow {
        ui.horizontal(|ui| {
            draw_available_dictionaries(app, ui);
            draw_folder_button(app, ui);
        });
    }
    let adds = asked.button || (named && asked.enter);
    if !adds || !app.add_dictionary(&path) {
        app.new_dictionary = path;
    }
    ui.horizontal(|ui| {
        if ui.button("Add translation…").clicked() {
            app.ask_add_translation();
        }
        draw_undo_buttons(app, ui, false);
    });
}

/// Draws the button that creates a dictionary.
pub(super) fn draw_create_button(app: &mut App, ui: &mut Ui) {
    let create = ActionButton::new("New user dictionary")
        .hint("Create an empty dictionary for your own translations, in the configuration folder");
    if create.clicked(ui) {
        app.create_dictionary();
    }
}

/// Draws the button that shows the configuration folder, where the dictionaries of the user are.
fn draw_folder_button(app: &mut App, ui: &mut Ui) {
    let open = ActionButton::new("Open folder")
        .hint("Show your configuration folder, where new dictionaries are, in the file manager");
    if open.clicked(ui) {
        app.show_config_dir();
    }
}

/// Draws the button with the dictionaries that Qlover finds by itself, whose list stays open while
/// the user checks those that the profile is to have.
fn draw_available_dictionaries(app: &mut App, ui: &mut Ui) {
    let button = ui.button("Available dictionaries");
    // The list stays open whatever shows before the button, which gets another identity by that.
    let id = Id::unique("available dictionaries");
    let popup = egui::Popup::menu(&button)
        .id(id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    // The button moves as the list above it grows, but not what the user aims at.
    let place = id.with("place");
    let place = if popup.is_open() {
        ui.data_mut(|d| *d.get_temp_mut_or(place, button.rect))
    } else {
        ui.data_mut(|d| d.remove::<egui::Rect>(place));
        button.rect
    };
    popup.anchor(place).show(|ui| {
        show_frames(ui);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.spacing_mut().interact_size.y = ROW;
        Frame::new().inner_margin(MENU_MARGIN).show(ui, |ui| {
            if app.loading().is_some() {
                ui.disable();
            }
            for (name, at) in app.session.available_dictionaries() {
                let mut on = at.is_some();
                if !check_row(ui, &mut on, &app.short_name(&name)).changed() {
                    continue;
                }
                if let Some(index) = at {
                    app.change_dictionaries(DictionaryAction::Remove(index));
                } else {
                    app.add_dictionary(&name);
                }
            }
        });
    });
    button.on_hover_text(
        "Dictionaries in your configuration folder, of the system and of plugins, and digits for the number key",
    );
}

/// Undoes or redoes changes of the dictionaries by the keys, unless they are for a text field or
/// an open window.
pub(super) fn take_undo_keys(app: &mut App, ctx: &egui::Context) {
    let focus = ctx.memory(|m| m.focused());
    let types = focus.is_some_and(|id| egui::text_edit::TextEditState::load(ctx, id).is_some());
    if types || app.window.is_some() {
        return;
    }
    // The shortcut to undo also matches with shift.
    if ctx.input_mut(|i| i.consume_shortcut(&REDO_SHORTCUT)) {
        app.edit_again(true);
    } else if ctx.input_mut(|i| i.consume_shortcut(&UNDO_SHORTCUT)) {
        app.edit_again(false);
    }
}
