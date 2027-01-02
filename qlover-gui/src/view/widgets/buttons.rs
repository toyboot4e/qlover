//! Buttons, with a frame or without.

use eframe::egui::{self, Ui};

use super::{TAB_FADE, focus_stroke, palette, set_label};

/// Opacity of the color behind a control without a frame under the pointer.
const SOFT_HOVER: f32 = 0.08;

/// Opacity of the color behind such a control that is open.
const SOFT_OPEN: f32 = 0.2;

/// Rounding of the color behind such a control.
const SOFT_CORNER: u8 = 8;

/// Takes away the frames of the controls, which then show by [`soft_control`].
pub(in crate::view) fn hide_frames(ui: &mut Ui) {
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.weak_bg_fill = egui::Color32::TRANSPARENT;
        widget.bg_fill = egui::Color32::TRANSPARENT;
        widget.bg_stroke = egui::Stroke::NONE;
    }
}

/// Draws a control without a frame, which has a soft color behind it while what it opens shows or
/// while it is under the pointer.
pub(in crate::view) fn soft_control(
    ui: &mut Ui,
    draw: impl FnOnce(&mut Ui) -> egui::Response,
) -> egui::Response {
    let behind = ui.painter().add(egui::Shape::Noop);
    let control = draw(ui);
    let open = is_popup_open(ui, &control);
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
    control
}

/// Returns whether the list or the menu that drops down from a control is open.
pub(super) fn is_popup_open(ui: &Ui, control: &egui::Response) -> bool {
    egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(control))
}

/// Returns the width of the text of a button on one line.
pub(in crate::view) fn button_text_width(ui: &Ui, text: &str) -> f32 {
    let wrap = Some(egui::TextWrapMode::Extend);
    let text = egui::WidgetText::from(text);
    let text = text.into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Button);
    text.size().x
}

/// Gives what can be clicked in a popup the frames that it has elsewhere, which egui leaves out as
/// in a menu.
pub(in crate::view) fn show_frames(ui: &mut Ui) {
    let widgets = ui.ctx().global_style().visuals.widgets.clone();
    ui.visuals_mut().widgets = widgets;
}

/// Button that tells what it does under the pointer, or why it is disabled.
pub(in crate::view) struct ActionButton {
    /// What it shows.
    text: egui::WidgetText,
    /// Its name for accessibility, if that is not what it shows.
    label: Option<String>,
    /// What it does.
    hint: Option<egui::WidgetText>,
    /// Why it is disabled, if it is.
    disabled: Option<egui::WidgetText>,
}

impl ActionButton {
    /// Creates a button that is enabled.
    pub(in crate::view) fn new(text: impl Into<egui::WidgetText>) -> Self {
        Self {
            text: text.into(),
            label: None,
            hint: None,
            disabled: None,
        }
    }

    /// Names the button for accessibility.
    pub(in crate::view) fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Tells what the button does.
    pub(in crate::view) fn hint(mut self, hint: impl Into<egui::WidgetText>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Disables the button unless it is `possible`, and tells `why` it is not.
    pub(in crate::view) fn enabled(
        mut self,
        possible: bool,
        why: impl Into<egui::WidgetText>,
    ) -> Self {
        self.disabled = (!possible).then(|| why.into());
        self
    }

    /// Draws the button, and returns whether it was clicked.
    pub(in crate::view) fn clicked(self, ui: &mut Ui) -> bool {
        let mut button = ui.add_enabled(self.disabled.is_none(), egui::Button::new(self.text));
        if let Some(label) = self.label {
            set_label(ui, &button, &label);
        }
        if let Some(hint) = self.hint {
            button = button.on_hover_text(hint);
        }
        if let Some(why) = self.disabled {
            button = button.on_disabled_hover_text(why);
        }
        button.clicked()
    }
}
