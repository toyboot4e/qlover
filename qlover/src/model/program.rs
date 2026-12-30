//! Programs of steno systems, for logic that a system file cannot describe.
//!
//! A [`Program`] translates the strokes that no dictionary does. It keeps nothing itself: the
//! translator stores a state with each translation, so that undo brings back the one before, and a
//! mode that undo leaves alone. [`wasm`] runs programs in WebAssembly modules.

#[cfg(test)]
pub(crate) mod test;

mod typist;
pub mod wasm;

pub(crate) use typist::Typist;

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::dictionary::Outline;

/// Stroke for a [`Program`] to translate, with what came before it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrokeRequest {
    /// Stroke in canonical notation.
    pub stroke: String,
    /// State of the last translation by the program that undo can reach, or `null`.
    pub state: Value,
    /// Whether the last translation is by the program, so that its text is right before the
    /// cursor.
    pub continues: bool,
    /// Whether there is a translation to undo.
    pub undoable: bool,
    /// Mode that the program last set, or `null`.
    pub mode: Value,
}

/// Translation of a [`StrokeRequest`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrokeReply {
    /// Output in the syntax of dictionaries, or `None` for a stroke that translates to nothing and
    /// leaves no translation to undo.
    #[serde(default)]
    pub output: Option<String>,
    /// State to keep with the translation.
    #[serde(default)]
    pub state: Value,
    /// Mode from now on, or `None` to keep it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Value>,
}

/// Text for a [`Program`] to turn into keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderRequest {
    /// Text to type, with that held back last time at the start.
    pub text: String,
    /// Mode that the program last set, or `null`.
    pub mode: Value,
    /// Whether a key follows that types no text, so that the program can hold nothing back.
    pub end: bool,
}

/// What to type for a [`RenderRequest`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderReply {
    /// What to type, in order.
    pub keys: Vec<Keys>,
    /// Number of characters at the end of the text to hold back until more text follows.
    #[serde(default)]
    pub held: usize,
}

/// Piece of a [`RenderReply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keys {
    /// Text to type as it is.
    Text(String),
    /// Text to type by its keys, for an input method to read.
    Type(String),
    /// Key combination to press, as in `{#…}`.
    Press(String),
}

/// Logic of a steno system that translates the strokes that no dictionary does.
///
/// The same request has the same answer.
pub trait Program: fmt::Debug + Send + Sync {
    /// Translates a stroke, or returns `None` if it has no translation.
    fn translate(&self, request: &StrokeRequest) -> Option<StrokeReply>;

    /// Turns text into keys, or returns `None` to type it as it is.
    fn render(&self, request: &RenderRequest) -> Option<RenderReply>;

    /// Finds outlines that write a text, the best ones first.
    fn look_up(&self, text: &str) -> Vec<Outline>;
}
