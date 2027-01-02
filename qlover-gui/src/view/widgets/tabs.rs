//! Names of tabs.

use eframe::egui::{self, Color32, Sense, Ui, vec2};

use super::{CARD_CORNER, CARD_MARGIN, TAB_FADE, draw_card_line, focus_stroke, palette};

/// Width of a card below which the names of the tabs get smaller, to stay on one line.
pub(in crate::view) const NARROW_TABS: f32 = 410.0;

/// Widest padding at each side of the name of a tab.
const WIDEST_TAB_PADDING: f32 = 22.0;

/// Height of the line under the name of the open tab.
pub(super) const TAB_LINE: f32 = 2.0;

/// Height of a tab, all of which can be clicked, and of the heading of a card, which can be next to
/// tabs.
pub(super) const TAB_HEIGHT: f32 = 39.0;

/// Opacity of the color behind the name of a tab that is open or under the pointer. It is weaker
/// than in a button, as it fills more.
pub(in crate::view) const TAB_FILL: f32 = 0.12;

/// Strength of the color of a tab under the pointer, next to that of the open one.
const TAB_HOVER: f32 = 0.6;

/// Returns the padding at each side of the name of a tab, given the width that the tabs have.
pub(in crate::view) fn tab_padding(width: f32) -> f32 {
    if width < NARROW_TABS {
        8.0
    } else {
        CARD_MARGIN
    }
}

/// Draws the names of tabs with a line below, `raise` above where the next row of a card would be.
///
/// The names have a padding to click on, and start at the edge of the card. The `count` of them
/// share the space that is left, up to a point.
pub(in crate::view) fn draw_tab_row(
    ui: &mut Ui,
    raise: f32,
    count: usize,
    names: impl FnOnce(&mut Ui),
) {
    let mut inside = ui.available_rect_before_wrap();
    let least = tab_padding(inside.width());
    // The padding is needed before the names are drawn, so this takes the width that they last had,
    // which is infinite if they needed another line.
    let id = ui.next_auto_id().with("names");
    let share = |names: f32| {
        let share = (inside.width() + CARD_MARGIN - names) / (2.0 * count as f32);
        share.floor().clamp(least, WIDEST_TAB_PADDING.max(least))
    };
    let padding = ui.data(|d| d.get_temp::<f32>(id)).map_or(least, share);
    let mut area = inside.expand2(vec2(CARD_MARGIN, 0.0));
    area.set_top(inside.top() - raise);
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(area));
    row.spacing_mut().button_padding = vec2(padding, 0.0);
    row.spacing_mut().item_spacing = vec2(0.0, 0.0);
    row.spacing_mut().interact_size.y = TAB_HEIGHT;
    let left = row.cursor().left();
    let right = row.horizontal_wrapped(|ui| {
        names(ui);
        ui.cursor().left()
    });
    let drawn = if row.min_rect().height() > 1.5 * TAB_HEIGHT {
        f32::INFINITY
    } else {
        right.inner - left - 2.0 * padding * count as f32
    };
    ui.data_mut(|d| d.insert_temp(id, drawn));
    if share(drawn) != padding {
        ui.ctx()
            .request_discard("the tabs were laid out for other widths");
        ui.ctx().request_repaint();
    }
    inside.set_bottom(row.min_rect().bottom());
    // The area itself would widen the card.
    ui.allocate_rect(inside, Sense::hover());
    draw_card_line(ui, inside);
}

/// Draws the name of a tab as high as the row of its [`Ui`], which is filled and underlined if the
/// tab is open and lights up under the pointer. The `first` one is in the corner of the card.
pub(in crate::view) fn tab_name<'a>(
    ui: &mut Ui,
    open: bool,
    first: bool,
    text: impl egui::IntoAtoms<'a>,
) -> egui::Response {
    let colors = palette(ui);
    let id = ui.next_auto_id();
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let fade = |what, on| ui.ctx().animate_bool_with_time(id.with(what), on, TAB_FADE);
    let (hover, shown) = (fade("hover", hovered), fade("open", open));
    let color = colors.weak.lerp_to_gamma(colors.text, hover.max(shown));
    let visuals = ui.visuals_mut();
    visuals.widgets.inactive.fg_stroke.color = color;
    visuals.widgets.hovered.fg_stroke.color = color;
    let behind = ui.painter().add(egui::Shape::Noop);
    let name = egui::Button::selectable(open, text)
        .min_size(vec2(0.0, ui.spacing().interact_size.y))
        .fill(Color32::TRANSPARENT)
        .stroke(egui::Stroke::NONE);
    let name = ui.add(name);
    let mut area = name.rect;
    let painter = ui.painter();
    // Between two pixels, the line would look thinner under some names than under others.
    let pixel = 1.0 / ui.pixels_per_point();
    area.set_bottom(painter.round_to_pixel_center(area.bottom()) - 0.5 * pixel);
    let rounding = egui::CornerRadius {
        nw: if first { CARD_CORNER - 1 } else { 0 },
        ..egui::CornerRadius::ZERO
    };
    let selected = colors.accent.gamma_multiply(TAB_FILL);
    let hovered_line = colors.hover.gamma_multiply(TAB_HOVER * hover);
    let hovered = hovered_line.gamma_multiply(TAB_FILL);
    let fill = hovered.lerp_to_gamma(selected, shown);
    painter.set(behind, egui::Shape::rect_filled(area, rounding, fill));
    let line = area.with_min_y(area.bottom() - TAB_LINE);
    painter.rect_filled(line, 0.0, hovered_line.lerp_to_gamma(colors.accent, shown));
    if name.has_focus() {
        let inside = egui::StrokeKind::Inside;
        painter.rect_stroke(area, rounding, focus_stroke(ui), inside);
    }
    name
}
