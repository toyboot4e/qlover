//! Bar at the top of the window, with the lists that drop down from it.

use eframe::egui::{
    self, Align, Align2, Color32, Frame, Layout, Margin, RichText, Sense, Ui,
    containers::menu::{MenuButton, MenuConfig},
    text::{LayoutJob, TextFormat},
    vec2,
};
use qlover::input::{self, DeviceRow, DeviceStatus, Health};

use super::widgets::{
    BAR_MARGIN, DENSE_GAP, DENSE_ROW, LIST_WIDTH, ROW, SETTINGS_SHORTCUT, capitalized, draw_items,
    draw_link, is_macos, palette, profile_label, set_label, show_frames, tab_name, tab_padding,
};
use crate::app::{App, SettingsPage};

/// Space that the connection has at least in a wide bar, which cuts longer ones.
const STATUS_WIDTH: f32 = 130.0;

/// Width of the dot that stands for the connection.
const DOT: f32 = 10.0;

/// Width of that dot without the name.
const LONE_DOT: f32 = 14.0;

/// Width of the button with that dot alone, which is to be easy to click.
const DOT_BUTTON: f32 = 44.0;

/// Space between that dot and the name of what is connected.
const DOT_GAP: f32 = 6.0;

/// Space that a missing permission has at least in a narrow bar.
const PERMISSION_WIDTH: f32 = 76.0;

/// Narrowest that the list of the profiles gets.
const MIN_PROFILE: f32 = 60.0;

/// Width of the buttons that macOS draws over the bar to close, minimize and zoom the window.
const WINDOW_BUTTONS: f32 = 68.0;

/// Space above that row on macOS, where it centers on the buttons of the window, which are near its
/// top.
const MACOS_BAR_TOP: f32 = 4.0;

/// Space before a device, which tells it from its kind above.
const INDENT: f32 = 14.0;

/// Moves the window as the user drags the bar, and zooms it on a double click.
pub(super) fn act_as_title_bar(ctx: &egui::Context, bar: &egui::Response) {
    if bar.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if bar.double_clicked() {
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
}

/// Returns the space above the row of the bar.
pub(super) fn bar_top(ctx: &egui::Context) -> f32 {
    if is_macos(ctx) {
        MACOS_BAR_TOP
    } else {
        BAR_MARGIN
    }
}

/// Returns the space that the buttons of the window take at the left of the bar.
fn window_buttons(ctx: &egui::Context) -> f32 {
    let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
    if is_macos(ctx) && !fullscreen {
        WINDOW_BUTTONS
    } else {
        0.0
    }
}

/// Draws what the user most often changes, and the connection, on one line however narrow it is.
///
/// While the settings show, their pages are beside the button that closes them. If there is no room
/// for all, they replace the rest, most of which the settings have too.
pub(super) fn draw_bar(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().interact_size.y = ROW;
    let id = ui.scope_id().with("widths");
    // As they were last drawn: the list of the profiles, the switch and the button of the settings.
    let last = ui.data(|d| d.get_temp::<[f32; 3]>(id)).unwrap_or_default();
    let [profile, output, settings] = last;
    let mut widths = last;
    let gap = ui.spacing().item_spacing.x;
    let buttons = window_buttons(ui.ctx());
    let start = if buttons > 0.0 { buttons + gap } else { 0.0 };
    let line = ui.available_width();
    let rest = line - start - output - settings - 3.0 * gap;
    let least = if hides_permission(app) {
        PERMISSION_WIDTH
    } else {
        DOT_BUTTON
    };
    // A long name takes what the others leave, but does not hide the connection.
    let widest = (rest - STATUS_WIDTH).max(LIST_WIDTH.min(rest - least));
    let widest = widest.max(MIN_PROFILE);
    let padding = tab_padding(line);
    let pages = page_tabs_width(ui, padding);
    let all_fit = profile + least + gap + pages <= rest;
    ui.horizontal(|ui| {
        if buttons > 0.0 {
            ui.add_space(buttons);
        }
        let draw_pages = |app: &mut App, ui: &mut Ui| {
            // They fill the bar from its top to its bottom, with their names level with the rest.
            let (row, _) = ui.allocate_exact_size(vec2(pages, ROW), Sense::hover());
            let top = bar_top(ui.ctx());
            let area = egui::UiBuilder::new()
                .max_rect(row.expand2(vec2(0.0, top)))
                .layout(Layout::left_to_right(Align::Center));
            let mut tabs = ui.new_child(area);
            tabs.spacing_mut().button_padding = vec2(padding, 0.0);
            tabs.spacing_mut().item_spacing.x = 0.0;
            tabs.spacing_mut().interact_size.y = ROW + 2.0 * top;
            draw_page_tabs(app, &mut tabs, BAR_MARGIN - top);
        };
        let only_pages = app.show_settings && !all_fit;
        if only_pages {
            draw_pages(app, ui);
        } else {
            let list = ui.horizontal(|ui| {
                ui.set_max_width(widest);
                ui.spacing_mut().combo_width = LIST_WIDTH.min(widest);
                draw_profile_list(app, ui);
            });
            widths[0] = list.response.rect.width();
            let switch = ui.horizontal(|ui| draw_output_switch(app, ui));
            widths[1] = switch.response.rect.width();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            widths[2] = draw_settings_button(app, ui).rect.width();
            if only_pages {
                return;
            }
            if app.show_settings && all_fit {
                draw_pages(app, ui);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                draw_status(app, ui);
            });
        });
    });
    if widths.iter().zip(last).any(|(a, b)| (a - b).abs() >= 1.0) {
        ui.data_mut(|d| d.insert_temp(id, widths));
        ui.ctx()
            .request_discard("the bar was laid out for other widths");
    }
}

/// Returns the width of the tabs of the settings, given the padding at each side of a name.
fn page_tabs_width(ui: &Ui, padding: f32) -> f32 {
    let width = |page: SettingsPage| {
        let wrap = Some(egui::TextWrapMode::Extend);
        let name = egui::WidgetText::from(page.label());
        let name = name.into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Button);
        name.size().x + 2.0 * padding
    };
    SettingsPage::ALL.map(width).iter().sum::<f32>().ceil()
}

/// Lets a control of the bar be clicked from the top of the bar to its bottom, as the tabs are.
fn fill_bar(ui: &Ui, control: &egui::Response) {
    let mut area = control.rect;
    let row = egui::Rangef::point(area.center().y).expand(ROW / 2.0);
    area.min.y = row.min - bar_top(ui.ctx());
    area.max.y = row.max + BAR_MARGIN;
    // The area that a widget was last given is the one that it is clicked in.
    ui.interact(area, control.id, control.sense);
}

/// Draws the names of the pages of the settings, whose tabs go on `below` their row.
fn draw_page_tabs(app: &mut App, ui: &mut Ui, below: f32) {
    for page in SettingsPage::ALL {
        if tab_name(ui, page == app.settings_page, false, below, page.label()).clicked() {
            app.settings_page = page;
        }
    }
}

/// Draws the button that shows the settings, and has a cross to close them while they show.
fn draw_settings_button(app: &mut App, ui: &mut Ui) -> egui::Response {
    let (name, open_name) = ("Settings", "Settings ×");
    let wrap = Some(egui::TextWrapMode::Extend);
    let widest = egui::WidgetText::from(open_name);
    let widest = widest.into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Button);
    // It keeps its width, so that nothing moves.
    let width = widest.size().x + 2.0 * ui.spacing().button_padding.x;
    let (text, does) = if app.show_settings {
        (open_name, "Close")
    } else {
        (name, "Show")
    };
    let button = egui::Button::selectable(app.show_settings, text)
        .frame_when_inactive(true)
        .min_size(vec2(width.ceil(), 0.0));
    let button = ui.add(button);
    fill_bar(ui, &button);
    set_label(ui, &button, name);
    let shortcut = ui.ctx().format_shortcut(&SETTINGS_SHORTCUT);
    let button = button.on_hover_text(format!("{does} the settings ({shortcut})"));
    if button.clicked() {
        app.show_settings = !app.show_settings;
    }
    button
}

/// Draws the switch of the output.
fn draw_output_switch(app: &mut App, ui: &mut Ui) {
    let mut output = app.output_enabled;
    let label = RichText::new("Steno");
    let label = if output {
        label
    } else {
        label.color(palette(ui).waiting)
    };
    let switch = ui.checkbox(&mut output, label);
    fill_bar(ui, &switch);
    let switch =
        switch.on_hover_text("On: your strokes type text. Off: they only show in this window.");
    if switch.changed() {
        app.set_output(output);
    }
}

/// Returns whether a permission is missing whose advice the user hid, which only the bar tells.
fn hides_permission(app: &App) -> bool {
    !app.missing_permissions().is_empty() && app.shown_permissions().is_empty()
}

/// Returns the width of a button in the bar with a text after a dot.
fn status_width(ui: &Ui, text: &str) -> f32 {
    let wrap = Some(egui::TextWrapMode::Extend);
    let text = egui::WidgetText::from(text);
    let text = text.into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Button);
    (DOT + DOT_GAP + text.size().x + 2.0 * ui.spacing().button_padding.x).ceil()
}

/// Returns the color of how well devices work, or of one that is not read.
fn health_color(ui: &Ui, health: Option<Health>) -> Color32 {
    let colors = palette(ui);
    match health {
        Some(Health::Connected) => colors.good,
        Some(Health::Waiting) => colors.waiting,
        Some(Health::Failed) => colors.bad,
        None => colors.weak,
    }
}

/// Draws what is missing or connected, which opens the list of the devices. A dot stands for what
/// has no room, unless it is a missing permission.
///
/// It fills the space that the rest of its row leaves, as its width changes at any time and nothing
/// else is to move.
fn draw_status(app: &mut App, ui: &mut Ui) {
    let colors = palette(ui);
    let problem = |text: &str| {
        egui::Button::new(RichText::new(text).color(colors.bad))
            .fill(colors.bad.gamma_multiply(0.15))
            .truncate()
    };
    if hides_permission(app) {
        let name = "Permission missing";
        let whole = status_width(ui, name) + ui.spacing().item_spacing.x + DOT_BUTTON;
        let fits = whole <= ui.available_width();
        let missing = ui.add(problem(if fits { name } else { "Allow…" }));
        fill_bar(ui, &missing);
        set_label(ui, &missing, name);
        if missing.on_hover_text("Show how to grant it").clicked() {
            app.toggle_permissions();
        }
        if ui.available_width() < DOT_BUTTON {
            return;
        }
    }
    let (text, health) = match &app.failure {
        Some(failure) => (failure.clone(), Health::Failed),
        None => app.connection(),
    };
    let text = capitalized(&text);
    let fits = status_width(ui, &text) <= ui.available_width();
    let is_told = app.failure.is_some() && ui.available_width() > 2.0 * DOT_BUTTON;
    let button = if is_told {
        problem(&text)
    } else {
        let mut job = LayoutJob::default();
        if fits {
            let font = egui::TextStyle::Button.resolve(ui.style());
            job.append(&text, DOT + DOT_GAP, TextFormat::simple(font, colors.text));
        }
        egui::Button::new(job)
            .frame_when_inactive(false)
            .min_size(vec2(if fits { 0.0 } else { DOT_BUTTON }, 0.0))
    };
    let color = health_color(ui, Some(health));
    // The list stays open whatever shows before it.
    ui.push_id("devices", |ui| {
        let stays = egui::PopupCloseBehavior::CloseOnClickOutside;
        let menu = MenuButton::from_button(button).config(MenuConfig::new().close_behavior(stays));
        let (response, _) = menu.ui(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            show_frames(ui);
            draw_devices(app, ui);
        });
        if !is_told {
            let mut center = response.rect.center();
            // Alone, it is all that shows of the button.
            let size = if fits { DOT } else { LONE_DOT };
            if fits {
                center.x = response.rect.left() + ui.spacing().button_padding.x + DOT / 2.0;
            }
            ui.painter().circle_filled(center, size / 2.0, color);
        }
        fill_bar(ui, &response);
        set_label(ui, &response, &text);
        response.on_hover_text(format!("{text}\nShow the devices"));
    });
}

/// Draws the permissions that qlover lacks, with how to grant them, over the bottom of the window.
pub(super) fn draw_permissions(app: &mut App, ctx: &egui::Context) {
    if app.shown_permissions().is_empty() {
        return;
    }
    let width = ctx.content_rect().width() - 28.0;
    egui::Area::new(egui::Id::unique("permissions"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -14.0))
        .show(ctx, |ui| {
            ui.set_width(width);
            Frame::new()
                .fill(palette(ui).card)
                .corner_radius(10)
                .show(ui, |ui| draw_permission_list(app, ui));
        });
}

/// Draws a card for each permission that qlover lacks.
fn draw_permission_list(app: &mut App, ui: &mut Ui) {
    let colors = palette(ui);
    for permission in app.shown_permissions() {
        Frame::new()
            .fill(colors.bad.gamma_multiply(0.15))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(capitalized(&permission.to_string())).color(colors.bad));
                ui.label(capitalized(permission.advice()));
                if let Some(command) = permission.command() {
                    ui.label(RichText::new(&command).monospace());
                    if ui.button("Copy command").clicked() {
                        ui.ctx().copy_text(command);
                    }
                }
                ui.horizontal(|ui| {
                    if permission.has_settings() && ui.button("Open System Settings").clicked() {
                        app.grant(&permission);
                    }
                    if ui.button("Hide").clicked() {
                        app.toggle_permissions();
                    }
                    draw_link(ui, "Documentation", &permission.guide());
                });
            });
    }
}

/// Draws the list of the profiles.
fn draw_profile_list(app: &mut App, ui: &mut Ui) {
    let current = app.shown_profile();
    let mut picked = current.to_owned();
    let mut new = false;
    let list = egui::ComboBox::from_id_salt("profile")
        .selected_text(profile_label(app, current))
        .truncate()
        .show_ui(ui, |ui| {
            draw_items(ui, |ui, items| {
                for name in app.session.config().profile_names() {
                    if items.draw(ui, name == current, profile_label(app, name)) {
                        picked = name.to_owned();
                    }
                }
                ui.separator();
                new = items.draw(ui, false, "New profile…");
            });
        })
        .response;
    fill_bar(ui, &list);
    set_label(ui, &list, "Profile");
    list.on_hover_text("Profile in use");
    if picked != current {
        app.switch_profile(&picked);
    }
    if new {
        app.ask_new_profile(false);
    }
}

/// Draws each kind of device with a switch, and below it its devices with their states. The user
/// picks those at serial ports.
pub(super) fn draw_devices(app: &mut App, ui: &mut Ui) {
    if app.devices.is_empty() {
        ui.weak("Looking for devices");
        return;
    }
    ui.spacing_mut().interact_size.y = DENSE_ROW;
    ui.spacing_mut().item_spacing.y = DENSE_GAP;
    let inputs = app.session.inputs();
    let mut turned_machine = None;
    for row in input::rows(&app.devices, &inputs) {
        ui.horizontal(|ui| {
            match row {
                DeviceRow::Machine(machine, _) => {
                    let mut on = inputs.has_machine(machine);
                    if ui.checkbox(&mut on, row.label()).changed() {
                        turned_machine = Some((machine, on));
                    }
                }
                DeviceRow::Device(status) => {
                    ui.add_space(INDENT);
                    let color = health_color(ui, DeviceStatus::health(status));
                    // As wide as the box of the others.
                    let size = egui::Vec2::splat(ui.spacing().icon_width);
                    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                    ui.painter().circle_filled(area.center(), 4.0, color);
                    ui.label(row.label());
                }
            }
            if let Some(note) = row.note() {
                ui.weak(capitalized(note));
            }
        });
    }
    if let Some((machine, on)) = turned_machine {
        app.turn_machine(machine, on);
    }
}
