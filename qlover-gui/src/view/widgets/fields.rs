//! Text fields with their buttons.

use eframe::egui::{self, Margin, TextEdit, Ui, text::CCursorRange};

use super::{focus_stroke, long_field, set_label, split_row};
use crate::app::NamingEnd;

/// Draws a [`long_field`] with the frame of a text field.
pub(in crate::view) fn framed_field(
    ui: &mut Ui,
    id: &str,
    edit: TextEdit<'_>,
    margin: Margin,
    width: f32,
) -> egui::Response {
    let background = ui.painter().add(egui::Shape::Noop);
    let response = long_field(ui, id, edit, margin, width);
    let visuals = ui.visuals();
    let style = visuals.widgets.style(&response);
    let stroke = if response.has_focus() {
        focus_stroke(ui)
    } else {
        style.bg_stroke
    };
    let (rect, radius) = (response.rect, style.corner_radius);
    let fill = visuals.text_edit_bg_color();
    ui.painter()
        .set(background, egui::Shape::rect_filled(rect, radius, fill));
    ui.painter()
        .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    response
}

/// Returns the margin of a text field as high as a button.
pub(in crate::view) fn field_margin(ui: &Ui) -> Margin {
    ui.spacing().button_padding.into()
}

/// Returns whether enter was pressed in a text field.
pub(in crate::view) fn entered(ui: &Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// Returns how the user ends the text field of a name, if so.
pub(in crate::view) fn naming_end(ui: &Ui, field: &egui::Response) -> Option<NamingEnd> {
    if entered(ui, field) {
        Some(NamingEnd::Enter)
    } else if field.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        Some(NamingEnd::Leave)
    } else {
        (!field.has_focus()).then_some(NamingEnd::Cancel)
    }
}

/// How the user answers a text field with a button.
pub(in crate::view) struct FieldAnswer {
    /// Whether the button was clicked.
    pub(in crate::view) button: bool,
    /// Whether enter was pressed in the field.
    pub(in crate::view) enter: bool,
}

/// Draws a text field, whose name shows under the pointer, with its buttons at the right. They are
/// drawn from the right, and tell whether the one that takes the text was clicked.
pub(in crate::view) fn draw_field_row(
    ui: &mut Ui,
    name: &str,
    edit: TextEdit<'_>,
    buttons: impl FnOnce(&mut Ui) -> bool,
) -> FieldAnswer {
    let row = ui.horizontal(|ui| {
        split_row(ui, buttons, |ui| {
            let (margin, width) = (field_margin(ui), ui.available_width());
            let field = framed_field(ui, name, edit, margin, width);
            set_label(ui, &field, name);
            let enter = entered(ui, &field);
            field.on_hover_text(name);
            enter
        })
    });
    let (enter, button) = row.inner;
    FieldAnswer { button, enter }
}

/// Gives a text field the keyboard focus with its text selected, so that typing replaces it.
pub(in crate::view) fn focus_field(ui: &Ui, field: &egui::Response, text: &str) {
    field.request_focus();
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), field.id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::select_all_str(text)));
    state.store(ui.ctx(), field.id);
}
