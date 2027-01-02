//! Drawing of the GUI.

mod bar;
mod board;
mod dictionaries;
mod icon;
mod keymap;
mod lookup;
pub(crate) mod plugins;
mod profiles;
pub(crate) mod settings;
mod update;
pub(crate) mod widgets;

use eframe::egui::{
    self, FontId, Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, RichText, ScrollArea, Sense,
    Ui, pos2, vec2,
};
use qlover::{EngineRequest, EntryField, config::app::WindowLayout};

use crate::{
    app::{App, Entry, LogTab},
    i18n::fl,
};
use bar::{BAR_HEIGHT, act_as_title_bar, draw_bar, draw_permissions, switch_layout};
use board::draw_board;
use dictionaries::{draw_dictionaries, take_undo_keys};
use icon::mark;
use keymap::draw_keymap_reset;
use lookup::{draw_lookup, draw_window};
use plugins::{draw_plugin_removal, draw_plugin_replacement, draw_welcome, draw_welcome_end};
use profiles::draw_profile_removal;
use settings::draw_settings;
use update::draw_update;
use widgets::{
    ActionButton, BAR_MARGIN, CARD_CORNER, CARD_MARGIN, CARD_OUTLINE, LAYOUT_SHORTCUT, NARROW_TABS,
    ROW, SETTINGS_SHORTCUT, STENO_SHORTCUT, card, draw_tab_row, fixed_area, is_macos, palette,
    set_label, tab_name,
};

/// Space around the cards, except below the bar.
const BODY_MARGIN: f32 = 14.0;

/// Narrowest window with the board next to the tabs.
const WIDE: f32 = 752.0;

/// Seconds that the settings take to fade in. What they covered is back at once.
const SETTINGS_FADE: f32 = 0.16;

/// Height of the line that tells that files are read.
const LOADING_LINE: f32 = 3.0;

/// Seconds that a part of this line takes along the window.
const LOADING_ROUND: f64 = 1.2;

/// Part of this line that runs along it.
const LOADING_PART: f32 = 0.3;

/// How far the settings come down from the bar as they open.
const SETTINGS_DROP: f32 = 12.0;

/// Name of whether something had the keyboard focus in the last frame.
const HAD_FOCUS: &str = "had-focus";

/// Size of the names of the tabs in a narrow card.
const SMALL_TAB: f32 = 13.0;

/// Size of the number of unread errors beside the name of their tab.
const ERROR_COUNT: f32 = 10.0;

/// Size of the text that tells where dropped files go.
const DROP_TEXT: f32 = 18.0;

/// Smallest size of the window, in which rows fit.
pub(crate) const MIN_WINDOW: egui::Vec2 = vec2(420.0, 320.0);

/// Width that the tabs need, which is all that the smallest window has.
const TABS_WIDTH: f32 = MIN_WINDOW.x - 2.0 * BODY_MARGIN;

/// Width that the board needs beside the tabs.
const BOARD_WIDTH: f32 = 200.0;

/// Space between the board and the tabs beside it.
const COLUMN_GAP: f32 = 8.0;

/// Shortest that the tabs below the board get before the window scrolls.
const MIN_TABS: f32 = 300.0;

/// Height that the tabs have below the keyboard where the window has as much, for a list to show
/// more than a few rows once the user scrolls to it.
const ROOMY_TABS: f32 = 440.0;

/// Shortest that the log gets.
const MIN_LOG: f32 = 120.0;

/// Shortcut that quits on macOS, even if closing the window does not.
const QUIT_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);

/// Shortcut that closes the window on macOS, as its button does.
const CLOSE_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::W);

/// Draws the whole window.
pub(crate) fn draw(app: &mut App, ui: &mut Ui) {
    add_dropped_files(app, ui.ctx());
    fit_window(app.session.config().app().layout, ui.ctx());
    take_undo_keys(app, &ui.ctx().clone());
    if is_macos(ui.ctx()) && ui.input_mut(|i| i.consume_shortcut(&QUIT_SHORTCUT)) {
        app.request(EngineRequest::Quit, ui.ctx());
    }
    if is_macos(ui.ctx()) && ui.input_mut(|i| i.consume_shortcut(&CLOSE_SHORTCUT)) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
    if ui.input_mut(|i| i.consume_shortcut(&SETTINGS_SHORTCUT)) {
        app.show_settings = !app.show_settings;
    }
    if ui.input_mut(|i| i.consume_shortcut(&STENO_SHORTCUT)) {
        app.set_output(!app.output_enabled);
    }
    if ui.input_mut(|i| i.consume_shortcut(&LAYOUT_SHORTCUT)) {
        switch_layout(app, ui.ctx());
    }
    close_settings_by_key(app, ui);
    let window_focus = draw_window(app, &ui.ctx().clone());
    let mut lookup_focus = None;
    draw_profile_removal(app, &ui.ctx().clone());
    draw_keymap_reset(app, &ui.ctx().clone());
    draw_plugin_replacement(app, &ui.ctx().clone());
    draw_plugin_removal(app, &ui.ctx().clone());
    draw_permissions(app, &ui.ctx().clone());
    draw_update(app, &ui.ctx().clone());
    show_drop_target(app, ui.ctx());
    show_loading(app, ui.ctx());
    paint_background(ui);
    egui::Panel::top("bar")
        .frame(Frame::new())
        .show_separator_line(false)
        .show(ui, |ui| {
            let sense = egui::UiBuilder::new().sense(Sense::click_and_drag());
            let bar = ui.scope_builder(sense, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(BODY_MARGIN as i8, BAR_MARGIN as i8))
                    .show(ui, |ui| draw_bar(app, ui));
            });
            if is_macos(ui.ctx()) {
                act_as_title_bar(ui.ctx(), &bar.response);
            }
        });
    let body = Frame::new().inner_margin(Margin {
        left: BODY_MARGIN as i8,
        right: BODY_MARGIN as i8,
        top: 0,
        bottom: BODY_MARGIN as i8,
    });
    egui::CentralPanel::default().frame(body).show(ui, |ui| {
        let shown = ui.ctx().animate_bool_with_time(
            Id::unique("settings"),
            app.show_settings,
            SETTINGS_FADE,
        );
        // Only what the user goes to is drawn, as two pages over each other cannot be read.
        if app.show_settings {
            let eased = egui::emath::easing::cubic_out(shown);
            let area = ui.available_rect_before_wrap();
            let area = area.translate(vec2(0.0, (eased - 1.0) * SETTINGS_DROP));
            let mut page = ui.new_child(egui::UiBuilder::new().max_rect(area));
            page.multiply_opacity(eased);
            draw_settings(app, &mut page);
        } else {
            lookup_focus = draw_main(app, ui);
        }
    });
    // Strokes made in another application belong to its text.
    let focus = window_focus.or(lookup_focus);
    app.set_focus(focus.filter(|_| ui.input(|i| i.focused)));
    let has_focus = ui.memory(|m| m.focused().is_some());
    ui.data_mut(|d| d.insert_temp(Id::unique(HAD_FOCUS), has_focus));
}

/// Draws the board with the tabs, below what a new user needs. Returns the field of the lookup with
/// the focus.
fn draw_main(app: &mut App, ui: &mut Ui) -> Option<EntryField> {
    let mut lookup_focus = None;
    if app.shows_welcome() {
        draw_welcome(app, ui);
    } else if app.installed.as_ref().is_some_and(|i| i.from_welcome) {
        draw_welcome_end(app, ui);
    }
    let height = ui.available_height();
    if !has_columns(app.session.config().app().layout, ui.ctx()) {
        ScrollArea::vertical().show(ui, |ui| {
            let bottom = ui.cursor().top() + height;
            draw_board(app, ui);
            // Their height does not depend on what they hold, which would scroll the window.
            let bottom = bottom.max(ui.cursor().top() + height.clamp(MIN_TABS, ROOMY_TABS));
            lookup_focus = draw_tabs(app, ui, bottom);
        });
        return lookup_focus;
    }
    let area = ui.available_rect_before_wrap();
    let width = area.width() - COLUMN_GAP;
    let half = width / 2.0;
    let board = half.min((width - TABS_WIDTH).max(BOARD_WIDTH));
    let left = area.with_max_x(area.left() + board);
    let right = area.with_min_x(left.right() + COLUMN_GAP);
    let left = &mut ui.new_child(egui::UiBuilder::new().id_salt("left").max_rect(left));
    ScrollArea::vertical().show(left, |ui| draw_board(app, ui));
    let right = &mut ui.new_child(egui::UiBuilder::new().id_salt("right").max_rect(right));
    lookup_focus = draw_tabs(app, right, area.top() + height);
    ui.allocate_rect(area, Sense::hover());
    lookup_focus
}

/// Keeps the window as wide as its layout needs, and widens it once the user picks columns.
fn fit_window(layout: WindowLayout, ctx: &egui::Context) {
    let columns = TABS_WIDTH + COLUMN_GAP + BOARD_WIDTH + 2.0 * BODY_MARGIN;
    let least = match layout {
        WindowLayout::Columns => vec2(columns, MIN_WINDOW.y),
        WindowLayout::Auto | WindowLayout::Rows => MIN_WINDOW,
    };
    let id = Id::unique("least size of the window");
    let old = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or(id, MIN_WINDOW), least));
    if old == least {
        return;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(least));
    let size = ctx.content_rect().size();
    if size.x < least.x {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.max(least)));
    }
}

/// Returns the size of what is below the bar.
fn body_size(ctx: &egui::Context) -> egui::Vec2 {
    ctx.content_rect().size() - vec2(2.0 * BODY_MARGIN, BAR_HEIGHT + BODY_MARGIN)
}

/// Returns whether the board is beside the tabs, and not above them.
fn has_columns(layout: WindowLayout, ctx: &egui::Context) -> bool {
    let size = body_size(ctx);
    match layout {
        WindowLayout::Auto => size.x >= size.y.max(WIDE),
        WindowLayout::Columns => true,
        WindowLayout::Rows => false,
    }
}

/// Closes the settings by Escape, unless it is for a field, a list that dropped down or a dialog.
fn close_settings_by_key(app: &mut App, ui: &Ui) {
    let ctx = ui.ctx();
    // The key took the focus away before this frame.
    let had_focus = ui.data(|d| d.get_temp(Id::unique(HAD_FOCUS)).unwrap_or(false));
    let is_covered = egui::Popup::is_any_open(ctx) || ctx.memory(|m| m.top_modal_layer().is_some());
    if app.show_settings
        && !had_focus
        && !is_covered
        && app.window.is_none()
        && ui.input(|i| i.key_pressed(Key::Escape))
    {
        app.show_settings = false;
    }
}

/// Paints what is behind the bar and the cards.
fn paint_background(ui: &Ui) {
    let window = ui.ctx().content_rect();
    ui.painter()
        .rect_filled(window, 0.0, palette(ui).background);
}

/// Adds the files dropped on the window to the dictionaries.
fn add_dropped_files(app: &mut App, ctx: &egui::Context) {
    let dropped = ctx.input(|i| i.raw.dropped_files.clone());
    if !dropped.is_empty() {
        app.show_dictionaries();
    }
    for file in dropped {
        app.add_dictionary(&file.path().display().to_string());
    }
}

/// Shows where files go while the user drags them over the window from another application.
fn show_drop_target(app: &App, ctx: &egui::Context) {
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let window = ctx.content_rect();
    egui::Area::new(Id::unique("drop target"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(window.min)
        .show(ctx, |ui| {
            let (area, target) = ui.allocate_exact_size(window.size(), Sense::hover());
            let text = fl!("drop-target", profile = app.shown_profile());
            set_label(ui, &target, &text);
            let palette = palette(ui);
            let painter = ui.painter();
            painter.rect_filled(area, 0.0, palette.background.gamma_multiply(0.9));
            painter.rect_stroke(
                area.shrink(BODY_MARGIN),
                CARD_CORNER,
                egui::Stroke::new(2.0, palette.accent),
                egui::StrokeKind::Inside,
            );
            let text = egui::Label::new(RichText::new(text).size(DROP_TEXT)).selectable(false);
            ui.put(area.shrink(2.0 * BODY_MARGIN), text);
        });
}

/// Shows that files are read by a line that runs along the top edge of the window, over anything
/// else that is open.
fn show_loading(app: &App, ctx: &egui::Context) {
    let Some(what) = app.loading() else {
        return;
    };
    let window = ctx.content_rect();
    egui::Area::new(Id::unique("loading line"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(window.min)
        .show(ctx, |ui| {
            let size = vec2(window.width(), LOADING_LINE);
            let (area, line) = ui.allocate_exact_size(size, Sense::hover());
            set_label(ui, &line, &fl!("loading", what = what.to_string()));
            let phase = (ui.input(|i| i.time) / LOADING_ROUND).fract() as f32;
            let run = area.width() * LOADING_PART;
            let left = area.left() - run + phase * (area.width() + run);
            let part = egui::Rect::from_min_size(pos2(left, area.top()), vec2(run, area.height()));
            let color = palette(ui).accent;
            ui.painter()
                .rect_filled(area, 0.0, color.gamma_multiply(0.2));
            ui.painter().rect_filled(part.intersect(area), 1.0, color);
        });
    ctx.request_repaint_after(std::time::Duration::from_millis(16));
}

/// Draws the names of the tabs, which switch to them.
fn draw_tab_names(app: &mut App, ui: &mut Ui, narrow: bool) {
    let bad = palette(ui).bad;
    if narrow {
        ui.style_mut().override_font_id = Some(FontId::proportional(SMALL_TAB));
    }
    let mut tab = |app: &mut App, tab, text: RichText| {
        let first = tab == LogTab::Lookup;
        let button = tab_name(ui, app.log_tab == tab, first, text);
        if button.clicked() {
            app.log_tab = tab;
        }
        button
    };
    tab(app, LogTab::Lookup, fl!("tab-lookup").into());
    tab(app, LogTab::Dictionaries, fl!("tab-dictionaries").into());
    tab(app, LogTab::Strokes, fl!("tab-strokes").into());
    let errors = app.unread_errors;
    let mut messages = RichText::new(fl!("tab-messages"));
    if errors > 0 {
        messages = messages.color(bad);
    }
    let messages = tab(app, LogTab::Messages, messages);
    if errors == 0 {
        return;
    }
    let count = if errors < 100 {
        errors.to_string()
    } else {
        "99+".to_owned()
    };
    set_label(
        ui,
        &messages,
        &fl!("tab-messages-unread", count = count.as_str()),
    );
    // It is beside the name, in the padding, so that the names stay where they are as errors come.
    let end = messages.rect.right() - ui.spacing().button_padding.x + 1.0;
    let at = pos2(end, messages.rect.center().y);
    let font = FontId::proportional(ERROR_COUNT);
    ui.painter()
        .text(at, egui::Align2::LEFT_BOTTOM, count, font, bad);
}

/// Draws the open tab with the names of all, down to a height of the window, to which it scrolls.
///
/// Returns the field of the lookup with the focus.
fn draw_tabs(app: &mut App, ui: &mut Ui, bottom: f32) -> Option<EntryField> {
    if app.log_tab == LogTab::Messages {
        app.unread_errors = 0;
    }
    card(ui, |ui| {
        let behind = ui.painter().add(egui::Shape::Noop);
        let narrow = ui.available_width() < NARROW_TABS;
        draw_tab_row(ui, CARD_MARGIN, 4, |ui| draw_tab_names(app, ui, narrow));
        let mut focus = None;
        match app.log_tab {
            LogTab::Lookup => focus = draw_lookup(app, ui, bottom),
            LogTab::Dictionaries => draw_dictionaries(app, ui, bottom),
            LogTab::Strokes => draw_strokes(app, ui, bottom),
            LogTab::Messages => draw_messages(app, ui, bottom),
        }
        let area = ui.min_rect().expand(CARD_MARGIN);
        ui.painter().set(behind, mark(ui, area));
        focus
    })
}

/// Returns the height that is left in a card, down to a height of the window.
fn height_left(ui: &Ui, bottom: f32) -> f32 {
    (bottom - ui.cursor().top() - CARD_MARGIN - CARD_OUTLINE).max(MIN_LOG)
}

/// Draws the strokes, the newest one last, with the controls to show and save them.
fn draw_strokes(app: &mut App, ui: &mut Ui, bottom: f32) {
    let colors = palette(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = ROW;
        ui.checkbox(&mut app.paper_tape, fl!("strokes-paper-tape"));
        let save = ActionButton::new(fl!("strokes-save"))
            .hint(fl!("strokes-save-hint"))
            .enabled(app.strokes > 0, fl!("strokes-none"));
        if save.clicked(ui) {
            app.save_paper_tape();
        }
        let count = RichText::new(fl!("strokes-count", count = app.strokes));
        ui.add(egui::Label::new(count.color(colors.weak)).truncate());
    });
    if app.paper_tape {
        let keys = app.session.layout().paper_tape_header();
        ui.label(RichText::new(keys).monospace().color(colors.weak));
    }
    let mut child = fixed_area(ui, height_left(ui, bottom));
    ScrollArea::vertical()
        .id_salt(LogTab::Strokes)
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            if app.chords.is_empty() {
                ui.weak(fl!("strokes-empty"));
            }
            for entry in &app.chords {
                draw_entry(ui, entry, app.paper_tape);
            }
        });
}

/// Draws the messages, the newest one last, on one line each however long.
fn draw_messages(app: &App, ui: &mut Ui, bottom: f32) {
    let colors = palette(ui);
    let mut child = fixed_area(ui, height_left(ui, bottom));
    ScrollArea::both()
        .id_salt(LogTab::Messages)
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            if app.messages.is_empty() {
                ui.weak(fl!("messages-empty"));
            }
            for (time, entry) in &app.messages {
                ui.horizontal_top(|ui| {
                    let time = time.strftime("%H:%M:%S").to_string();
                    ui.label(RichText::new(time).monospace().color(colors.weak));
                    draw_entry(ui, entry, app.paper_tape);
                });
            }
        });
}

/// Draws a log entry, with strokes in steno notation or as the paper tape.
fn draw_entry(ui: &mut Ui, entry: &Entry, paper_tape: bool) {
    let colors = palette(ui);
    match entry {
        Entry::Stroke {
            stroke,
            paper,
            output,
        } => {
            let stroke = if paper_tape {
                paper.clone()
            } else {
                format!("{stroke:<10}")
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(stroke).monospace().color(colors.accent));
                ui.label(output);
            });
        }
        Entry::NotTranslated(message) | Entry::Message(message) => {
            ui.weak(message);
        }
        Entry::Error(message) => {
            ui.colored_label(colors.bad, message);
        }
    }
}
