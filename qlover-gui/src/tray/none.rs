//! Stands in for the tray icon where there is none.
//!
//! winit cannot hide a window on Wayland, and not every Linux desktop has a tray.

use eframe::egui;

use crate::app::TrayAction;

/// Icon that never is.
pub(crate) enum Tray {}

impl Tray {
    /// Returns `None`.
    pub(crate) fn new(_ctx: &egui::Context) -> Option<Self> {
        None
    }

    /// Returns what the user picked since the last call.
    pub(crate) fn actions(&self) -> Vec<TrayAction> {
        match *self {}
    }

    /// Shows whether the engine types.
    pub(crate) fn show_output(&mut self, _enabled: bool) {
        match *self {}
    }
}
