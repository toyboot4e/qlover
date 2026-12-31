//! Profiles in the settings.

use eframe::egui::{self, Align, Id, Key, Layout, Modifiers, RichText, Sense, TextEdit, Ui, vec2};

use super::widgets::{
    CARD_MARGIN, DENSE_GAP, ROW, Radio, confirm, entered, field_margin, focus_field, framed_field,
    next_row, paint_shown_row, palette, profile_label, set_label,
};
use crate::app::{App, NamedProfile, ProfileToName};

/// Why the buttons of the profiles are disabled while the user names a new one.
const NAME_FIRST: &str = "Name the new profile first";

/// Asks whether to remove the profile in use, over the rest of the window.
pub(super) fn draw_profile_removal(app: &mut App, ctx: &egui::Context) {
    if !app.removing_profile {
        return;
    }
    let title = format!("Remove {}?", app.session.profile_name());
    let answer = confirm(ctx, "remove profile", &title, "Remove", |ui| {
        ui.label("Its settings are lost. Its dictionary files stay.");
    });
    match answer {
        Some(true) => app.remove_profile(),
        Some(false) => app.removing_profile = false,
        None => {}
    }
}

/// Space at the end of the row of the profile in use for the button that renames it.
const RENAME_WIDTH: f32 = 76.0;

/// Height of that button, which leaves the color of the row around it.
const RENAME_HEIGHT: f32 = 22.0;

/// Width of the line where a dragged profile goes.
const DROP_LINE: f32 = 2.0;

/// Opacity of the color of the row under the pointer.
const ROW_HOVER: f32 = 0.08;

/// Position of the profile that the user drags to another place.
struct DraggedProfile(usize);

/// Draws the choice of the profile, and the controls to add one, rename it in its place, make it
/// the default, clone and remove it.
///
/// The row of the profile in use is filled, up to its settings if these are `beside` the list.
pub(super) fn draw_profiles(app: &mut App, ui: &mut Ui, beside: bool) {
    ui.spacing_mut().interact_size.y = ROW;
    let mut named = app.named_profile.take();
    let mut finished = None;
    let loads = app.loading().is_some();
    let config = app.session.config();
    let current = app.session.profile_name();
    let shown = app.shown_profile();
    let mut switch = None;
    let mut moved = None;
    let (mut add_new, mut add_copy) = (false, false);
    let names = config.profile_names();
    let is_new = |p: &NamedProfile| matches!(p.profile, ProfileToName::New { .. });
    let names_new = named.as_ref().is_some_and(is_new);
    let mut buttons = Vec::new();
    let default = config.profile_name(None);
    let (mut save, mut remove) = (false, false);
    ui.spacing_mut().item_spacing.y = DENSE_GAP;
    for (i, name) in names.iter().enumerate() {
        let is_shown = *name == shown;
        if is_shown {
            paint_shown_row(ui, beside);
        }
        let is_named = |p: &&mut NamedProfile| match &p.profile {
            ProfileToName::Old(old) => old == name,
            ProfileToName::New { .. } => false,
        };
        if let Some(profile) = named.as_mut().filter(is_named) {
            let (field, end) = draw_named_profile(ui, profile, loads);
            finished = finished.or(end);
            buttons.push(field);
            continue;
        }
        let row = next_row(ui);
        let end = if is_shown { RENAME_WIDTH } else { 0.0 };
        let size = vec2(ui.available_width() - end, ROW);
        let layout = Layout::left_to_right(Align::Center);
        let button = ui.allocate_ui_with_layout(size, layout, |ui| {
            draw_profile_button(ui, i, profile_label(app, name), is_shown, row)
        });
        let button = button.inner;
        let renames = is_shown && draw_rename_button(ui, row, names_new);
        if button.clicked() && *name != current {
            switch = Some((*name).to_owned());
        }
        // The first click may have started to switch to the profile, which blocks the second.
        let twice = loads
            && ui.input(|i| {
                let at = i.pointer.interact_pos();
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
                    && at.is_some_and(|at| button.rect.contains(at))
            });
        let by_key =
            button.has_focus() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F2));
        if renames || twice || by_key || button.double_clicked() || button.secondary_clicked() {
            named = Some(NamedProfile {
                profile: ProfileToName::Old((*name).to_owned()),
                typed: (*name).to_owned(),
                takes_focus: true,
            });
        }
        if button.has_focus() {
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::ALT, key));
            if pressed(Key::ArrowUp) {
                moved = i.checked_sub(1).map(|to| (i, to));
            } else if pressed(Key::ArrowDown) && i + 1 < names.len() {
                moved = Some((i, i + 1));
            }
        }
        buttons.push(button);
    }
    moved = moved.or(profile_dropped(ui, &buttons));
    let new = named.as_mut().filter(|p| is_new(p));
    if let Some(profile) = new {
        finished = finished.or(draw_named_profile(ui, profile, loads).1);
    }
    ui.add_space(6.0);
    // The new profile takes its name before anything else happens to the profiles.
    ui.add_enabled_ui(!names_new, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x *= 0.6;
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let text = |text| RichText::new(text).size(13.0);
            add_new = ui
                .button(text("+ New…").color(palette(ui).accent))
                .on_hover_text("Add a profile with the default settings")
                .on_disabled_hover_text(NAME_FIRST)
                .clicked();
            add_copy = ui
                .button(text("Clone…"))
                .on_hover_text(format!("Add a clone of {shown}"))
                .on_disabled_hover_text(NAME_FIRST)
                .clicked();
            remove = ui
                .add_enabled(names.len() > 1, egui::Button::new(text("Remove…")))
                .on_hover_text(format!("Remove {shown}"))
                .on_disabled_hover_text(if names_new {
                    NAME_FIRST
                } else {
                    "The only profile stays"
                })
                .clicked();
            save = ui
                .add_enabled(shown != default, egui::Button::new(text("Make default")))
                .on_hover_text(format!("Start Qlover with {shown}"))
                .on_disabled_hover_text(if names_new {
                    NAME_FIRST.to_owned()
                } else {
                    format!("Already the default: {shown}")
                })
                .clicked();
        });
    });
    let moved = moved.filter(|(from, to)| from != to && *from < names.len());
    let moved = moved.map(|(from, to)| (names[from].to_owned(), to));
    if let Some((name, to)) = moved {
        app.move_profile(&name, to);
        ui.memory_mut(|m| m.request_focus(buttons[to].id));
    }
    if save {
        app.save_default_profile();
    }
    if remove {
        app.removing_profile = true;
    }
    // It comes before a switch, whose result would replace the session without the change.
    if let (Some(profile), Some(end)) = (&mut named, finished) {
        let typed = profile.typed.trim();
        let retries = end == NamingEnd::Enter;
        let done = match &profile.profile {
            _ if end == NamingEnd::Cancel => true,
            ProfileToName::Old(name) if typed == name => true,
            ProfileToName::Old(name) => app.rename_profile(name, typed) || !retries,
            ProfileToName::New { .. } if typed.is_empty() => true,
            ProfileToName::New { copy } => {
                app.add_profile(typed, *copy, retries);
                false
            }
        };
        // A name that is taken can be corrected.
        profile.takes_focus = true;
        if done {
            named = None;
        }
    }
    app.named_profile = named;
    if let Some(name) = switch {
        app.switch_profile(&name);
    }
    if add_new || add_copy {
        app.ask_new_profile(add_copy);
    }
}

/// How the user ends naming a profile in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NamingEnd {
    /// By enter.
    Enter,
    /// By going elsewhere, which takes the name as enter does.
    Leave,
    /// By escape, or as the list went out of sight.
    Cancel,
}

/// Draws the text field in the place of a profile that the user names, which waits while the
/// session changes in another thread. Returns it with how the user ends it, if so.
fn draw_named_profile(
    ui: &mut Ui,
    profile: &mut NamedProfile,
    loads: bool,
) -> (egui::Response, Option<NamingEnd>) {
    let hint = match profile.profile {
        ProfileToName::Old(_) => "Profile name",
        ProfileToName::New { copy: false } => "Name of the new profile",
        ProfileToName::New { copy: true } => "Name of the clone",
    };
    let edit = TextEdit::singleline(&mut profile.typed).hint_text(hint);
    let (margin, width) = (field_margin(ui), ui.available_width());
    let field = framed_field(ui, "named profile", edit, margin, width);
    set_label(ui, &field, "Profile name");
    let field = field.on_hover_text("Profile name");
    if loads {
        // It cannot have the focus yet.
        profile.takes_focus = true;
        return (field, None);
    }
    if std::mem::take(&mut profile.takes_focus) {
        focus_field(ui, &field, &profile.typed);
        return (field, None);
    }
    let end = if entered(ui, &field) {
        Some(NamingEnd::Enter)
    } else if field.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape)) {
        Some(NamingEnd::Leave)
    } else {
        (!field.has_focus()).then_some(NamingEnd::Cancel)
    };
    (field, end)
}

/// Draws the button that renames the profile in use, at the end of its row. Returns whether the
/// user clicks it.
fn draw_rename_button(ui: &mut Ui, row: egui::Rect, names_new: bool) -> bool {
    let inside = row.shrink2(vec2(CARD_MARGIN, 0.0));
    let layout = Layout::right_to_left(Align::Center);
    let mut end = ui.new_child(egui::UiBuilder::new().max_rect(inside).layout(layout));
    end.spacing_mut().interact_size.y = RENAME_HEIGHT;
    end.spacing_mut().button_padding = vec2(6.0, 2.0);
    let text = RichText::new("Rename…").size(13.0);
    end.add_enabled(!names_new, egui::Button::new(text))
        .on_disabled_hover_text(NAME_FIRST)
        .clicked()
}

/// Draws the choice of a profile by its index, which follows the pointer while it is dragged. All
/// of its row can be clicked.
fn draw_profile_button(
    ui: &mut Ui,
    index: usize,
    label: String,
    selected: bool,
    row: egui::Rect,
) -> egui::Response {
    let new = |label: String| Radio {
        sense: Sense::click_and_drag(),
        // The focus stays at its place in the list, whichever is selected.
        id: Some(Id::unique(("profile", index))),
        ..Radio::new(selected, label)
    };
    let button = ui.add(new(label.clone()));
    let place = button.rect.min;
    let button = ui.interact(row, button.id, button.sense);
    if button.hovered() && !selected {
        let color = palette(ui).hover.gamma_multiply(ROW_HOVER);
        ui.painter().rect_filled(row, 0.0, color);
    }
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
            .show(ui.ctx(), |ui| ui.add(Radio::new(selected, label)));
    }
    button.on_hover_text(
        "Double-click it or press F2 to rename it; drag it, or press Alt and up or down, to move it",
    )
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
