//! A collection of builtin stenography systems.

// TODO: name it keyboard etc?

use crate::model::keys::{LetterWithSide, StenoKeyboardLayout, Stroke};

pub mod en;

/// Steno system: a keyboard layout and how device keys map onto it.
pub trait StenoSystem {
    /// Returns the [`StenoKeyboardLayout`] of the system.
    fn keyboard(&self) -> &StenoKeyboardLayout;

    /// Converts a Plover HID key bitmask into the [`LetterWithSide`] keys of the system.
    fn hid_to_keys(&self, bits: u64) -> Vec<LetterWithSide>;

    /// Returns the [`Stroke`] that undoes the last translation when no dictionary maps it.
    fn undo_stroke(&self) -> Option<Stroke>;

    /// Returns the keys, each as a [`Stroke`], that may be folded into a stroke as a suffix.
    ///
    /// They are tried in order when a stroke has no translation of its own.
    fn suffix_keys(&self) -> &[Stroke];
}
