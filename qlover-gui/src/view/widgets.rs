//! Widgets and shapes that all of the window shares.

mod buttons;
mod cards;
mod dialogs;
mod fields;
mod lists;
mod long_text;
mod names;
mod rows;
mod tabs;

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText, Sense, Ui, vec2};

pub(super) use self::{
    buttons::*, cards::*, dialogs::*, fields::*, lists::*, long_text::*, rows::*, tabs::*,
};
pub(crate) use self::{lists::DROP_DOWN_WIDTH, names::*};
use crate::theme::Palette;

/// Height of a row, on which labels center. The buttons next to them exceed the default one.
pub(super) const ROW: f32 = 28.0;

/// Widest a key of the board gets.
pub(super) const MAX_KEY: f32 = 46.0;

/// Space above and below the row of the bar.
pub(super) const BAR_MARGIN: f32 = 8.0;

/// Space between the rows of settings, which are close to each other as they are one list.
pub(super) const DENSE_GAP: f32 = 2.0;

/// Widest that the text of a suggestion gets in its row, which leaves the rest to the outlines.
pub(super) const SUGGESTION_TEXT: f32 = 0.6;

/// Space around the rows of checkboxes or choices that drop down.
pub(super) const POPUP_MARGIN: f32 = 6.0;

/// Space between the rows of the dictionaries.
pub(super) const ROW_GAP: f32 = 2.0;

/// Seconds that the name of a tab takes to light up or go dark.
pub(super) const TAB_FADE: f32 = 0.12;

/// Shortcut of the settings, as applications for macOS have it.
pub(super) const SETTINGS_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma);

/// Shortcut that turns steno on and off, as the tray menu enables it.
pub(super) const STENO_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::E);

/// Shortcut that switches between columns and rows.
pub(super) const LAYOUT_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Slash);

/// Returns a shortcut as the keyboard shows it, such as `Ctrl+,`, where egui names the key `Comma`.
pub(super) fn shortcut_text(ctx: &egui::Context, shortcut: &KeyboardShortcut) -> String {
    let text = ctx.format_shortcut(shortcut);
    let key = shortcut.logical_key;
    match text.strip_suffix(key.name()) {
        Some(modifiers) => format!("{modifiers}{}", key.symbol_or_name()),
        None => text,
    }
}

/// Returns the colors of the theme in use.
pub(super) fn palette(ui: &Ui) -> Palette {
    Palette::of(ui.visuals())
}

/// Returns an area of a height as wide as a card, which its contents do not widen.
///
/// A long text would otherwise, if only by a rounding error.
pub(super) fn fixed_area(ui: &mut Ui, height: f32) -> Ui {
    let size = vec2(ui.available_width(), height);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.new_child(egui::UiBuilder::new().max_rect(area))
}

/// Returns the outline of what has the keyboard focus.
pub(super) fn focus_stroke(ui: &Ui) -> egui::Stroke {
    egui::Stroke::new(1.0, palette(ui).focus)
}

/// Returns whether the window looks as on macOS.
///
/// It asks egui instead of the compiler, so that tests and debug builds show it as on another
/// system.
pub(super) fn is_macos(ctx: &egui::Context) -> bool {
    ctx.os() == egui::os::OperatingSystem::Mac
}

/// Draws an error on as many lines as it needs, without the lines that quote a file.
pub(super) fn draw_error(ui: &mut Ui, error: &str) {
    let is_quote = |line: &&str| {
        let line = line
            .trim_start()
            .trim_start_matches(|c: char| c.is_ascii_digit());
        line.trim_start().starts_with('|')
    };
    let lines = error.lines().filter(|line| !is_quote(line));
    let text = lines.collect::<Vec<_>>().join("\n");
    // A column would justify it.
    ui.horizontal_wrapped(|ui| ui.colored_label(palette(ui).bad, text));
}

/// Names a widget for screen readers, which its text alone does not do.
pub(super) fn set_label(ui: &Ui, widget: &egui::Response, label: &str) {
    ui.ctx()
        .accesskit_node_builder(widget.id, |node| node.set_label(label));
}

/// Draws a link to a web page, which shows its address under the pointer.
///
/// It is underlined at all times, where egui does so only under the pointer.
pub(super) fn draw_link(ui: &mut Ui, text: impl Into<String>, page: &str) {
    let color = ui.visuals().hyperlink_color;
    let text = RichText::new(text).color(color).underline();
    ui.hyperlink_to(text, page).on_hover_text(page);
}
