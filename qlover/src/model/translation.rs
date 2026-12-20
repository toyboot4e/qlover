//! Converts outlines into output strings or commands.

// TODO: make translations undoable.

#[cfg(test)]
mod test;

use crate::model::keys::Stroke;

/// Result of translating an outline.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Translation {
    /// Text that the outline translates to.
    translated: String,
}

/// Translates outlines into [`Translation`]s.
#[derive(Debug, Clone, Default)]
pub struct Translator {
    //
}

impl Translator {
    /// Creates a [`Translator`].
    pub fn new() -> Self {
        Self {}
    }

    /// Translates an outline of [`Stroke`]s.
    ///
    /// Returns a placeholder for now.
    pub fn translate(&mut self, _outline: &[Stroke]) -> Translation {
        // TODO: translate with dictionaries
        Translation {
            translated: "dummy".to_string(),
        }
    }
}
