//! Cards with their headings, sections and lines.

use eframe::egui::{self, Align, Frame, Id, Layout, Margin, RichText, Sense, Ui, vec2};

use super::{TAB_HEIGHT, palette};

/// Space around the heading of a group of settings.
const GROUP_GAP: f32 = 8.0;

/// Space between the edge of a card and its contents.
pub(in crate::view) const CARD_MARGIN: f32 = 14.0;

/// Width of the outline of a card, which is outside of its margin.
pub(in crate::view) const CARD_OUTLINE: f32 = 1.0;

/// Radius of the corners of a card.
pub(in crate::view) const CARD_CORNER: u8 = 12;

/// Space between the edge of a notice over the bottom of the window and its contents.
pub(in crate::view) const NOTICE_MARGIN: Margin = Margin::symmetric(CARD_MARGIN as i8, 10);

/// Shape of the shadow of a card, whose color is in the [`Palette`](crate::theme::Palette).
const CARD_SHADOW: egui::Shadow = egui::Shadow {
    offset: [0, 3],
    blur: 14,
    spread: 0,
    color: egui::Color32::TRANSPARENT,
};

/// Returns the title of a card as it shows.
pub(in crate::view) fn card_title(ui: &Ui, title: &str) -> RichText {
    RichText::new(title).size(17.0).color(palette(ui).accent)
}

/// Draws a card.
pub(in crate::view) fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    card_with_margin(ui, CARD_MARGIN, contents)
}

/// Draws a card with another margin.
pub(in crate::view) fn card_with_margin<R>(
    ui: &mut Ui,
    margin: f32,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let colors = palette(ui);
    // What scrolls is clipped at the sides of the card.
    let clip = ui.clip_rect().expand2(vec2(CARD_MARGIN, 0.0));
    let painter = ui.painter().with_clip_rect(clip);
    let below = painter.add(egui::Shape::Noop);
    let card = Frame::new()
        .fill(colors.card)
        .stroke((CARD_OUTLINE, colors.card_edge))
        .corner_radius(CARD_CORNER)
        .inner_margin(Margin::same(margin as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        });
    let shadow = egui::Shadow {
        color: colors.shadow,
        ..CARD_SHADOW
    };
    painter.set(below, shadow.as_shape(card.response.rect, CARD_CORNER));
    card.inner
}

/// Name of the area of the button that the card of the settings hangs from.
const CARD_TAB: &str = "card-tab";

/// Paints `behind` a button what makes it a part of the card below, into which the area goes.
pub(in crate::view) fn paint_card_tab(ui: &Ui, behind: egui::layers::ShapeIdx, area: egui::Rect) {
    let colors = palette(ui);
    let corner = egui::CornerRadius {
        nw: CARD_CORNER,
        ne: CARD_CORNER,
        sw: 0,
        se: 0,
    };
    let outline = (CARD_OUTLINE, colors.card_edge);
    let inside = egui::StrokeKind::Inside;
    ui.painter().set(
        behind,
        egui::epaint::RectShape::new(area, corner, colors.card, outline, inside),
    );
    ui.data_mut(|d| d.insert_temp(Id::unique(CARD_TAB), area));
}

/// Opens the top of a card, whose right end is that of its tab, to that tab.
pub(in crate::view) fn join_card_tab(ui: &Ui, card: egui::Rect) {
    let Some(tab) = ui.data(|d| d.get_temp::<egui::Rect>(Id::unique(CARD_TAB))) else {
        return;
    };
    let colors = palette(ui);
    let painter = ui.painter();
    // The tab goes on over the outline of the card, and over its round corner at the right.
    let below = egui::Rect::from_x_y_ranges(
        tab.x_range(),
        card.top() - CARD_OUTLINE..=card.top() + CARD_OUTLINE,
    );
    let inside = below.shrink2(vec2(CARD_OUTLINE, 0.0));
    painter.rect_filled(inside, 0.0, colors.card);
    let corner = f32::from(CARD_CORNER);
    let corner = egui::Rect::from_min_max(
        card.right_top() - vec2(corner, 0.0),
        card.right_top() + vec2(0.0, corner),
    );
    painter.rect_filled(corner, 0.0, colors.card);
    let edge = card.right() - CARD_OUTLINE / 2.0;
    painter.vline(
        edge,
        card.top() - CARD_OUTLINE..=corner.bottom(),
        (CARD_OUTLINE, colors.card_edge),
    );
}

/// Draws the heading of a card, with the same line below as a row of tabs.
pub(in crate::view) fn draw_heading(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let mut inside = ui.available_rect_before_wrap();
    let top = inside.top() - CARD_MARGIN;
    inside.set_bottom(top + TAB_HEIGHT);
    let layout = Layout::left_to_right(Align::Center);
    let area = egui::UiBuilder::new().max_rect(inside.with_min_y(top));
    contents(&mut ui.new_child(area.layout(layout)));
    // The area itself would widen the card.
    ui.allocate_rect(inside, Sense::hover());
    draw_card_line(ui, inside);
}

/// Draws a line from edge to edge of a card, below an area between its margins.
pub(in crate::view) fn draw_card_line(ui: &Ui, area: egui::Rect) {
    let line = area.x_range().expand(CARD_MARGIN);
    // What scrolls in a card is clipped at its margins.
    let clip = ui.clip_rect().expand2(vec2(CARD_MARGIN, 0.0));
    ui.painter()
        .with_clip_rect(clip)
        .hline(line, area.bottom(), (1.0, palette(ui).border));
}

/// Draws the heading of a section of a card, which stands out from the settings under it.
pub(in crate::view) fn draw_section(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(section_title(ui, title));
    draw_section_line(ui);
}

/// Draws the line under the heading of a section, closer to it than other rows are.
pub(in crate::view) fn draw_section_line(ui: &mut Ui) {
    ui.add_space(-6.0);
    let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    draw_card_line(ui, space.with_max_y(space.center().y));
}

/// Draws the heading of a group of settings, with a note beside it that may be empty. The first
/// group has no space above it.
pub(in crate::view) fn draw_group(ui: &mut Ui, title: &str, note: &str) {
    let dense = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, GROUP_GAP);
    if ui.min_rect().height() > 1.0 {
        ui.add_space(14.0);
    }
    ui.scope(|ui| {
        // It is as high as its text, as the heading of `draw_section` is.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.horizontal(|ui| {
            ui.label(section_title(ui, title));
            if !note.is_empty() {
                ui.weak(note);
            }
        });
    });
    draw_section_line(ui);
    ui.spacing_mut().item_spacing.y = dense;
}

/// Returns the heading of a section of a card as it shows.
pub(in crate::view) fn section_title(ui: &Ui, title: &str) -> RichText {
    RichText::new(title).size(15.0).color(palette(ui).accent)
}
