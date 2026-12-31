//! Widths of what is in the bar.

#[cfg(test)]
mod test;

use super::{DOT_BUTTON, MIN_PROFILE};
use crate::view::widgets::LIST_WIDTH;

/// Space that the connection has at least in a wide bar, which cuts longer ones.
const STATUS_WIDTH: f32 = 130.0;

/// Narrowest button with the symbol of the layout and the letter.
const LAYOUT_BUTTON: f32 = 28.0;

/// Narrowest line of the bar with a name beside the gear.
const NAMED_GEAR: f32 = 480.0;

/// Widths that the contents of the bar ask for.
#[derive(Debug, Clone, Copy)]
pub(super) struct Contents {
    /// Whole line.
    pub(super) line: f32,
    /// Space between two controls.
    pub(super) gap: f32,
    /// Space before the first control.
    pub(super) start: f32,
    /// List of the profiles with the name of the profile in full.
    pub(super) profile: f32,
    /// Switch of the output.
    pub(super) output: f32,
    /// Button of the settings as it was last drawn.
    pub(super) settings: f32,
    /// Name beside the gear in that button.
    pub(super) settings_name: f32,
    /// Connection in full.
    pub(super) connection: f32,
    /// Least that is left to the connection.
    pub(super) least_status: f32,
}

/// Widths that the controls of the bar get. The connection takes what they leave.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BarLayout {
    /// Widest that the list of the profiles gets.
    pub(super) profile: f32,
    /// Button of the layout, unless there is no room for it.
    pub(super) layout_button: Option<f32>,
    /// Space between the buttons at the right.
    pub(super) button_gap: f32,
    /// Whether the name of the settings is beside their gear.
    pub(super) names_settings: bool,
}

impl Contents {
    /// Shares the line among the controls. In a narrow bar, the name of the profile matters more
    /// than the button of the layout.
    pub(super) fn lay_out(&self) -> BarLayout {
        let Self { line, gap, .. } = *self;
        let rest = line - self.start - self.output - self.settings - 3.0 * gap;
        // The names of what is connected tell more than that of the settings.
        let others =
            self.start + self.output + self.profile.max(MIN_PROFILE) + 2.0 * DOT_BUTTON + 4.0 * gap;
        let names_settings =
            line >= NAMED_GEAR && others + self.settings_name + self.connection <= line;
        let spare = rest - self.profile.clamp(MIN_PROFILE, LIST_WIDTH) - self.least_status;
        // Without frames, the buttons at the right can do without the space between them.
        let narrow_gap = if spare >= DOT_BUTTON + gap { gap } else { 0.0 };
        let layout_button = (spare + gap - 2.0 * narrow_gap).min(DOT_BUTTON);
        let layout_button = (layout_button >= LAYOUT_BUTTON).then_some(layout_button);
        let (rest, button_gap) = match layout_button {
            Some(width) => (rest + gap - 2.0 * narrow_gap - width, narrow_gap),
            None => (rest, gap),
        };
        // A long name takes what the others leave, but does not hide the connection.
        let profile = (rest - STATUS_WIDTH).max(LIST_WIDTH.min(rest - self.least_status));
        BarLayout {
            profile: profile.max(MIN_PROFILE),
            layout_button,
            button_gap,
            names_settings,
        }
    }
}
