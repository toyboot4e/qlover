//! Stenography systems: their keys, how device keys map onto them, and their rules.
//!
//! None is built in.

use alloc::{string::String, vec::Vec};

use crate::{
    keys::{LetterWithSide, StenoKeyboardLayout, Stroke},
    program::Program,
    spelling::Spelling,
};

/// Keys whose text wraps the translation of the rest of a stroke, as Pinchord's `-s` adds an `s`.
///
/// They apply to a stroke without a translation of its own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AffixKeys {
    /// Text before the translation for each chord of the keys that prefix it, the empty one
    /// included.
    pub prefixes: Vec<(Stroke, String)>,
    /// Text after the translation for each chord of the keys that suffix it.
    pub suffixes: Vec<(Stroke, String)>,
}

impl AffixKeys {
    /// Returns whether there are none.
    pub fn is_empty(&self) -> bool {
        self.prefixes.is_empty() && self.suffixes.is_empty()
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

    /// Returns the [`AffixKeys`] of the system.
    fn affix_keys(&self) -> &AffixKeys;

    /// Returns the [`Spelling`] of words with suffixes.
    fn spelling(&self) -> &dyn Spelling;

    /// Returns the [`Program`] that translates the strokes that no dictionary does, if any.
    fn program(&self) -> Option<&dyn Program>;
}
