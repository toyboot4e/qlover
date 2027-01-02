//! Rows that can be clicked as a whole, and what is at their ends.

use eframe::egui::{self, Align, Id, Layout, Sense, Ui, pos2, vec2};

use super::{CARD_MARGIN, ROW, TAB_FADE, TAB_FILL, TAB_LINE, focus_stroke, palette};

/// Space beside a choice or a checkbox that has its color.
const CHOICE_MARGIN: f32 = 3.0;

/// Radius of the corners of that color.
pub(in crate::view) const CHOICE_CORNER: f32 = 6.0;

/// Draws a checkbox that is alone in its row, all of which can be clicked and lights up.
pub(in crate::view) fn check_row(ui: &mut Ui, on: &mut bool, label: &str) -> egui::Response {
    let behind = ui.painter().add(egui::Shape::Noop);
    let check = ui.checkbox(on, label);
    fill_row(ui, behind, &check, false);
    check
}

/// Draws a title that opens and closes what is below it, all of whose row can be clicked and lights
/// up. Returns what `body` does if it is open.
pub(in crate::view) fn collapsing_row<R>(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    title: String,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let behind = ui.painter().add(egui::Shape::Noop);
    let list = ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = ROW;
        egui::CollapsingHeader::new(title)
            .id_salt(id)
            .show(ui, body)
    });
    let list = list.inner;
    fill_row(ui, behind, &list.header_response, false);
    list.body_returned
}

/// Draws one of a few choices in its row below their label, all of which can be clicked. It has the
/// color of what is open if it is `selected`, and lights up otherwise. The `note` after its text is
/// in a weak color.
pub(in crate::view) fn choice_row(
    ui: &mut Ui,
    selected: bool,
    text: impl Into<String>,
    note: String,
) -> egui::Response {
    choice_row_with_space(ui, selected, text, note, 0.0)
}

/// Draws a [`choice_row`] with `space` between its mark and its text, for a symbol.
pub(in crate::view) fn choice_row_with_space(
    ui: &mut Ui,
    selected: bool,
    text: impl Into<String>,
    note: String,
    space: f32,
) -> egui::Response {
    let behind = ui.painter().add(egui::Shape::Noop);
    let choice = ui.horizontal(|ui| {
        ui.add_space(CARD_MARGIN);
        ui.add(Radio {
            note,
            space,
            ..Radio::new(selected, text)
        })
    });
    fill_row(ui, behind, &choice.inner, selected);
    choice.inner
}

/// Draws what is behind a row with a label and a field, which lights up under the pointer. Returns
/// the row, which is clicked outside of the field.
pub(in crate::view) fn light_row(ui: &Ui, id: Id) -> egui::Response {
    let area = ui.max_rect();
    let mut row = area.with_max_y(area.top() + ROW);
    row.set_left(row.left() - CHOICE_MARGIN);
    let whole = ui.interact(row, id, Sense::click());
    // It is only a larger area of its field, which takes the focus by itself.
    let hovered = whole.contains_pointer() && ui.is_enabled();
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), hovered, TAB_FADE);
    let color = palette(ui).hover.gamma_multiply(TAB_FILL * hover);
    ui.painter().rect_filled(row, CHOICE_CORNER, color);
    whole
}

/// Lets a control be clicked up to the end of its row, and sets the color `behind` it.
pub(in crate::view) fn fill_row(
    ui: &Ui,
    behind: egui::layers::ShapeIdx,
    control: &egui::Response,
    selected: bool,
) {
    let mut row = control.rect;
    row.set_right(ui.max_rect().right());
    row.set_left(row.left() - CHOICE_MARGIN);
    let whole = ui.interact(row, control.id, control.sense);
    let hover = ui.ctx().animate_bool_with_time(
        control.id.with("row"),
        whole.hovered() && ui.is_enabled(),
        TAB_FADE,
    );
    let colors = palette(ui);
    let color = if selected {
        colors.accent.gamma_multiply(TAB_FILL)
    } else {
        colors.hover.gamma_multiply(TAB_FILL * hover)
    };
    ui.painter()
        .set(behind, egui::Shape::rect_filled(row, CHOICE_CORNER, color));
}

/// Returns the area of the next row of a card, from edge to edge.
pub(in crate::view) fn next_row(ui: &Ui) -> egui::Rect {
    let top = ui.cursor().top();
    let sides = ui.max_rect().x_range().expand(CARD_MARGIN);
    egui::Rect::from_x_y_ranges(sides, top..=top + ROW)
}

/// Fills the next row of a card from edge to edge, as the open one of a list. It has the line of an
/// open tab on the right if what it opens is `beside` it.
pub(in crate::view) fn paint_shown_row(ui: &Ui, beside: bool) {
    let accent = palette(ui).accent;
    let row = next_row(ui);
    ui.painter()
        .rect_filled(row, 0.0, accent.gamma_multiply(TAB_FILL));
    if beside {
        let line = row.with_min_x(row.right() - TAB_LINE);
        ui.painter().rect_filled(line, 0.0, accent);
    }
}

/// Sets the color `behind` a row of a card from edge to edge, which lights up under the pointer.
pub(in crate::view) fn light_edge_row(
    ui: &Ui,
    behind: egui::layers::ShapeIdx,
    row: &egui::Response,
    lights: bool,
) {
    let id = row.id.with("row");
    let hover = ui
        .ctx()
        .animate_bool_with_time(id, lights && row.hovered(), TAB_FADE);
    let color = palette(ui).hover.gamma_multiply(TAB_FILL * hover);
    ui.painter()
        .set(behind, egui::Shape::rect_filled(row.rect, 0.0, color));
}

/// Choice of one among others, with a mark that is filled if it is selected.
///
/// It is for choices that stay in sight. A list that drops down marks the selected item instead.
pub(in crate::view) struct Radio {
    /// Whether it is the one.
    pub(in crate::view) selected: bool,
    /// What it stands for, cut if it is too long.
    pub(in crate::view) text: String,
    /// What follows the text in a weak color, as it is no part of the name.
    pub(in crate::view) note: String,
    /// What it reacts to.
    pub(in crate::view) sense: Sense,
    /// Identity, if it is not to depend on the place.
    pub(in crate::view) id: Option<Id>,
    /// Space for a symbol before the text.
    pub(in crate::view) space: f32,
}

impl Radio {
    /// Creates a choice that can be clicked.
    pub(in crate::view) fn new(selected: bool, text: impl Into<String>) -> Self {
        Self {
            selected,
            text: text.into(),
            note: String::new(),
            sense: Sense::click(),
            id: None,
            space: 0.0,
        }
    }
}

impl egui::Widget for Radio {
    fn ui(self, ui: &mut Ui) -> egui::Response {
        let colors = palette(ui);
        let mark = ui.spacing().icon_width;
        let gap = ui.spacing().icon_spacing + self.space;
        // In a layout that wraps, the button can go to the next line, which has the whole width.
        let room = if ui.layout().main_wrap() {
            ui.max_rect().width()
        } else {
            ui.available_width()
        };
        let font = egui::TextStyle::Button.resolve(ui.style());
        let mut job = egui::text::LayoutJob::default();
        for (part, color) in [(&self.text, colors.text), (&self.note, colors.weak)] {
            job.append(part, 0.0, egui::TextFormat::simple(font.clone(), color));
        }
        let label = self.text + &self.note;
        let text = egui::WidgetText::from(job).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (room - mark - gap).max(0.0),
            egui::TextStyle::Button,
        );
        let height = text.size().y.max(ui.spacing().interact_size.y);
        let (auto_id, area) = ui.allocate_space(vec2(mark + gap + text.size().x, height));
        let choice = ui.interact(area, self.id.unwrap_or(auto_id), self.sense);
        choice.widget_info(|| {
            let role = egui::accesskit::Role::RadioButton;
            egui::WidgetInfo::selected(role, ui.is_enabled(), self.selected, &label)
        });
        let hover = ui.ctx().animate_bool_with_time(
            choice.id.with("hover"),
            choice.hovered() || choice.has_focus(),
            TAB_FADE,
        );
        let center = pos2(area.left() + mark / 2.0, area.center().y);
        paint_mark(ui, center, self.selected, hover);
        let painter = ui.painter();
        let at = pos2(
            area.left() + mark + gap,
            area.center().y - text.size().y / 2.0,
        );
        let is_cut = text.elided;
        painter.galley(at, text, colors.text);
        if choice.has_focus() {
            let inside = egui::StrokeKind::Inside;
            painter.rect_stroke(
                area.expand2(vec2(CHOICE_MARGIN, 0.0)),
                CHOICE_CORNER,
                focus_stroke(ui),
                inside,
            );
        }
        if is_cut {
            choice.on_hover_text(label)
        } else {
            choice
        }
    }
}

/// Paints the mark of a [`Radio`], given how far it is lit by the pointer.
fn paint_mark(ui: &Ui, center: egui::Pos2, selected: bool, hover: f32) {
    let colors = palette(ui);
    let size = ui.spacing().icon_width;
    let ring = if selected {
        colors.accent
    } else {
        colors.control_border.lerp_to_gamma(colors.hover, hover)
    };
    let painter = ui.painter();
    painter.circle_stroke(center, size / 2.0 - 1.0, (1.5, ring));
    if selected {
        painter.circle_filled(center, size / 4.0, colors.accent);
    }
}

/// Draws the rest of a row from its right end.
pub(in crate::view) fn from_right<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), contents)
        .inner
}

/// Draws the rest of a row with `end` at its right, which is drawn from there, and then `start` in
/// the space left. Returns what both do, with that of `start` first.
pub(in crate::view) fn split_row<A, B>(
    ui: &mut Ui,
    end: impl FnOnce(&mut Ui) -> B,
    start: impl FnOnce(&mut Ui) -> A,
) -> (A, B) {
    from_right(ui, |ui| {
        let end = end(ui);
        let start = ui.with_layout(Layout::left_to_right(Align::Center), start);
        (start.inner, end)
    })
}
