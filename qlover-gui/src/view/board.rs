//! Steno machine and the suggestions below it.

use eframe::egui::{
    self, Align, Align2, FontId, Layout, RichText, ScrollArea, Sense, Ui, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use qlover::model::{
    board::{Board, KEY},
    suggestions::Suggestion,
};

use super::{
    settings::draw_board_list,
    widgets::{
        LongText, MAX_KEY, SUGGESTION_TEXT, card, draw_heading, draw_section, fixed_area,
        from_right, palette, short_system,
    },
};
use crate::{app::App, i18n::fl};

/// Seconds that a key takes to light up or go dark.
const KEY_FADE: f32 = 0.08;

/// Height of the last stroke under the board, whether there is one or not.
const STROKE_HEIGHT: f32 = 24.0;

/// Least room for the name of the system beside the list of the keyboards.
const SYSTEM_WIDTH: f32 = 60.0;

/// Rows of suggestions that show at once, however many there are, so that the cards below stay in
/// place.
const SUGGESTION_ROWS: f32 = 2.0;

/// Space between the rows of the suggestions.
const SUGGESTION_GAP: f32 = 4.0;

/// Paints a key without its label, given the width of a plain key and how far it is lit, and
/// returns the face of it.
pub(super) fn paint_key(ui: &Ui, area: egui::Rect, unit: f32, lit: f32) -> egui::Rect {
    let colors = palette(ui);
    let edge = unit * 0.07;
    let radius = unit * 0.16;
    let painter = ui.painter();
    let shadow = colors
        .key_edge
        .lerp_to_gamma(colors.accent.gamma_multiply(0.5), lit);
    painter.rect_filled(area, radius, shadow);
    // A pressed key sinks onto its edge.
    let face = egui::Rect::from_min_size(
        area.min + vec2(0.0, edge * lit),
        area.size() - vec2(0.0, edge),
    );
    let fill = colors.key.lerp_to_gamma(colors.accent, lit);
    painter.rect_filled(face, radius, fill);
    face
}

/// Draws the keys of the system, with those of the last stroke lit, what the stroke typed, and the
/// outlines of the last words.
pub(super) fn draw_board(app: &mut App, ui: &mut Ui) {
    let colors = palette(ui);
    card(ui, |ui| {
        let mut previewed = None;
        draw_heading(ui, |ui| {
            previewed = draw_board_list(app, ui, app.session.board_shape());
            draw_system_name(app, ui);
        });
        let keys = |n: u16| f32::from(n) / f32::from(KEY);
        let unit_of = |board: &Board| {
            let columns = keys(board.width).max(1.0);
            (ui.available_width() / columns).min(MAX_KEY)
        };
        // A preview fits in the place of the keyboard, so that nothing below moves.
        let height = unit_of(&app.board) * keys(app.board.height);
        let previewed = previewed.map(|shape| app.session.board_as(shape));
        let board = previewed.as_ref().unwrap_or(&app.board);
        let (columns, rows) = (keys(board.width), keys(board.height));
        let unit = unit_of(board).min(height / rows.max(1.0));
        let size = vec2(ui.available_width(), height);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let left = area.center().x - unit * columns / 2.0;
        let pressed = app.paper.chars().map(|c| c != ' ').collect::<Vec<_>>();
        for (i, key) in board.keys.iter().enumerate() {
            let pressed = key.index.and_then(|i| pressed.get(i).copied());
            let place = key.place;
            let lit = ui.ctx().animate_bool_with_time(
                ui.scope_id().with(("key", i)),
                pressed.unwrap_or(false),
                KEY_FADE,
            );
            let area_of_key = egui::Rect::from_min_size(
                pos2(
                    left + unit * keys(place.x),
                    area.top() + unit * keys(place.y),
                ),
                unit * vec2(keys(place.width), keys(place.height)),
            )
            .shrink(unit * 0.06);
            let face = paint_key(ui, area_of_key, unit, lit);
            let painter = ui.painter();
            painter.text(
                face.center(),
                Align2::CENTER_CENTER,
                key.letter,
                FontId::proportional(unit * 0.38),
                colors.weak.lerp_to_gamma(colors.on_accent, lit),
            );
        }
        let center = Layout::centered_and_justified(egui::Direction::TopDown);
        fixed_area(ui, STROKE_HEIGHT).with_layout(center, |ui| draw_last_stroke(app, ui));
        draw_suggestions(app, ui);
    });
}

/// Draws the name of the system at the end of a row, unless there is hardly any room for it.
fn draw_system_name(app: &App, ui: &mut Ui) {
    if ui.available_width() < SYSTEM_WIDTH {
        return;
    }
    let system = app.session.system_name();
    let name = short_system(system);
    let hint = fl!("board-system", system = system.to_string());
    let (name, hint) = match app.session.system_problem() {
        Some((status, why)) => (
            RichText::new(fl!("board-system-problem", system = name, status = status))
                .color(palette(ui).bad),
            format!("{hint}\n{why}"),
        ),
        None => (RichText::new(name).weak(), hint),
    };
    from_right(ui, |ui| {
        ui.add(egui::Label::new(name).selectable(false).truncate())
            .on_hover_text(hint);
    });
}

/// Draws the last stroke with its translation in the center.
fn draw_last_stroke(app: &App, ui: &mut Ui) {
    let Some((stroke, translation)) = &app.last_stroke else {
        ui.weak(fl!("board-empty"));
        return;
    };
    let mut text = LayoutJob::default();
    let format = |font, color| TextFormat {
        font_id: font,
        color,
        valign: Align::Center,
        ..TextFormat::default()
    };
    let stroke_format = format(FontId::monospace(18.0), palette(ui).accent);
    text.append(stroke, 0.0, stroke_format);
    let color = ui.visuals().text_color();
    let translation_format = format(FontId::proportional(18.0), color);
    text.append(&format!("  {translation}"), 0.0, translation_format);
    LongText::new(ui, ("last stroke", stroke, translation), text).show(ui);
}

/// Draws a suggested text with its outlines on one row, by its index among the suggestions.
fn draw_suggestion(ui: &mut Ui, index: usize, suggestion: &Suggestion, height: f32) {
    let colors = palette(ui);
    let mut outlines = LayoutJob::default();
    for (i, outline) in suggestion.outlines.iter().enumerate() {
        let (space, color) = if i == 0 {
            (0.0, colors.accent)
        } else {
            (ui.spacing().item_spacing.x, colors.weak)
        };
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        outlines.append(&outline.to_string(), space, TextFormat::simple(font, color));
    }
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_height(height);
        let id = ("suggestion", index, &suggestion.text);
        let text = RichText::new(suggestion.text.trim_end()).strong();
        LongText {
            width: size.x * SUGGESTION_TEXT,
            ..LongText::new(ui, id, text)
        }
        .show(ui);
        if suggestion.outlines.is_empty() {
            ui.add(egui::Label::new(RichText::new(fl!("suggestion-none")).weak()).truncate());
        } else {
            LongText::new(ui, ("outlines", id), outlines).show(ui);
        }
    });
}

/// Draws suggestions in an area of a height, which scrolls to the others, or a hint if there
/// are none.
fn draw_suggestion_list(
    ui: &mut Ui,
    id: &str,
    suggestions: &[Suggestion],
    hint: &str,
    height: f32,
) {
    let row = ui.text_style_height(&egui::TextStyle::Body);
    let mut child = fixed_area(ui, height);
    // The next row would otherwise show in the margin of the card.
    child.shrink_clip_rect(child.max_rect());
    child.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    child.spacing_mut().item_spacing.y = SUGGESTION_GAP;
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(&mut child, |ui| {
            if suggestions.is_empty() {
                ui.weak(hint);
            }
            for (i, suggestion) in suggestions.iter().enumerate() {
                draw_suggestion(ui, i, suggestion, row);
            }
        });
}

/// Draws the outlines of the last words.
fn draw_suggestions(app: &App, ui: &mut Ui) {
    draw_section(ui, &fl!("suggestions-title"));
    let hint = fl!("suggestions-empty");
    let row = ui.text_style_height(&egui::TextStyle::Body);
    let height = SUGGESTION_ROWS * (row + SUGGESTION_GAP) - SUGGESTION_GAP;
    draw_suggestion_list(ui, "suggestions", &app.suggestions, &hint, height);
}
