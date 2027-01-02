//! Keymaps in the settings.

use eframe::egui::{self, Align2, FontId, RichText, Sense, Ui, pos2, vec2};
use qlover::{
    config::SystemSource,
    input::Machine,
    model::{
        board::{KEY, Place, key_places},
        keymap::DeviceKeys,
        keys::LetterWithSide,
    },
    session::SystemKeymaps,
};

use super::{
    board::paint_key,
    widgets::{
        ActionButton, DENSE_GAP, MAX_KEY, ROW, button_text_width, choice_name, confirm, draw_items,
        draw_section_line, drop_down_row, from_right, palette, section_title, set_label,
        show_frames,
    },
};
use crate::{
    app::App,
    i18n::{fl, names},
};

/// Least size of a button that picks the steno key of a key, about that of the keys of the keymap.
const KEY_CHOICE: egui::Vec2 = egui::Vec2::splat(40.0);

/// Size of the names on these buttons, about that on the keys of the keymap.
const KEY_CHOICE_TEXT: f32 = 17.0;

/// Strength of the color behind the default one of these buttons.
const DEFAULT_FILL: f32 = 0.25;

/// Least space between the list of the systems and the button beside it.
const RESET_GAP: f32 = 20.0;

/// Buttons in a row of the steno keys to pick from.
const KEY_CHOICES: f32 = 7.0;

/// Draws one of the steno keys to choose among, which looks like a button even if it is not
/// selected. The default has a background of its own until it is selected.
fn choice<'a>(
    ui: &mut Ui,
    selected: bool,
    is_default: bool,
    text: impl egui::IntoAtoms<'a>,
) -> egui::Response {
    let mut button = egui::Button::selectable(selected, text)
        .frame_when_inactive(true)
        .min_size(KEY_CHOICE);
    if is_default && !selected {
        // The accent is that of the selected one.
        button = button.fill(palette(ui).waiting.gamma_multiply(DEFAULT_FILL));
    }
    ui.add(button)
}

/// Draws the list of the protocols whose keymap shows, which changes nothing by itself.
fn draw_keymap_machine(app: &mut App, ui: &mut Ui, shown: Machine) {
    drop_down_row(
        ui,
        &fl!("keymap-protocol"),
        0.0,
        names::machine(shown),
        |ui| {
            draw_items(ui, |ui, items| {
                for machine in Machine::ALL {
                    if items.draw(ui, machine == shown, names::machine(machine)) {
                        app.keymap_machine = Some(machine);
                    }
                }
            });
        },
    );
}

/// Returns the name of a system in the list, which tells the one of the profile and whether it
/// could not be read.
fn keymap_system_name(app: &App, system: &SystemSource) -> String {
    if system != app.session.system_name() {
        return system.to_string();
    }
    match app.session.system_problem() {
        Some((status, _)) => fl!(
            "keymap-in-use-problem",
            system = system.to_string(),
            status = status
        ),
        None => fl!("keymap-in-use", system = system.to_string()),
    }
}

/// Draws the list of the systems whose keymaps show, after its name in a width at least.
fn draw_keymap_system(app: &mut App, ui: &mut Ui, name_width: f32) {
    let shown = app.shown_keymaps().system().clone();
    let mut picked = None;
    let selected = keymap_system_name(app, &shown);
    drop_down_row(ui, &fl!("keymap-system"), name_width, selected, |ui| {
        draw_items(ui, |ui, items| {
            for system in app.session.systems() {
                if items.draw(ui, system == shown, keymap_system_name(app, &system)) {
                    picked = Some(system);
                }
            }
        });
    });
    if let Some(system) = picked.filter(|system| *system != shown) {
        app.show_keymaps_of(&system);
    }
}

/// Draws the button to go back to the keys of the system.
fn draw_reset_button(app: &mut App, ui: &mut Ui, machine: Machine) {
    let changed = app.shown_keymaps().is_changed(machine);
    let reset = ActionButton::new(fl!("keymap-reset"))
        .hint(fl!("keymap-reset-hint"))
        .enabled(changed, fl!("keymap-unchanged"));
    if reset.clicked(ui) {
        app.resetting_keymap = Some(machine);
    }
}

/// Draws the lists of what to show the keys of, from the device to the system below it, and at the
/// right of the system the button to go back to its keys.
fn draw_keymap_lists(app: &mut App, ui: &mut Ui, machine: Machine, has_reset: bool) {
    let name_width = button_text_width(ui, &fl!("keymap-protocol"));
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, DENSE_GAP);
    ui.horizontal(|ui| draw_keymap_machine(app, ui, machine));
    ui.spacing_mut().item_spacing.y = gap;
    ui.horizontal(|ui| {
        let reset = if has_reset {
            RESET_GAP
                + button_text_width(ui, &fl!("keymap-reset"))
                + 2.0 * ui.spacing().button_padding.x
        } else {
            0.0
        };
        let left = ui.available_width() - reset;
        ui.scope(|ui| {
            ui.set_max_width(left);
            draw_keymap_system(app, ui, name_width);
        });
        if has_reset {
            from_right(ui, |ui| draw_reset_button(app, ui, machine));
        }
    });
}

/// Draws the keys of a device with the steno keys that they press, which a click changes.
pub(super) fn draw_keymap(app: &mut App, ui: &mut Ui) {
    let machine = app
        .keymap_machine
        .or(app.last_keys.map(|(machine, _)| machine))
        .unwrap_or_default();
    let has_keymaps = app.other_keymaps.is_some() || app.session.has_system();
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = ROW;
        draw_keymap_lists(app, ui, machine, has_keymaps);
        if !has_keymaps {
            ui.weak(fl!("keymap-no-system"));
            return;
        }
        ui.horizontal(|ui| {
            ui.set_min_height(ROW);
            let system = app.shown_keymaps().system();
            let title = fl!(
                "keymap-title",
                machine = names::machine(machine),
                system = system.to_string()
            );
            ui.add(egui::Label::new(section_title(ui, &title)).truncate());
        });
        draw_section_line(ui);
    });
    if !has_keymaps {
        return;
    }
    let keymaps = app.shown_keymaps().clone();
    let places = key_places(machine);
    let edge = |of: fn(&Place) -> u16| places.iter().map(|(_, p)| of(p)).max().unwrap_or(0);
    let keys = |n: u16| f32::from(n) / f32::from(KEY);
    let columns = keys(edge(|p| p.x + p.width)).max(1.0);
    let rows = keys(edge(|p| p.y + p.height));
    let unit = (ui.available_width() / columns).min(MAX_KEY);
    let size = vec2(ui.available_width(), unit * rows);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let left = area.center().x - unit * columns / 2.0;
    let held = app.last_keys.filter(|(of, _)| *of == machine);
    let device_keys = keymaps.device_keys(machine);
    let mut picked = None;
    for (bit, place) in places {
        let min = pos2(
            left + unit * keys(place.x),
            area.top() + unit * keys(place.y),
        );
        let size = unit * vec2(keys(place.width), keys(place.height));
        let key_area = egui::Rect::from_min_size(min, size).shrink(unit * 0.06);
        let is_held = held.is_some_and(|(_, bits)| bits & (1 << bit) != 0);
        if let Some(key) = draw_mapped_key(&keymaps, ui, &device_keys, bit, key_area, unit, is_held)
        {
            picked = Some((bit, key));
        }
    }
    if let Some((bit, key)) = picked {
        app.set_key(keymaps.system().clone(), machine, bit, key);
    }
}

/// Draws a key of a device with its name and the steno key that it presses, with a dot if that is
/// not the one of the system, and returns another steno key, or none, if the user picks that from
/// its menu.
fn draw_mapped_key(
    keymaps: &SystemKeymaps,
    ui: &mut Ui,
    device_keys: &DeviceKeys,
    bit: usize,
    area: egui::Rect,
    unit: f32,
    lit: bool,
) -> Option<Option<LetterWithSide>> {
    let colors = palette(ui);
    let machine = device_keys.machine();
    let name = machine.key_name(bit)?;
    let current = device_keys.get(bit);
    let pressed = current.map(|key| key.to_string());
    let of_system = keymaps.system_keys(machine).get(bit);
    let is_changed = of_system != current;
    let key_or_nothing = |key: Option<LetterWithSide>| {
        key.map_or_else(|| fl!("keymap-nothing"), |key| key.to_string())
    };
    let label = if is_changed {
        fl!(
            "keymap-key-changed",
            name = name.as_str(),
            pressed = key_or_nothing(current),
            default = key_or_nothing(of_system)
        )
    } else {
        fl!(
            "keymap-key",
            name = name.as_str(),
            pressed = key_or_nothing(current)
        )
    };
    let key = ui.interact(area, ui.scope_id().with((machine, bit)), Sense::click());
    key.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let face = paint_key(ui, area, unit, f32::from(u8::from(lit)));
    let is_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&key));
    let outline = if key.has_focus() {
        Some(colors.focus)
    } else if is_open {
        Some(colors.accent)
    } else {
        key.hovered().then_some(colors.hover)
    };
    if let Some(color) = outline {
        let outline = (1.0, color);
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(face, unit * 0.16, outline, inside);
    }
    let (weak, strong) = if lit {
        (colors.on_accent, colors.on_accent)
    } else {
        (colors.weak, ui.visuals().strong_text_color())
    };
    if is_changed {
        let dot = if lit { colors.on_accent } else { colors.accent };
        let center = face.right_top() + vec2(-unit * 0.17, unit * 0.17);
        ui.painter().circle_filled(center, unit * 0.08, dot);
    }
    ui.painter().text(
        face.min + vec2(unit * 0.1, unit * 0.04),
        Align2::LEFT_TOP,
        &name,
        FontId::proportional(unit * 0.24),
        weak,
    );
    ui.painter().text(
        face.center() + vec2(0.0, unit * 0.12),
        Align2::CENTER_CENTER,
        pressed.unwrap_or_default(),
        FontId::proportional(unit * 0.38),
        strong,
    );
    let mut picked = None;
    egui::Popup::menu(&key).show(|ui| {
        let gap = 4.0;
        ui.set_max_width(KEY_CHOICES * (KEY_CHOICE.x + gap) - gap);
        show_frames(ui);
        ui.spacing_mut().button_padding = egui::Vec2::splat(2.0);
        ui.spacing_mut().interact_size.y = ROW;
        ui.spacing_mut().item_spacing = egui::Vec2::splat(gap);
        ui.weak(fl!(
            "keymap-pick",
            machine = names::machine(machine),
            name = name.as_str()
        ));
        ui.horizontal_wrapped(|ui| {
            let steno_keys = keymaps.layout().keys.iter().copied().map(Some);
            for key in steno_keys.chain([None]) {
                let text = key.map_or_else(|| fl!("keymap-pick-nothing"), |key| key.to_string());
                let is_default = key == of_system;
                let name = choice_name(text.clone(), is_default);
                let text = RichText::new(text).size(KEY_CHOICE_TEXT);
                // The names of the keys fit in squares, and a word needs space around it.
                ui.spacing_mut().button_padding.x = if key.is_some() { 2.0 } else { 8.0 };
                let mut button = choice(ui, key == current, is_default, text);
                set_label(ui, &button, &name);
                if is_default {
                    button = button.on_hover_text(fl!("keymap-pick-default"));
                }
                if button.clicked() {
                    picked = Some(key).filter(|key| *key != current);
                    ui.close();
                }
            }
        });
    });
    picked
}

/// Asks whether to give up the changes of a keymap, over the rest of the window.
pub(super) fn draw_keymap_reset(app: &mut App, ctx: &egui::Context) {
    let Some(machine) = app.resetting_keymap else {
        return;
    };
    let title = fl!("keymap-reset-title", machine = names::machine(machine));
    let system = app.shown_keymaps().system();
    let lost = fl!("keymap-reset-text", system = system.to_string());
    let answer = confirm(
        ctx,
        "reset keymap",
        &title,
        &fl!("keymap-reset-confirm"),
        |ui| {
            ui.label(lost);
        },
    );
    match answer {
        Some(true) => app.reset_keymap(machine),
        Some(false) => app.resetting_keymap = None,
        None => {}
    }
}
