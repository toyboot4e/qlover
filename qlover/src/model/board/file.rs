//! Drawn keyboards read from TOML files instead of code.
//!
//! ```toml
//! format = 1
//! name = "My keyboard"
//! machine = "plover-hid"
//! rows = [
//!     { x = 0, y = 0, keys = "S1- T- P- H- *1" },
//!     { x = 6, y = 0, height = 2, keys = "*3 _" },
//!     { x = 2, y = 2.5, keys = "#1 A- O-" },
//! ]
//! ```
//!
//! The keys of a row lie next to each other, from its left and top edges on. Lengths are in plain
//! keys, down to quarters of one. The keys have the names of the [`Machine`] in a keymap, or `_`
//! for one that never strokes. Those of an `optional` row show only while they press a steno key.

#[cfg(test)]
mod test;

use serde::Deserialize;
use thiserror::Error;

use super::{KEY, Place};
use crate::input::Machine;

/// Version of the format of the file that qlover reads.
pub(crate) const FORMAT: u32 = 1;

/// Name of a key that never strokes.
const UNUSED: &str = "_";

/// Largest length in a file, in plain keys, which keeps the sums of lengths in range.
const MAX_LENGTH: u16 = 100;

/// Error of reading the file of a drawn keyboard.
#[derive(Debug, Error)]
pub(crate) enum BoardFileError {
    /// The file is not valid TOML, or lacks a field.
    #[error(transparent)]
    Toml(#[from] toml::de::Error),
    /// The file is in a format that qlover does not read.
    #[error("board format {0} is not supported; Qlover reads format {FORMAT}")]
    Format(u32),
    /// The machine has no key of this name.
    #[error("no key `{0}` on the machine")]
    Key(String),
    /// A length is out of range, or between quarters of a key.
    #[error("{0} is not a length in quarters of a key, up to {MAX_LENGTH} keys")]
    Length(f64),
}

/// Part of the file read before the rest, so that a file in a newer format reports its format
/// instead of a parse error.
#[derive(Deserialize)]
struct Header {
    /// Version of the file format.
    format: u32,
}

/// Contents of the file of a drawn keyboard.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct BoardFile {
    /// Version of the file format, checked by [`Header`].
    #[expect(dead_code, reason = "checked before the file is read")]
    #[cfg_attr(test, schemars(description = "Version of the file format.", extend("const" = FORMAT)))]
    format: u32,
    /// What a user interface calls the keyboard.
    name: String,
    /// Kind of device that the keyboard is.
    machine: Machine,
    /// Keys next to each other.
    rows: Vec<Row>,
}

/// Keys of one size next to each other, with lengths in plain keys.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct Row {
    /// Left edge of the first key.
    #[cfg_attr(test, schemars(range(min = 0, max = MAX_LENGTH), extend("multipleOf" = 0.25)))]
    x: f64,
    /// Top edge.
    #[cfg_attr(test, schemars(range(min = 0, max = MAX_LENGTH), extend("multipleOf" = 0.25)))]
    y: f64,
    /// Width of each key.
    #[serde(default = "plain")]
    #[cfg_attr(test, schemars(range(min = 0.25, max = MAX_LENGTH), extend("multipleOf" = 0.25)))]
    width: f64,
    /// Height of each key.
    #[serde(default = "plain")]
    #[cfg_attr(test, schemars(range(min = 0.25, max = MAX_LENGTH), extend("multipleOf" = 0.25)))]
    height: f64,
    /// Whether the keys show only while they press a steno key.
    #[serde(default)]
    optional: bool,
    /// Names of the keys as in a keymap, or `_` for one that never strokes, separated by spaces.
    keys: String,
}

/// Returns the length of a plain key.
fn plain() -> f64 {
    1.0
}

/// Key of a [`DrawnKeyboard`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DrawnKey {
    /// Bit of the key on its [`Machine`], or `None` for a key that never strokes.
    pub(super) bit: Option<usize>,
    /// Where the key is.
    pub(super) place: Place,
    /// Whether the key shows only while it presses a steno key.
    pub(super) optional: bool,
}

/// Keyboard read from a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DrawnKeyboard {
    /// What a user interface calls the keyboard.
    pub(super) name: String,
    /// Kind of device that the keyboard is.
    pub(super) machine: Machine,
    /// Keys, in the order of the file.
    pub(super) keys: Vec<DrawnKey>,
}

/// Converts a length in plain keys, at least some units of a [`Place`], to these units.
fn units(length: f64, min: u16) -> Result<u16, BoardFileError> {
    (min..=MAX_LENGTH * KEY)
        .find(|&units| f64::from(units) == length * f64::from(KEY))
        .ok_or(BoardFileError::Length(length))
}

impl DrawnKeyboard {
    /// Reads a [`DrawnKeyboard`] from the text of its file.
    ///
    /// # Errors
    ///
    /// Returns a [`BoardFileError`] if the file is in another format, does not parse, names a key
    /// that the machine lacks or has a length that is not in quarters of a key.
    pub(crate) fn from_toml(text: &str) -> Result<Self, BoardFileError> {
        let header: Header = toml::from_str(text)?;
        if header.format != FORMAT {
            return Err(BoardFileError::Format(header.format));
        }
        let file: BoardFile = toml::from_str(text)?;
        let mut keys = Vec::new();
        for row in &file.rows {
            let mut place = Place {
                x: units(row.x, 0)?,
                y: units(row.y, 0)?,
                width: units(row.width, 1)?,
                height: units(row.height, 1)?,
            };
            for name in row.keys.split_whitespace() {
                let bit = match name {
                    UNUSED => None,
                    _ => {
                        let bit = file.machine.key_bit(name);
                        Some(bit.ok_or_else(|| BoardFileError::Key(name.to_owned()))?)
                    }
                };
                if place.x > MAX_LENGTH * KEY {
                    return Err(BoardFileError::Length(f64::from(place.x) / f64::from(KEY)));
                }
                keys.push(DrawnKey {
                    bit,
                    place,
                    optional: row.optional,
                });
                place.x += place.width;
            }
        }
        Ok(Self {
            name: file.name,
            machine: file.machine,
            keys,
        })
    }
}
