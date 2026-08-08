//! A collection of builtin stenography systems.

// TODO: name it keyboard etc?

use crate::stroke::{LetterWithSide, StenoKeyboardLayout};

pub mod en;

pub trait StenoSystem {
    /// Returns the steno keyboard
    fn keyboard(&self) -> StenoKeyboardLayout;

    /// Plover HID support: convert HID input to steno letters.
    fn hid_to_keys(&self, bits: u64) -> Vec<LetterWithSide>;
}
