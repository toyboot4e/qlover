//! The default English stenography system, built into qlover.

use std::sync::{Arc, LazyLock};

use crate::model::{
    keys::{LetterWithSide, StenoKeyboardLayout, Stroke},
    orthography::Orthography,
    systems::{StenoSystem, data::DataSystem},
};

/// `system.toml` of English Stenotype.
pub const SYSTEM_TOML: &str = include_str!("english/system.toml");

/// [`SYSTEM_TOML`] read once, as compiling its orthography rules takes a while.
static ENGLISH: LazyLock<DataSystem> = LazyLock::new(|| {
    DataSystem::from_toml(SYSTEM_TOML).expect("builtin English system should be valid")
});

/// English Stenotype, the system of Plover with the 23 keys of the Ward Stone Ireland layout.
#[derive(Debug, Clone)]
pub struct EnglishStenoSystem(DataSystem);

impl EnglishStenoSystem {
    /// Reads the [`EnglishStenoSystem`] from its builtin [`SYSTEM_TOML`].
    ///
    /// # Panics
    ///
    /// Panics if the builtin file is invalid, which is a bug.
    pub fn new() -> Self {
        Self(ENGLISH.clone())
    }

    /// Returns the [`DataSystem`] read from [`SYSTEM_TOML`].
    pub fn into_data(self) -> DataSystem {
        self.0
    }
}

impl Default for EnglishStenoSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl StenoSystem for EnglishStenoSystem {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn keyboard(&self) -> &StenoKeyboardLayout {
        self.0.keyboard()
    }

    fn hid_to_keys(&self, bits: u64) -> Vec<LetterWithSide> {
        self.0.hid_to_keys(bits)
    }

    fn undo_stroke(&self) -> Option<Stroke> {
        self.0.undo_stroke()
    }

    fn suffix_keys(&self) -> &[Stroke] {
        self.0.suffix_keys()
    }

    fn orthography(&self) -> &Arc<Orthography> {
        self.0.orthography()
    }
}
