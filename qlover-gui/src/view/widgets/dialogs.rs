//! Dialogs and what windows over the others share.

use eframe::egui::{self, Frame, Id, RichText, Ui};

use super::{ActionButton, card_title, draw_heading, from_right, palette, split_row};
use crate::i18n::fl;

/// Width of a dialog that asks for a confirmation.
const CONFIRM_WIDTH: f32 = 360.0;

/// Draws the buttons that end a dialog or a form, at its right with the one that acts last. Returns
/// whether that one was clicked, and whether the other one was.
pub(in crate::view) fn draw_answers(
    ui: &mut Ui,
    cancel: &str,
    act: impl FnOnce(&mut Ui) -> bool,
) -> (bool, bool) {
    let row = ui.horizontal(|ui| {
        from_right(ui, |ui| {
            let acts = act(ui);
            (acts, ui.button(cancel).clicked())
        })
    });
    row.inner
}

/// Asks in a dialog over the rest of the window whether to do what cannot be undone. Returns the
/// answer once there is one.
pub(in crate::view) fn confirm(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    act: &str,
    contents: impl FnOnce(&mut Ui),
) -> Option<bool> {
    let frame = Frame::window(&ctx.global_style());
    let modal = egui::Modal::new(Id::unique(id)).frame(frame);
    let modal = modal.show(ctx, |ui| {
        ui.set_width(CONFIRM_WIDTH);
        let closes = draw_window_heading(ui, |ui| {
            ui.add(egui::Label::new(card_title(ui, title)).truncate());
        });
        contents(ui);
        ui.label(fl!("dialog-final"));
        let (acts, cancels) = draw_answers(ui, &fl!("dialog-cancel"), |ui| {
            let act = RichText::new(act).color(palette(ui).bad);
            ui.button(act).clicked()
        });
        (acts, closes || cancels)
    });
    let (acts, cancels) = modal.inner;
    if acts {
        Some(true)
    } else {
        (cancels || modal.should_close()).then_some(false)
    }
}

/// Draws the heading of a window as that of a card, and returns whether the user closes the window.
pub(in crate::view) fn draw_window_heading(ui: &mut Ui, title: impl FnOnce(&mut Ui)) -> bool {
    let mut closes = false;
    draw_heading(ui, |ui| {
        let close = ActionButton::new("×")
            .label(fl!("dialog-close"))
            .hint(fl!("dialog-close-hint"));
        ((), closes) = split_row(ui, |ui| close.clicked(ui), title);
    });
    closes
}
