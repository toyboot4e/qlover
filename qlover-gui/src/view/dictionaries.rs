//! List of the dictionaries, with undoing their changes.

use eframe::egui::{
    self, Frame, Key, KeyboardShortcut, Modifiers, RichText, ScrollArea, Sense, TextEdit, Ui, pos2,
    vec2,
};
use qlover::config::{DictionarySource, shorten_home};

use super::{
    height_in_sight, height_left,
    widgets::{
        ActionButton, CHOICE_CORNER, DENSE_GAP, LongText, NAME_MARK, POPUP_MARGIN, ROW, ROW_GAP,
        TAB_FADE, TAB_FILL, button_text_width, check_row, draw_items, field_margin, fixed_area,
        focus_came, focus_field, framed_field, from_right, naming_end, palette, set_label,
        shortcut_text, show_frames, split_row, with_picked_name,
    },
};
use crate::{
    app::{App, DictionaryAction, EMPTY, LogTab, NamedDictionary, NamingEnd, Reading},
    i18n::fl,
};

/// Seconds that a dictionary takes to slide to its new place.
const ROW_SLIDE: f32 = 0.18;

/// Shortcut that undoes a change of the dictionaries.
const UNDO_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);

/// Shortcut that does an undone change of the dictionaries again.
const REDO_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);

/// Height of the row of a dictionary, for buttons of full size.
const DICTIONARY_ROW: f32 = 32.0;

/// Room for the lock of a read-only dictionary.
pub(super) const LOCK_WIDTH: f32 = 18.0;

/// Returns why a change of what is being read again is not possible.
pub(super) fn while_reading() -> String {
    fl!("dictionaries-busy")
}

/// Draws the dictionaries, which scroll, above the controls, which stay at a height of
/// the window, or at the end of what shows while it scrolls.
pub(super) fn draw_dictionaries(app: &mut App, ui: &mut Ui, bottom: f32) {
    // Drawing a menu closes it on a click beside it, which is then not for a row.
    let has_menu = egui::Popup::is_any_open(ui.ctx());
    let in_sight = height_in_sight(ui, bottom, 0.0);
    let mut area = fixed_area(ui, height_left(ui, bottom));
    let end = area.max_rect().top() + in_sight;
    let title = if matches!(app.loading(), Some(Reading::Profile(_))) {
        fl!("dictionaries-loading", profile = NAME_MARK)
    } else {
        fl!("dictionaries-title", profile = NAME_MARK)
    };
    let title = with_picked_name(&area, &title, app.shown_profile());
    area.horizontal(|ui| {
        split_row(
            ui,
            |ui| {
                draw_create_button(app, ui);
                draw_available_dictionaries(app, ui);
            },
            |ui| {
                ui.add(egui::Label::new(title).truncate())
                    .on_hover_text(fl!("dictionaries-order"));
            },
        );
    });
    // The controls are drawn after the list, and their height depends on the width, so this takes
    // the height that they last had.
    let id = area.scope_id().with("controls");
    let controls = area.data(|d| d.get_temp::<f32>(id)).unwrap_or_default();
    let gap = area.spacing().item_spacing.y;
    let height = (end - area.cursor().top() - controls - gap).max(DICTIONARY_ROW);
    ScrollArea::vertical()
        .id_salt(LogTab::Dictionaries)
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink(false)
        .show(&mut area, |ui| draw_dictionary_list(app, ui, !has_menu));
    let drawn = area.scope(|ui| draw_controls(app, ui));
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

/// Draws the dictionaries, which the user drags to change their order, and turns on or off by a
/// click if the rows take one.
fn draw_dictionary_list(app: &mut App, ui: &mut Ui, takes_click: bool) {
    let names = app.session.dictionaries().iter();
    let names = names
        .map(|d| app.session.config().source_name(&d.source))
        .collect::<Vec<_>>();
    if names.is_empty() {
        ui.weak(fl!("dictionaries-none"));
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
        // Escape stops the drag too, and the row slides back.
        && !ctx.input(|i| i.key_pressed(Key::Escape))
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
        let is_dragged = from == Some(i);
        let asked = draw_dictionary(app, &mut child, i, (list, &ids), is_dragged, takes_click);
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
        .accesskit_node_builder(lock.id, |node| node.set_value(fl!("dictionary-read-only")));
    lock.on_hover_text(fl!("dictionary-read-only-hint"));
}

/// Draws the row of a dictionary, which has an [`Id`](egui::Id) among those of the list.
///
/// Returns the change that the user asks for by its buttons, by the keys or by a click, if any.
fn draw_dictionary(
    app: &mut App,
    ui: &mut Ui,
    index: usize,
    (list, ids): (egui::Id, &[egui::Id]),
    dragged: bool,
    takes_click: bool,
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
    let by_key = by_key.filter(|action| {
        !matches!(action, DictionaryAction::Rename(_)) || app.session.config().can_rename(&source)
    });
    let toggles = takes_click && row.clicked();
    // Its buttons are over it, and another row can be dragged over it.
    let drags = ui.ctx().dragged_id().is_some_and(|id| ids.contains(&id));
    let is_pointed = row.enabled() && row.contains_pointer() && !drags;
    paint_row(ui, &row, (selected, is_pointed), dragged);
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
    if app
        .named_dictionary
        .as_ref()
        .is_some_and(|named| named.source == source)
    {
        let mut named = app.named_dictionary.take();
        let end = named.as_mut().and_then(|named| {
            ui.horizontal_centered(|ui| draw_named_dictionary(ui, named))
                .inner
        });
        app.named_dictionary = named;
        if let Some(end) = end {
            app.end_naming_dictionary(end);
        }
        return by_menu;
    }
    let by_click = toggles.then_some(DictionaryAction::Enable(index, !enabled));
    let by_button = draw_dictionary_contents(app, ui, index, ids[index]);
    by_key.or(by_menu).or(by_click).or(by_button)
}

/// Draws the text field in the place of the name of a dictionary that the user types. Returns how
/// the user ends it, if so.
fn draw_named_dictionary(ui: &mut Ui, named: &mut NamedDictionary) -> Option<NamingEnd> {
    ui.spacing_mut().interact_size.y = ROW;
    ui.add_space(4.0);
    let extension = button_text_width(ui, &named.extension) + ui.spacing().item_spacing.x;
    let width = ui.available_width() - extension - 4.0;
    let edit = TextEdit::singleline(&mut named.typed).hint_text(fl!("dictionary-name"));
    let field = framed_field(ui, "named dictionary", edit, field_margin(ui), width);
    set_label(ui, &field, &fl!("dictionary-name"));
    ui.add(egui::Label::new(RichText::new(&named.extension).weak()).selectable(false));
    if std::mem::take(&mut named.takes_focus) {
        focus_field(ui, &field, &named.typed);
        return None;
    }
    naming_end(ui, &field)
}

/// Gives the row that the user grabs the keyboard focus. A mere click, which turns the dictionary
/// on or off, grabs nothing. Returns whether the row is the one that they go on with, by the
/// pointer or by the keys, which scroll to it.
fn takes_selection(ui: &Ui, list: egui::Id, row: &egui::Response) -> bool {
    let grabbed = row.drag_started() || row.secondary_clicked();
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
    if pressed(Modifiers::NONE, Key::F2) {
        action = Some(DictionaryAction::Rename(index));
    } else if pressed(Modifiers::NONE, Key::Space) {
        action = Some(DictionaryAction::Enable(index, !enabled));
    } else if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
        action = Some(DictionaryAction::Remove(index));
    }
    action
}

/// Paints what is behind a row, given whether it is selected and under the pointer.
fn paint_row(ui: &Ui, row: &egui::Response, (selected, is_pointed): (bool, bool), dragged: bool) {
    let hover = ui
        .ctx()
        .animate_bool_with_time(row.id.with("hover"), is_pointed, TAB_FADE);
    let fill = |color| ui.painter().rect_filled(row.rect, CHOICE_CORNER, color);
    if dragged {
        fill(palette(ui).key);
    }
    if selected {
        fill(ui.visuals().selection.bg_fill);
    } else if !dragged && hover > 0.0 {
        fill(palette(ui).hover.gamma_multiply(TAB_FILL * hover));
    }
}

/// Narrowest row with a button to rename the dictionary, which leaves the space to its name in
/// others.
const RENAME_ROOM: f32 = 400.0;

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
    let has_room = ui.available_width() >= RENAME_ROOM;
    let row = ui.max_rect();
    let buttons = |ui: &mut Ui| {
        // A button only takes clicks, so that the row would be dragged below it.
        let behind = id.with("buttons");
        let left = ui.data(|d| d.get_temp::<f32>(behind));
        let area = row.with_min_x(left.unwrap_or(row.right()));
        ui.interact(area, behind, Sense::CLICK | Sense::DRAG);
        ui.add_space(4.0);
        let remove = ActionButton::new("×")
            .label(fl!(
                "dictionary-remove-label",
                name = app.session.short_name(&dictionary.source)
            ))
            .hint(fl!("dictionary-remove-hint"));
        let removes = remove.clicked(ui);
        let view = ActionButton::new(fl!("dictionary-view")).hint(fl!("dictionary-view-hint"));
        let views = view.clicked(ui);
        let renames = has_room
            && app.session.config().can_rename(&dictionary.source)
            && ActionButton::new(fl!("dictionary-rename"))
                .label(fl!(
                    "dictionary-rename-label",
                    name = app.session.short_name(&dictionary.source)
                ))
                .hint(fl!("dictionary-rename-hint"))
                .clicked(ui);
        ui.data_mut(|d| d.insert_temp(behind, ui.min_rect().left()));
        if views {
            Some(DictionaryAction::View(index))
        } else if renames {
            Some(DictionaryAction::Rename(index))
        } else {
            removes.then_some(DictionaryAction::Remove(index))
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

/// Draws the name of a dictionary in the row with an [`Id`](egui::Id), with a lock if it is read-only, what
/// could not be read of it, and the folder of a file. Returns the name.
fn draw_dictionary_name(
    app: &App,
    ui: &mut Ui,
    source: &DictionarySource,
    id: egui::Id,
) -> egui::Response {
    let weak = palette(ui).weak;
    let short_name = app.session.short_name(source);
    let own_width = button_text_width(ui, &short_name);
    let text = if *source == EMPTY {
        RichText::new(fl!("dictionary-empty")).color(weak)
    } else {
        RichText::new(short_name)
    };
    let is_read_only = source.writable().is_none();
    let lock = if is_read_only {
        LOCK_WIDTH + ui.spacing().item_spacing.x
    } else {
        0.0
    };
    let left = ui.available_width() - lock;
    let problem = app.session.dictionary_problem(source).map(|problem| {
        let width = |text| button_text_width(ui, text) + ui.spacing().item_spacing.x;
        let full = width(&problem.text);
        let (text, width) = if own_width + full <= left {
            (problem.text, full)
        } else {
            let short = width(&problem.short);
            (problem.short, short)
        };
        (text, width, problem.why, problem.is_whole)
    });
    let status = problem.as_ref().map_or(0.0, |problem| problem.1);
    // Clicks and drags are for the row.
    let name = LongText {
        width: left - status,
        selectable: false,
        group: Some("dictionaries"),
        hint: file_hint(app, source),
        ..LongText::new(ui, ("dictionary", id), text)
    };
    let name = name.show(ui);
    if is_read_only {
        draw_lock(ui);
    }
    if let Some((status, _, why, is_whole)) = problem {
        let color = if is_whole { palette(ui).bad } else { weak };
        let status = RichText::new(status).color(color);
        ui.add(egui::Label::new(status).selectable(false))
            .on_hover_text(why);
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

/// Draws the dictionaries to insert in the list, and returns the one that the user
/// picks, or `Some(None)` for a file to ask for.
fn draw_candidates(app: &App, ui: &mut Ui) -> Option<Option<String>> {
    let mut picked = None;
    draw_items(ui, |ui, items| {
        let unused = app.session.unused_dictionaries().into_iter();
        let unused = unused
            .map(|name| (app.short_name(&name), name))
            .collect::<Vec<_>>();
        let open = fl!("dictionaries-open");
        let names = unused.iter().map(|(short, _)| short.as_str());
        let widest = names
            .chain([open.as_str()])
            .map(|name| button_text_width(ui, name))
            .fold(0.0, f32::max);
        // The items fill the menu, which would be as wide as the window has room for.
        ui.set_max_width(widest + 2.0 * ui.spacing().button_padding.x);
        let any = !unused.is_empty();
        for (short, name) in unused {
            if items.draw(ui, false, short) {
                picked = Some(Some(name));
            }
        }
        if any {
            ui.separator();
        }
        if items.draw(ui, false, open) {
            picked = Some(None);
        }
    });
    picked
}

/// Draws the menu of a dictionary that a right click opens, and returns what the user asks for.
fn draw_dictionary_menu(app: &App, ui: &mut Ui, index: usize) -> Option<DictionaryAction> {
    let last = app.session.dictionaries().len() - 1;
    let enabled = app.session.dictionaries()[index].enabled;
    let mut action = None;
    for (label, at) in [
        (fl!("dictionary-insert-above"), index),
        (fl!("dictionary-insert-below"), index + 1),
    ] {
        let menu = ui.menu_button(label, |ui| draw_candidates(app, ui));
        if let Some(picked) = menu.inner.flatten() {
            action = Some(match picked {
                Some(name) => DictionaryAction::Insert(at, name),
                None => DictionaryAction::InsertFile(at),
            });
        }
    }
    ui.separator();
    let mut command = |ui: &mut Ui, possible, label, asked| {
        // Only the moves are ever disabled.
        let button = ActionButton::new(label).enabled(possible, fl!("dictionary-at-end"));
        if button.clicked(ui) {
            action = Some(asked);
        }
    };
    command(
        ui,
        true,
        fl!("dictionary-view-entries"),
        DictionaryAction::View(index),
    );
    if app
        .session
        .config()
        .can_rename(&app.session.dictionaries()[index].source)
    {
        command(
            ui,
            true,
            fl!("dictionary-rename"),
            DictionaryAction::Rename(index),
        );
    }
    let toggle = if enabled {
        fl!("dictionary-disable")
    } else {
        fl!("dictionary-enable")
    };
    command(ui, true, toggle, DictionaryAction::Enable(index, !enabled));
    let above = DictionaryAction::Move(index, index.saturating_sub(1));
    command(ui, index > 0, fl!("dictionary-move-up"), above);
    let below = DictionaryAction::Move(index, index + 1);
    command(ui, index < last, fl!("dictionary-move-down"), below);
    ui.separator();
    command(
        ui,
        true,
        fl!("dictionary-remove"),
        DictionaryAction::Remove(index),
    );
    action
}

/// Returns what the button to undo is about, for where nothing else tells it.
pub(super) fn last_edit(app: &App) -> String {
    match app.next_edit(false) {
        Some(edit) => fl!("edit-last", edit = edit),
        None => fl!("edit-none"),
    }
}

/// Draws the buttons that undo the last change of the dictionaries or their entries and do it
/// again, in a row from the right or from the left.
pub(super) fn draw_undo_buttons(app: &mut App, ui: &mut Ui, from_right: bool) {
    let mut buttons = [
        (fl!("edit-undo"), UNDO_SHORTCUT, false),
        (fl!("edit-redo"), REDO_SHORTCUT, true),
    ];
    if from_right {
        buttons.reverse();
    }
    for (label, shortcut, redo) in buttons {
        let edit = app.next_edit(redo);
        let shortcut = shortcut_text(ui.ctx(), &shortcut);
        let changed = edit.unwrap_or_default();
        let hint = if redo {
            fl!("edit-redo-hint", shortcut = shortcut, edit = changed)
        } else {
            fl!("edit-undo-hint", shortcut = shortcut, edit = changed)
        };
        let disabled = if app.loading().is_some() {
            while_reading()
        } else if redo {
            fl!("edit-redo-none")
        } else {
            fl!("edit-undo-none")
        };
        let button = ActionButton::new(label)
            .hint(hint)
            .enabled(edit.is_some(), disabled);
        if button.clicked(ui) {
            app.edit_again(redo);
        }
    }
}

/// Draws the buttons that change the entries or undo a change, and at their right the one that
/// shows the folder of the user, which is below them if it has no room there.
fn draw_controls(app: &mut App, ui: &mut Ui) {
    let least = button_text_width(ui, &fl!("dictionaries-folder-short"))
        + 2.0 * ui.spacing().button_padding.x;
    let row = ui.horizontal(|ui| {
        if ui.button(fl!("translation-add")).clicked() {
            app.ask_add_translation();
        }
        draw_undo_buttons(app, ui, false);
        let fits = least <= ui.available_width();
        if fits {
            from_right(ui, |ui| draw_folder_button(app, ui));
        }
        fits
    });
    if !row.inner {
        ui.horizontal(|ui| from_right(ui, |ui| draw_folder_button(app, ui)));
    }
}

/// Draws the button that creates a dictionary.
pub(super) fn draw_create_button(app: &mut App, ui: &mut Ui) {
    let create = ActionButton::new(fl!("dictionaries-new")).hint(fl!("dictionaries-new-hint"));
    if create.clicked(ui) {
        app.create_dictionary();
    }
}

/// Draws the button that shows the folder of the dictionaries of the user, with a shorter text if
/// there is little room.
fn draw_folder_button(app: &mut App, ui: &mut Ui) {
    let label = fl!("dictionaries-folder");
    let width = button_text_width(ui, &label) + 2.0 * ui.spacing().button_padding.x;
    let text = if width <= ui.available_width() {
        label.clone()
    } else {
        fl!("dictionaries-folder-short")
    };
    let open = ActionButton::new(text)
        .label(label)
        .hint(fl!("dictionaries-folder-hint"));
    if open.clicked(ui) {
        app.show_dictionaries_dir();
    }
}

/// Draws the button that adds dictionaries. Its list has those that Qlover finds by itself, which
/// stays open while the user checks those that the profile is to have, and an item to pick files.
fn draw_available_dictionaries(app: &mut App, ui: &mut Ui) {
    let button = ui.button(fl!("dictionaries-add"));
    let popup =
        egui::Popup::menu(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    popup.show(|ui| {
        show_frames(ui);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.spacing_mut().interact_size.y = ROW;
        ui.spacing_mut().item_spacing.y = DENSE_GAP;
        Frame::new().inner_margin(POPUP_MARGIN).show(ui, |ui| {
            let loads = app.loading().is_some();
            for (name, at) in app.session.available_dictionaries() {
                let mut on = at.is_some();
                let label = app.short_name(&name);
                let check = ui.add_enabled_ui(!loads, |ui| check_row(ui, &mut on, &label));
                let check = check.inner.on_disabled_hover_text(while_reading());
                if !check.changed() {
                    continue;
                }
                if let Some(index) = at {
                    app.change_dictionaries(DictionaryAction::Remove(index));
                } else {
                    app.add_dictionary(&name);
                }
            }
            ui.separator();
            ui.spacing_mut().button_padding = ui.ctx().global_style().spacing.button_padding;
            let open = ActionButton::new(fl!("dictionaries-open"))
                .hint(fl!("dictionaries-open-hint"))
                .enabled(!loads, while_reading());
            if open.clicked(ui) {
                ui.close();
                app.open_dictionaries();
            }
        });
    });
    button.on_hover_text(fl!("dictionaries-add-hint"));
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
