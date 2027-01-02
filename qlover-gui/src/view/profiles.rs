//! Profiles in the settings.

use eframe::egui::{self, Align, Id, Key, Layout, Modifiers, Sense, TextEdit, Ui, vec2};

use super::widgets::{
    ActionButton, CARD_MARGIN, DENSE_GAP, ROW, Radio, button_text_width, confirm, draw_error,
    field_margin, focus_field, focus_stroke, framed_field, light_edge_row, naming_end, next_row,
    paint_shown_row, palette, set_label,
};
use crate::{
    app::{App, NamedProfile, NamingEnd, ProfileToName},
    i18n::fl,
};

/// Asks whether to remove the profile in use, over the rest of the window.
pub(super) fn draw_profile_removal(app: &mut App, ctx: &egui::Context) {
    if !app.removing_profile {
        return;
    }
    let title = fl!("profile-removal-title", name = app.session.profile_name());
    let answer = confirm(
        ctx,
        "remove profile",
        &title,
        &fl!("profile-removal-confirm"),
        |ui| {
            ui.label(fl!("profile-removal-text"));
        },
    );
    match answer {
        Some(true) => app.remove_profile(),
        Some(false) => app.removing_profile = false,
        None => {}
    }
}

/// Width of the line where a dragged profile goes.
const DROP_LINE: f32 = 2.0;

/// Position of the profile that the user drags to another place.
struct DraggedProfile(usize);

/// What the user asks for in the list of the profiles or by the buttons below it.
enum ProfilesAction {
    /// Switch to a profile.
    Switch(String),
    /// Rename a profile.
    Rename(String),
    /// Move a profile to an index.
    Move(String, usize),
    /// Add a profile.
    New,
    /// Add a copy of the profile in use.
    Clone,
    /// Remove the profile in use.
    Remove,
    /// Make the profile in use the default one.
    MakeDefault,
}

/// Returns the identity of the choice of a profile, given its index. The focus stays at its place
/// in the list, whichever is selected.
fn choice_id(index: usize) -> Id {
    Id::unique(("profile", index))
}

/// Draws the choice of the profile, and the controls to add one, rename it in its place, make it
/// the default, clone and remove it.
///
/// The row of the profile in use is filled, up to its settings if these are `beside` the list.
pub(super) fn draw_profiles(app: &mut App, ui: &mut Ui, beside: bool) {
    ui.spacing_mut().interact_size.y = ROW;
    ui.spacing_mut().item_spacing.y = DENSE_GAP;
    let mut named = app.named_profile.take();
    let names_new = named.as_ref().is_some_and(is_new);
    let (end, in_list) = draw_profile_rows(app, ui, &mut named, beside);
    ui.add_space(6.0);
    let below = draw_profile_buttons(app, ui, names_new);
    app.named_profile = named;
    // It comes before a switch, whose result would replace the session without the change.
    if let Some(end) = end {
        app.end_naming(end);
    }
    match below.or(in_list) {
        Some(ProfilesAction::Switch(name)) => app.switch_profile(&name),
        Some(ProfilesAction::Rename(name)) => app.ask_rename_profile(name),
        Some(ProfilesAction::Move(name, to)) => {
            app.move_profile(&name, to);
            ui.memory_mut(|m| m.request_focus(choice_id(to)));
        }
        Some(ProfilesAction::New) => app.ask_new_profile(),
        Some(ProfilesAction::Clone) => app.clone_profile(),
        Some(ProfilesAction::Remove) => app.ask_remove_profile(),
        Some(ProfilesAction::MakeDefault) => app.save_default_profile(),
        None => {}
    }
}

/// Returns whether the profile that the user names is only added after that.
fn is_new(named: &NamedProfile) -> bool {
    named.profile == ProfileToName::New
}

/// Draws the profiles, with a text field in the place of the one that the user names. Returns how
/// the user ends the naming, if so, and what else they ask for.
fn draw_profile_rows(
    app: &App,
    ui: &mut Ui,
    named: &mut Option<NamedProfile>,
    beside: bool,
) -> (Option<NamingEnd>, Option<ProfilesAction>) {
    let names = app.session.config().profile_names();
    let shown = app.shown_profile();
    let names_new = named.as_ref().is_some_and(is_new);
    let (mut end, mut action) = (None, None);
    let mut rows = Vec::new();
    for (i, name) in names.iter().enumerate() {
        if *name == shown {
            paint_shown_row(ui, beside);
        }
        let is_named =
            |p: &&mut NamedProfile| matches!(&p.profile, ProfileToName::Old(old) if old == name);
        if let Some(profile) = named.as_mut().filter(is_named) {
            let (field, ended) = draw_named_profile(app, ui, profile);
            end = ended;
            rows.push(field);
        } else {
            let (row, asked) = draw_profile_row(app, ui, (i, &names), names_new);
            action = asked.or(action);
            rows.push(row);
        }
    }
    if let Some((from, to)) = profile_dropped(ui, &rows)
        && from != to
        && let Some(name) = names.get(from)
    {
        action = Some(ProfilesAction::Move((*name).to_owned(), to));
    }
    if let Some(profile) = named.as_mut().filter(|p| is_new(p)) {
        end = draw_named_profile(app, ui, profile).1;
    }
    (end, action)
}

/// Draws the row of a profile, given its index among all. Returns its choice and what the user asks
/// for.
fn draw_profile_row(
    app: &App,
    ui: &mut Ui,
    (index, names): (usize, &[&str]),
    names_new: bool,
) -> (egui::Response, Option<ProfilesAction>) {
    let name = names[index];
    let is_shown = name == app.shown_profile();
    let row = next_row(ui);
    let end = if is_shown {
        let spacing = ui.spacing();
        let around = 2.0 * spacing.button_padding.x + spacing.item_spacing.x;
        button_text_width(ui, &fl!("profile-rename")) + around
    } else {
        0.0
    };
    let size = vec2(ui.available_width() - end, ROW);
    let layout = Layout::left_to_right(Align::Center);
    let button = ui.allocate_ui_with_layout(size, layout, |ui| {
        let is_default = app.session.config().profile_name(None) == name;
        draw_profile_button(ui, index, (name, is_default), is_shown, row)
    });
    let button = button.inner;
    let mut renames = is_shown && draw_rename_button(ui, row, names_new);
    renames |= button.double_clicked() || button.secondary_clicked();
    let mut to = None;
    if button.has_focus() {
        let pressed = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
        renames |= pressed(Modifiers::NONE, Key::F2);
        if pressed(Modifiers::ALT, Key::ArrowUp) {
            to = index.checked_sub(1);
        } else if pressed(Modifiers::ALT, Key::ArrowDown) {
            to = Some(index + 1).filter(|to| *to < names.len());
        }
    }
    let name = || name.to_owned();
    let action = if renames {
        Some(ProfilesAction::Rename(name()))
    } else if let Some(to) = to {
        Some(ProfilesAction::Move(name(), to))
    } else {
        (button.clicked() && !is_shown).then(|| ProfilesAction::Switch(name()))
    };
    (button, action)
}

/// Draws the buttons below the profiles, and returns what the user asks for. A new profile takes
/// its name before anything else happens to the profiles.
fn draw_profile_buttons(app: &App, ui: &mut Ui, names_new: bool) -> Option<ProfilesAction> {
    let config = app.session.config();
    let shown = app.shown_profile();
    let is_only = config.profile_names().len() < 2;
    let is_default = shown == config.profile_name(None);
    let buttons = [
        (
            ProfilesAction::New,
            fl!("profile-new"),
            fl!("profile-new-hint"),
            None,
        ),
        (
            ProfilesAction::Clone,
            fl!("profile-clone"),
            fl!("profile-clone-hint", name = shown),
            None,
        ),
        (
            ProfilesAction::Remove,
            fl!("profile-remove"),
            fl!("profile-remove-hint", name = shown),
            is_only.then(|| fl!("profile-remove-only")),
        ),
        (
            ProfilesAction::MakeDefault,
            fl!("profile-make-default"),
            fl!("profile-make-default-hint", name = shown),
            is_default.then(|| fl!("profile-is-default", name = shown)),
        ),
    ];
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.y = ui.spacing().item_spacing.x;
        for (asked, text, hint, problem) in buttons {
            let problem = if names_new {
                Some(fl!("profile-name-first"))
            } else {
                problem
            };
            let possible = problem.is_none();
            let button = ActionButton::new(text)
                .hint(hint)
                .enabled(possible, problem.unwrap_or_default());
            if button.clicked(ui) {
                action = Some(asked);
            }
        }
    });
    action
}

/// Draws the text field in the place of a profile that the user names, with why it cannot
/// have the name that they typed. Returns the field with how the user ends it, if so.
fn draw_named_profile(
    app: &App,
    ui: &mut Ui,
    profile: &mut NamedProfile,
) -> (egui::Response, Option<NamingEnd>) {
    let hint = match profile.profile {
        ProfileToName::Old(_) => fl!("profile-name"),
        ProfileToName::New => fl!("profile-new-name"),
    };
    let problem = app.naming_problem(profile);
    let edit = TextEdit::singleline(&mut profile.typed).hint_text(hint);
    let edit = if problem.is_some() {
        edit.return_key(None)
    } else {
        edit
    };
    let (margin, width) = (field_margin(ui), ui.available_width());
    let field = framed_field(ui, "named profile", edit, margin, width);
    set_label(ui, &field, &fl!("profile-name"));
    if let Some(problem) = problem {
        let stroke = egui::Stroke {
            color: palette(ui).bad,
            ..focus_stroke(ui)
        };
        let corner = ui.visuals().widgets.active.corner_radius;
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(field.rect, corner, stroke, inside);
        draw_error(ui, &problem);
    }
    if std::mem::take(&mut profile.takes_focus) {
        focus_field(ui, &field, &profile.typed);
        return (field, None);
    }
    let end = naming_end(ui, &field);
    (field, end)
}

/// Draws the button that renames the profile in use, at the end of its row. Returns whether the
/// user clicks it.
fn draw_rename_button(ui: &mut Ui, row: egui::Rect, names_new: bool) -> bool {
    let inside = row.shrink2(vec2(CARD_MARGIN, 0.0));
    let layout = Layout::right_to_left(Align::Center);
    let mut end = ui.new_child(egui::UiBuilder::new().max_rect(inside).layout(layout));
    ActionButton::new(fl!("profile-rename"))
        .enabled(!names_new, fl!("profile-name-first"))
        .clicked(&mut end)
}

/// Draws the choice of a profile by its index, with a note if it is the default one, which follows
/// the pointer while it is dragged. All of its row can be clicked.
fn draw_profile_button(
    ui: &mut Ui,
    index: usize,
    (name, is_default): (&str, bool),
    selected: bool,
    row: egui::Rect,
) -> egui::Response {
    let new = || Radio {
        note: if is_default {
            fl!("choice-default", name = "")
        } else {
            String::new()
        },
        ..Radio::new(selected, name)
    };
    let behind = ui.painter().add(egui::Shape::Noop);
    let button = ui.add(Radio {
        sense: Sense::click_and_drag(),
        id: Some(choice_id(index)),
        ..new()
    });
    let place = button.rect.min;
    let button = ui.interact(row, button.id, button.sense);
    light_edge_row(ui, behind, &button, !selected);
    button.dnd_set_drag_payload(DraggedProfile(index));
    if button.dragged()
        && let Some((at, from)) =
            ui.input(|i| Some((i.pointer.interact_pos()?, i.pointer.press_origin()?)))
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        egui::Area::new(Id::unique("dragged profile"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .fixed_pos(place + (at - from))
            .show(ui.ctx(), |ui| ui.add(new()));
    }
    button
}

/// Draws a line between the profiles where the dragged one would go, which takes the place of the
/// nearest to the pointer.
///
/// Returns the places to move it from and to once it is dropped.
fn profile_dropped(ui: &Ui, buttons: &[egui::Response]) -> Option<(usize, usize)> {
    let from = egui::DragAndDrop::payload::<DraggedProfile>(ui.ctx())?.0;
    let at = ui.input(|i| i.pointer.interact_pos())?;
    let distance = |i: &usize| (buttons[*i].rect.center().y - at.y).abs();
    let to = (0..buttons.len()).min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    if to != from {
        let row = buttons[to].rect;
        // The others move up or down to where the dragged one was.
        let between = if to > from {
            row.bottom() + DENSE_GAP / 2.0
        } else {
            row.top() - DENSE_GAP / 2.0
        };
        let stroke = (DROP_LINE, palette(ui).accent);
        ui.painter().hline(row.x_range(), between, stroke);
    }
    ui.input(|i| i.pointer.any_released()).then_some((from, to))
}
