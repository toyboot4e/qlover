//! Converts outlines into output strings or commands.

// TODO: make translations undoable.

#[cfg(test)]
mod test;

use crate::model::keys::Stroke;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Translation {
    translated: String,
}

#[derive(Debug, Clone, Default)]
pub struct Translator {
    //
}

impl Translator {
    pub fn new() -> Self {
        Self {}
    }

    pub fn translate(&mut self, _outline: &[Stroke]) -> Translation {
        // TODO: translate with dictionaries
        Translation {
            translated: "dummy".to_string(),
        }
    }
}
