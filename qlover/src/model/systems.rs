//! A collection of builtin stenography systems.

// TODO: name it keyboard etc?

use crate::model::keys::{LetterWithSide, StenoKeyboardLayout};

pub mod en;

/// Steno system: a keyboard layout and how device keys map onto it.
pub trait StenoSystem {
    /// Returns the [`StenoKeyboardLayout`] of the system.
    fn keyboard(&self) -> &StenoKeyboardLayout;

    /// Converts a Plover HID key bitmask into the [`LetterWithSide`] keys of the system.
    fn hid_to_keys(&self, bits: u64) -> Vec<LetterWithSide>;
}
