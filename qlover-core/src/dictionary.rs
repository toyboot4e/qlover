//! Outlines and what dictionaries translate them to.

use alloc::{
    borrow::ToOwned,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::keys::{DigitNotation, KeySide, LetterWithSide, StenoKeyboardLayout, Stroke};

/// Dictionaries of a profile, which translate strokes together.
///
/// The strokes are of the [`StenoKeyboardLayout`] that comes with them.
pub trait Dictionary {
    /// Looks up the [`Output`] of an outline, or returns `None` if it is
    /// [`Output::DELETED`].
    fn get(&self, outline: &[Stroke], layout: &StenoKeyboardLayout) -> Option<Output>;

    /// Looks up a stroke that translates only right after the last translation, given the outline
    /// and the [`Output`] of that.
    fn get_sustained(
        &self,
        stroke: Stroke,
        last: &[Stroke],
        last_output: &Output,
        layout: &StenoKeyboardLayout,
    ) -> Option<Output>;

    /// Returns the number of strokes in the longest outline.
    fn longest_outline(&self) -> usize;
}

/// Digit notation of Plover's English system, read only to load Plover dictionaries.
pub const PLOVER_ENGLISH_DIGITS: DigitNotation<'static> = DigitNotation {
    number_key: key('#', KeySide::None),
    digits: &[
        ('1', key('S', KeySide::Left)),
        ('2', key('T', KeySide::Left)),
        ('3', key('P', KeySide::Left)),
        ('4', key('H', KeySide::Left)),
        ('5', key('A', KeySide::Left)),
        ('0', key('O', KeySide::Left)),
        ('6', key('F', KeySide::Right)),
        ('7', key('P', KeySide::Right)),
        ('8', key('L', KeySide::Right)),
        ('9', key('T', KeySide::Right)),
    ],
};

/// Creates a [`LetterWithSide`] in a constant.
const fn key(letter: char, side: KeySide) -> LetterWithSide {
    LetterWithSide { letter, side }
}

/// Sequence of strokes, each in string notation.
///
/// # Serialization format
///
/// An outline is serialized as one string of its strokes joined with `/`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Outline(pub Vec<String>);

impl Outline {
    /// Writes [`Stroke`]s in canonical notation of a [`StenoKeyboardLayout`].
    pub fn from_strokes(strokes: &[Stroke], layout: &StenoKeyboardLayout) -> Self {
        let notations = strokes.iter().map(|&s| layout.canoncial_from_stroke(s));
        Self(notations.collect())
    }

    /// Reads an outline typed by the user, with strokes separated by `/` or spaces, in the notation
    /// of a [`StenoKeyboardLayout`] or with [`PLOVER_ENGLISH_DIGITS`].
    ///
    /// Returns `None` if there is no stroke or one does not parse.
    pub fn parse(text: &str, layout: &StenoKeyboardLayout) -> Option<Self> {
        let strokes = text
            .split(|c: char| c == '/' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if strokes.is_empty() {
            return None;
        }
        Self(strokes).normalize(layout, Some(&PLOVER_ENGLISH_DIGITS))
    }

    /// Rewrites each stroke in canonical notation of a [`StenoKeyboardLayout`], reading the digits
    /// of a [`DigitNotation`].
    ///
    /// Returns `None` if a stroke does not parse.
    pub fn normalize(
        &self,
        layout: &StenoKeyboardLayout,
        digits: Option<&DigitNotation>,
    ) -> Option<Self> {
        self.0
            .iter()
            .map(|s| {
                let stroke = layout.parse_stroke_with_digits(s, digits)?;
                Some(layout.canoncial_from_stroke(stroke))
            })
            .collect::<Option<Vec<_>>>()
            .map(Self)
    }
}

impl fmt::Display for Outline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
        for (i, s) in self.0.iter().enumerate() {
            write!(f, "{}", s)?;
            if i != self.0.len() - 1 {
                write!(f, "/")?;
            }
        }
        Ok(())
    }
}

impl Serialize for Outline {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.0.join("/").serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Outline {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        let ss = s.split("/").map(|s| s.to_string()).collect::<Vec<_>>();
        Ok(Self(ss))
    }
}

/// Translation of an [`Outline`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Output {
    /// Text to type.
    String(String),
}

impl Output {
    /// Text of an entry that hides the outline from later dictionaries, in any case.
    pub const DELETED: &'static str = "{plover:deleted}";

    /// Tells if the output is [`DELETED`](Self::DELETED), which translates to nothing.
    pub fn is_deleted(&self) -> bool {
        let Self::String(text) = self;
        text.eq_ignore_ascii_case(Self::DELETED)
    }
}
