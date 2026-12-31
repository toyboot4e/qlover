//! Bar at the top of the window, with the lists that drop down from it.

use eframe::egui::{
    self, Align, Align2, Color32, Frame, Layout, Margin, RichText, Sense, Ui,
    containers::menu::{MenuButton, MenuConfig},
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use qlover::{
    config::app::{AppSetting, WindowLayout},
    input::{self, DeviceRow, DeviceStatus, Health},
};

use super::{
    fits_columns, has_columns,
    widgets::{
        BAR_MARGIN, DENSE_GAP, LAYOUT_SHORTCUT, LIST_WIDTH, ROW, SETTINGS_SHORTCUT, TAB_FADE,
        button_text_width, capitalized, check_row, choice_name, choice_row_with_space, draw_items,
        draw_link, focus_stroke, is_macos, paint_card_tab, palette, profile_label, set_label,
        show_frames, tab_padding,
    },
};
use crate::app::{App, SettingsPage};

/// Space that the connection has at least in a wide bar, which cuts longer ones.
const STATUS_WIDTH: f32 = 130.0;

/// Height of all that is in the bar, which is easier to click than a usual
/// [`ROW`]. With the margins, the bar is as high as macOS centers the buttons of
/// the window on.
const BAR_ROW: f32 = 36.0;

/// Height of the bar.
pub(super) const BAR_HEIGHT: f32 = BAR_ROW + 2.0 * BAR_MARGIN;

/// Opacity of the color behind a control under the pointer.
const SOFT_HOVER: f32 = 0.08;

/// Opacity of the color behind a control that is open.
const SOFT_OPEN: f32 = 0.2;

/// Rounding of the color behind a control.
const SOFT_CORNER: u8 = 8;

/// Size of the gear that shows the settings.
const GEAR: f32 = 18.0;

/// Size of the symbol of the layout.
const LAYOUT_SYMBOL: egui::Vec2 = vec2(18.0, 15.0);

/// Width of the list of the layouts.
const LAYOUTS_WIDTH: f32 = 190.0;

/// Narrowest button with that symbol and the letter.
const LAYOUT_BUTTON: f32 = 28.0;

/// Space that this symbol takes in a list, with the letter.
const LAYOUT_SPACE: f32 = 36.0;

/// Why the picked layout does not show.
const NEEDS_WIDTH: &str = "Columns show once the window is wide enough";

/// Size of the letter beside that symbol while the layout follows the window.
const AUTO_LETTER: f32 = 12.0;

/// How far that letter moves the symbol, so that both are in the middle.
const AUTO_SHIFT: f32 = 5.0;

/// Narrowest line of the bar with a name beside that gear.
const NAMED_GEAR: f32 = 480.0;

/// Size of the switch of the output.
const SWITCH: egui::Vec2 = vec2(28.0, 16.0);

/// Strength of the color behind what is wrong.
const PROBLEM_FILL: f32 = 0.15;

/// Width of the dot that stands for the connection.
const DOT: f32 = 10.0;

/// Width of that dot without the name.
const LONE_DOT: f32 = 14.0;

/// Width of the button with that dot alone, which is to be easy to click.
const DOT_BUTTON: f32 = 44.0;

/// Letters of the name of what is connected that show at least, or else only that dot does.
const LEAST_LETTERS: usize = 2;

/// Space between that dot and the name of what is connected.
const DOT_GAP: f32 = 6.0;

/// Space that a missing permission has at least in a narrow bar.
const PERMISSION_WIDTH: f32 = 76.0;

/// Narrowest that the list of the profiles gets.
const MIN_PROFILE: f32 = 60.0;

/// Width of the buttons that macOS draws over the bar to close, minimize and zoom the window.
const WINDOW_BUTTONS: f32 = 68.0;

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
pub(super) fn draw_bar(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().interact_size.y = BAR_ROW;
    let id = ui.scope_id().with("widths");
    // As they were last drawn: the switch, and the button of the settings.
    let last = ui.data(|d| d.get_temp::<[f32; 2]>(id)).unwrap_or_default();
    let [output, settings] = last;
    let mut widths = last;
    let gap = ui.spacing().item_spacing.x;
    let buttons = window_buttons(ui.ctx());
    let start = if buttons > 0.0 { buttons + gap } else { 0.0 };
    let line = ui.available_width();
    let mut rest = line - start - output - settings - 3.0 * gap;
    let least = if hides_permission(app) {
        PERMISSION_WIDTH
    } else {
        DOT_BUTTON
    };
    // In a narrow bar, the name of the profile matters more than the button of the layout.
    let (sides, spacing) = (ui.spacing().button_padding.x, ui.spacing());
    let sides = sides.min(tab_padding(line));
    let arrow = spacing.icon_width + spacing.icon_spacing;
    let name = button_text_width(ui, app.shown_profile()) + arrow + 2.0 * sides;
    // The names of what is connected tell more than that of the settings.
    let others = start + output + name.ceil().max(MIN_PROFILE) + 2.0 * DOT_BUTTON + 4.0 * gap;
    let gear_name = button_text_width(ui, "Settings") + 2.0 * ui.spacing().button_padding.x;
    // A failure, which comes and goes, does not move the buttons.
    let connected = status_width(ui, &capitalized(&app.connection().0));
    let names_gear = line >= NAMED_GEAR && others + gear_name + connected <= line;
    let spare = rest - name.ceil().clamp(MIN_PROFILE, LIST_WIDTH) - least;
    // Without frames, the buttons at the right can do without the space between them.
    let button_gap = if spare >= DOT_BUTTON + gap { gap } else { 0.0 };
    let layout_width = (spare + gap - 2.0 * button_gap).min(DOT_BUTTON);
    let has_layout = layout_width >= LAYOUT_BUTTON;
    if has_layout {
        rest += gap - 2.0 * button_gap - layout_width;
    }
    // A long name takes what the others leave, but does not hide the connection.
    let widest = (rest - STATUS_WIDTH).max(LIST_WIDTH.min(rest - least));
    let widest = widest.max(MIN_PROFILE);
    // What can be clicked shows by `soft` instead.
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.weak_bg_fill = Color32::TRANSPARENT;
        widget.bg_fill = Color32::TRANSPARENT;
        widget.bg_stroke = egui::Stroke::NONE;
    }
    // In a narrow bar, the names need the space.
    ui.spacing_mut().button_padding.x = sides;
    ui.horizontal(|ui| {
        if buttons > 0.0 {
            ui.add_space(buttons);
        }
        ui.horizontal(|ui| {
            ui.set_max_width(widest);
            ui.spacing_mut().combo_width = MIN_PROFILE;
            draw_profile_list(app, ui);
        });
        let switch = ui.horizontal(|ui| draw_output_switch(app, ui));
        widths[0] = switch.response.rect.width();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let right = ui.max_rect().right();
            if has_layout {
                ui.spacing_mut().item_spacing.x = button_gap;
            }
            let settings = draw_settings_button(app, ui, names_gear);
            widths[1] = right - settings.rect.left();
            if has_layout {
                draw_layout_button(app, ui, layout_width);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = gap;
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

/// Lets a control of the bar be clicked from the top of the bar to its bottom.
fn fill_bar(ui: &Ui, control: &egui::Response) {
    let mut area = control.rect;
    let bar = egui::Rangef::point(area.center().y).expand(BAR_ROW / 2.0 + BAR_MARGIN);
    (area.min.y, area.max.y) = (bar.min, bar.max);
    // The area that a widget was last given is the one that it is clicked in.
    ui.interact(area, control.id, control.sense);
}

/// Draws a control of the bar, which has no frame but a soft color behind it while it is open or
/// under the pointer. It can be clicked from the top of the bar to its bottom.
fn soft(ui: &mut Ui, open: bool, draw: impl FnOnce(&mut Ui) -> egui::Response) -> egui::Response {
    let behind = ui.painter().add(egui::Shape::Noop);
    let control = draw(ui);
    let colors = palette(ui);
    let fade = |what, on| {
        let id = control.id.with(what);
        ui.ctx().animate_bool_with_time(id, on, TAB_FADE)
    };
    let hovered = colors
        .text
        .gamma_multiply(SOFT_HOVER * fade("hover", control.hovered()));
    let fill = hovered.lerp_to_gamma(colors.accent.gamma_multiply(SOFT_OPEN), fade("open", open));
    let painter = ui.painter();
    painter.set(
        behind,
        egui::Shape::rect_filled(control.rect, SOFT_CORNER, fill),
    );
    if control.has_focus() {
        let inside = egui::StrokeKind::Inside;
        painter.rect_stroke(control.rect, SOFT_CORNER, focus_stroke(ui), inside);
    }
    fill_bar(ui, &control);
    control
}

/// Paints a gear, which the fonts of egui lack.
fn paint_gear(ui: &Ui, center: egui::Pos2) {
    let (painter, color) = (ui.painter(), palette(ui).text);
    let radius = GEAR / 2.0;
    painter.circle_stroke(center, radius * 0.55, (radius * 0.28, color));
    for tooth in 0..8u8 {
        let out = egui::Vec2::angled(f32::from(tooth) * std::f32::consts::FRAC_PI_4);
        let ends = [center + out * radius * 0.65, center + out * radius];
        painter.line_segment(ends, (radius * 0.32, color));
    }
}

/// Draws the button that shows the settings, and closes them while they show. It is a gear alone
/// unless `named`.
fn draw_settings_button(app: &mut App, ui: &mut Ui, named: bool) -> egui::Response {
    let open = app.show_settings;
    let behind = ui.painter().add(egui::Shape::Noop);
    let button = soft(ui, false, |ui| {
        let name = "Settings";
        let padding = ui.spacing().button_padding.x;
        let width = if named {
            2.0 * padding + GEAR + DOT_GAP + button_text_width(ui, name)
        } else {
            DOT_BUTTON
        };
        let size = vec2(width.ceil(), BAR_ROW);
        let (area, button) = ui.allocate_exact_size(size, Sense::click());
        let is_enabled = ui.is_enabled();
        button.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, is_enabled, name)
        });
        if named {
            let gear = area.left_center() + vec2(padding + GEAR / 2.0, 0.0);
            paint_gear(ui, gear);
            let at = gear + vec2(GEAR / 2.0 + DOT_GAP, 0.0);
            let font = egui::TextStyle::Button.resolve(ui.style());
            let color = palette(ui).text;
            ui.painter()
                .text(at, Align2::LEFT_CENTER, name, font, color);
        } else {
            paint_gear(ui, area.center());
        }
        button
    });
    if open {
        let area = button
            .rect
            .with_max_y(button.rect.bottom() + BAR_MARGIN + 1.0);
        paint_card_tab(ui, behind, area);
    }
    let does = if open { "Close" } else { "Show" };
    let shortcut = ui.ctx().format_shortcut(&SETTINGS_SHORTCUT);
    let button = button.on_hover_text(format!("{does} the settings ({shortcut})"));
    if button.clicked() {
        app.show_settings = !open;
    }
    button
}

/// Puts the board beside the tabs or above them, whichever it is not now, if there is room for
/// both.
pub(super) fn switch_layout(app: &mut App, ctx: &egui::Context) {
    if !fits_columns(ctx) {
        return;
    }
    let other = if has_columns(app.session.config().app().layout, ctx) {
        WindowLayout::Rows
    } else {
        WindowLayout::Columns
    };
    app.set_app(AppSetting::Layout(other));
}

/// Draws the button that puts the board beside the tabs or above them, whichever it is not now. Its
/// symbol shows how they are.
fn draw_layout_button(app: &mut App, ui: &mut Ui, width: f32) -> egui::Response {
    let layout = app.session.config().app().layout;
    let columns = has_columns(layout, ui.ctx());
    let is_auto = layout == WindowLayout::Auto;
    let button = soft(ui, false, |ui| {
        let (area, button) = ui.allocate_exact_size(vec2(width, BAR_ROW), Sense::click());
        paint_layout(ui, area.center(), columns, is_auto);
        button
    });
    set_label(ui, &button, "Layout");
    egui::Popup::menu(&button).show(|ui| {
        show_frames(ui);
        Frame::new().inner_margin(DEVICES_MARGIN).show(ui, |ui| {
            ui.set_width(LAYOUTS_WIDTH);
            ui.spacing_mut().interact_size.y = ROW;
            ui.spacing_mut().item_spacing.y = DENSE_GAP;
            for (name, choice) in [
                ("Auto", WindowLayout::Auto),
                ("Columns", WindowLayout::Columns),
                ("Rows", WindowLayout::Rows),
            ] {
                let name = choice_name(name.to_owned(), choice == WindowLayout::default());
                if layout_row(ui, choice == layout, &name, choice).clicked() && choice != layout {
                    app.set_app(AppSetting::Layout(choice));
                }
            }
        });
    });
    let shortcut = ui.ctx().format_shortcut(&LAYOUT_SHORTCUT);
    button.on_hover_text(if fits_columns(ui.ctx()) {
        format!("Pick the layout\n{shortcut} switches between columns and rows")
    } else {
        format!("Pick the layout\n{NEEDS_WIDTH}")
    })
}

/// Draws a layout to pick, with the symbol that the button of the bar has while it is picked.
pub(super) fn layout_row(
    ui: &mut Ui,
    selected: bool,
    name: &str,
    layout: WindowLayout,
) -> egui::Response {
    let row = choice_row_with_space(ui, selected, name, LAYOUT_SPACE);
    let left = row.rect.left() + ui.spacing().icon_width + ui.spacing().icon_spacing;
    let center = pos2(left + LAYOUT_SYMBOL.x / 2.0, row.rect.center().y);
    let is_auto = layout == WindowLayout::Auto;
    let columns = match layout {
        WindowLayout::Auto => has_columns(layout, ui.ctx()),
        layout => layout == WindowLayout::Columns,
    };
    let shift = if is_auto { AUTO_SHIFT } else { 0.0 };
    paint_layout(ui, center + vec2(shift, 0.0), columns, is_auto);
    if layout == WindowLayout::Columns && !fits_columns(ui.ctx()) {
        row.on_hover_text(NEEDS_WIDTH)
    } else {
        row
    }
}

/// Paints a window that is divided into columns or rows.
fn paint_layout(ui: &Ui, center: egui::Pos2, columns: bool, is_auto: bool) {
    let center = if is_auto {
        let center = center - vec2(AUTO_SHIFT, 0.0);
        let at = center + vec2(LAYOUT_SYMBOL.x / 2.0 + 2.0, LAYOUT_SYMBOL.y / 2.0 + 2.0);
        let font = egui::FontId::proportional(AUTO_LETTER);
        let color = palette(ui).accent;
        ui.painter().text(at, Align2::LEFT_BOTTOM, "A", font, color);
        center
    } else {
        center
    };
    let area = egui::Rect::from_center_size(center, LAYOUT_SYMBOL);
    let stroke = egui::Stroke::new(1.5, palette(ui).text);
    let painter = ui.painter();
    painter.rect_stroke(area, 3.0, stroke, egui::StrokeKind::Inside);
    if columns {
        painter.vline(center.x, area.y_range(), stroke);
    } else {
        painter.hline(area.x_range(), center.y, stroke);
    }
}

/// Draws the switch of the output.
fn draw_output_switch(app: &mut App, ui: &mut Ui) {
    let name = "Steno";
    let on = app.output_enabled;
    let colors = palette(ui);
    let padding = ui.spacing().button_padding.x;
    let width = 2.0 * padding + SWITCH.x + DOT_GAP + button_text_width(ui, name);
    let switch = soft(ui, false, |ui| {
        let size = vec2(width.ceil(), BAR_ROW);
        let (area, switch) = ui.allocate_exact_size(size, Sense::click());
        let is_enabled = ui.is_enabled();
        switch.widget_info(|| {
            egui::WidgetInfo::selected(egui::accesskit::Role::CheckBox, is_enabled, on, name)
        });
        let shown = ui
            .ctx()
            .animate_bool_with_time(switch.id.with("on"), on, TAB_FADE);
        let track =
            Align2::LEFT_CENTER.anchor_size(area.left_center() + vec2(padding, 0.0), SWITCH);
        let radius = SWITCH.y / 2.0;
        let painter = ui.painter();
        let fill = colors.control_border.lerp_to_gamma(colors.accent, shown);
        painter.rect_filled(track, radius, fill);
        let from = track.left_center() + vec2(radius, 0.0);
        let knob = from + vec2((SWITCH.x - SWITCH.y) * shown, 0.0);
        painter.circle_filled(knob, radius - 2.0, colors.card);
        let color = if on { colors.text } else { colors.waiting };
        let at = track.right_center() + vec2(DOT_GAP, 0.0);
        let font = egui::TextStyle::Button.resolve(ui.style());
        painter.text(at, Align2::LEFT_CENTER, name, font, color);
        switch
    });
    let switch =
        switch.on_hover_text("On: your strokes type text. Off: they only show in this window.");
    if switch.clicked() {
        app.set_output(!on);
    }
}

/// Returns whether a permission is missing whose advice the user hid, which only the bar tells.
fn hides_permission(app: &App) -> bool {
    !app.missing_permissions().is_empty() && app.shown_permissions().is_empty()
}

/// Returns the width of a button in the bar with a text after a dot.
fn status_width(ui: &Ui, text: &str) -> f32 {
    (DOT + DOT_GAP + button_text_width(ui, text) + 2.0 * ui.spacing().button_padding.x).ceil()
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
            .fill(colors.bad.gamma_multiply(PROBLEM_FILL))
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
    let start = String::from_iter(text.chars().take(LEAST_LETTERS).chain(['…']));
    let is_cut = !fits && status_width(ui, &start) <= ui.available_width();
    let is_told = app.failure.is_some() && ui.available_width() > 2.0 * DOT_BUTTON;
    let button = if is_told {
        problem(&text)
    } else {
        let mut job = LayoutJob::default();
        if fits || is_cut {
            let font = egui::TextStyle::Button.resolve(ui.style());
            job.append(&text, DOT + DOT_GAP, TextFormat::simple(font, colors.text));
        }
        let least = if fits || is_cut { 0.0 } else { DOT_BUTTON };
        egui::Button::new(job).truncate().min_size(vec2(least, 0.0))
    };
    let color = health_color(ui, Some(health));
    // The list stays open whatever shows before it.
    ui.push_id("devices", |ui| {
        let stays = egui::PopupCloseBehavior::CloseOnClickOutside;
        let menu = MenuButton::from_button(button).config(MenuConfig::new().close_behavior(stays));
        let response = soft(ui, false, |ui| {
            let (response, _) = menu.ui(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                show_frames(ui);
                Frame::new().inner_margin(DEVICES_MARGIN).show(ui, |ui| {
                    ui.set_min_width(DEVICES_WIDTH);
                    draw_devices(app, ui);
                });
            });
            response
        });
        if !is_told {
            let mut center = response.rect.center();
            // Alone, it is all that shows of the button.
            let size = if fits || is_cut { DOT } else { LONE_DOT };
            if fits || is_cut {
                center.x = response.rect.left() + ui.spacing().button_padding.x + DOT / 2.0;
            }
            ui.painter().circle_filled(center, size / 2.0, color);
        }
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
            .fill(colors.bad.gamma_multiply(PROBLEM_FILL))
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
    let mut edits = false;
    let draw_list = |ui: &mut Ui| {
        let list = egui::ComboBox::from_id_salt("profile")
            .selected_text(current)
            .truncate();
        let list = list.show_ui(ui, |ui| {
            ui.set_min_width(LIST_WIDTH);
            draw_items(ui, |ui, items| {
                for name in app.session.config().profile_names() {
                    if items.draw(ui, name == current, profile_label(app, name)) {
                        picked = name.to_owned();
                    }
                }
                ui.separator();
                edits = items.draw(ui, false, "Edit profile");
            });
        });
        list.response
    };
    let list = soft(ui, false, draw_list);
    set_label(ui, &list, "Profile");
    list.on_hover_text("Profile in use");
    if picked != current {
        app.switch_profile(&picked);
    }
    if edits {
        app.show_settings = true;
        app.settings_page = SettingsPage::Profiles;
    }
}

/// Space around the devices that drop down in the bar.
const DEVICES_MARGIN: f32 = 6.0;

/// Narrowest that they drop down.
const DEVICES_WIDTH: f32 = 200.0;

/// Draws each kind of device with a switch, and below it its devices with their states. The user
/// picks those at serial ports.
pub(super) fn draw_devices(app: &mut App, ui: &mut Ui) {
    if app.devices.is_empty() {
        ui.weak("Looking for devices");
        return;
    }
    ui.spacing_mut().interact_size.y = ROW;
    ui.spacing_mut().item_spacing.y = DENSE_GAP;
    let inputs = app.session.inputs();
    let mut turned_machine = None;
    for row in input::rows(&app.devices, &inputs) {
        ui.horizontal(|ui| {
            match row {
                DeviceRow::Machine(machine, _) => {
                    let mut on = inputs.has_machine(machine);
                    if check_row(ui, &mut on, &row.label()).changed() {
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
                let note = RichText::new(capitalized(note)).weak();
                // To select its text would take the clicks of the row.
                ui.add(egui::Label::new(note).selectable(false));
            }
        });
    }
    if let Some((machine, on)) = turned_machine {
        app.turn_machine(machine, on);
    }
}
