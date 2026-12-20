//! Stenography systems: their keys, how device keys map onto them, and their rules.
//!
//! A system is read from a `system.toml` file into a [`data::DataSystem`]. English Stenotype is
//! built in as [`en::EnglishStenoSystem`].

use std::sync::Arc;

use crate::model::{
    keys::{LetterWithSide, StenoKeyboardLayout, Stroke},
    orthography::Orthography,
};

pub mod data;
pub mod en;

/// Steno system built into qlover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinSystem {
    /// English Stenotype, as [`en::EnglishStenoSystem`].
    English,
}

impl BuiltinSystem {
    /// Every builtin system.
    pub const ALL: [Self; 1] = [Self::English];

    /// Returns the name that a profile gives the system, as in `builtin:english`.
    pub fn name(self) -> &'static str {
        match self {
            Self::English => "english",
        }
    }

    /// Looks up a builtin system by its [`name`](Self::name).
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    /// Reads the system from its builtin `system.toml`.
    pub fn load(self) -> data::DataSystem {
        match self {
            Self::English => en::EnglishStenoSystem::new().into_data(),
        }
    }
}

/// Steno system: a keyboard layout and how device keys map onto it.
pub trait StenoSystem {
    /// Returns the name of the system, such as `English Stenotype`.
    fn name(&self) -> &str;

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

    /// Returns the [`Orthography`] that adds suffixes to words.
    fn orthography(&self) -> &Arc<Orthography>;
}
