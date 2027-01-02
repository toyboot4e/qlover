//! Stands in for the tray icon where there is none.

use eframe::egui;

use crate::app::TrayAction;

/// Icon that never is.
pub(crate) enum Tray {}

impl Tray {
    /// Returns `None`.
    pub(crate) fn new(_ctx: &egui::Context) -> Option<Self> {
        None
    }

    /// Returns whether the icon can show the window again once it is hidden.
    pub(crate) fn shows_window(&self) -> bool {
        match *self {}
    }

    /// Returns what the user picked since the last call.
    pub(crate) fn actions(&self) -> Vec<TrayAction> {
        match *self {}
    }

    /// Shows whether the engine types.
    pub(crate) fn show_output(&mut self, _enabled: bool) {
        match *self {}
    }

    /// Shows the text again, which may be in another language now.
    pub(crate) fn translate(&self) {
        match *self {}
    }
}
