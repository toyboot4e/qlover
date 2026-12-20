//! Steno systems defined by a `system.toml` file instead of code.
//!
//! ```toml
//! format = 1
//! name = "English Stenotype"
//! version = "1.0.0"
//!
//! keys = "# S- T- K- P- W- H- R- A- O- * -E -U -F -R -P -B -L -G -T -S -D -Z"
//! implicit_hyphen_keys = "A- O- * -E -U"
//! undo_stroke = "*"
//! suffix_keys = ["-Z", "-D", "-S", "-G"]
//!
//! [keymaps.plover_hid]
//! "#" = ["#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8", "#9", "#A", "#B", "#C"]
//! "S-" = ["S1-", "S2-"]
//! # ... one entry per key
//!
//! [dictionaries]
//! default = ["builtin:numbers"]
//! ```
//!
//! `format` is the version of the file format, which qlover checks before reading the rest.
//! Keymaps map each steno key to the device keys that press it; device keys left out press
//! nothing.

#[cfg(test)]
mod test;

use std::{collections::BTreeMap, sync::Arc};

use serde::Deserialize;
use thiserror::Error;

use crate::{
    input::plover_hid,
    model::{
        dictionary::Builtin,
        keys::{self, LetterWithSide, StenoKeyboardLayout, StenoKeyboardLayoutError, Stroke},
        orthography::{Orthography, OrthographyError},
        systems::StenoSystem,
    },
};

/// Version of the `system.toml` format that qlover reads.
pub const FORMAT: u32 = 1;

/// Error of reading a `system.toml` file.
#[derive(Debug, Error)]
pub enum SystemError {
    /// The file is not valid TOML, or does not have the fields of a system.
    #[error("invalid system file")]
    Parse(#[from] toml::de::Error),
    /// The file is in a format that qlover does not read.
    #[error("system format {found} is not supported; qlover reads format {FORMAT}")]
    Format {
        /// Format that the file declares.
        found: u32,
    },
    /// A key, or a stroke made of keys, does not parse.
    #[error("invalid key or stroke {0:?}")]
    Key(String),
    /// The keys do not form a valid keyboard layout.
    #[error("invalid keys")]
    Layout(#[from] StenoKeyboardLayoutError),
    /// The implicit hyphen keys are not keys of the system in a row.
    #[error("implicit hyphen keys must be keys of the system in a row: {0:?}")]
    ImplicitHyphenKeys(String),
    /// A keymap names a steno key that the system does not have.
    #[error("keymap names unknown key {0:?}")]
    KeymapKey(String),
    /// A keymap names a device key that the device does not have.
    #[error("keymap names unknown device key {0:?}")]
    DeviceKey(String),
    /// A device key presses more than one steno key.
    #[error("device key {0:?} is mapped twice")]
    DeviceKeyTwice(String),
    /// An orthography rule is invalid.
    #[error("invalid orthography")]
    Orthography(#[from] OrthographyError),
    /// A default dictionary names a builtin dictionary that qlover does not have.
    #[error("unknown builtin dictionary {0:?}")]
    Dictionary(String),
}

/// Part of `system.toml` read before the rest, so that a file in a newer format reports its
/// format instead of a parse error.
#[derive(Deserialize)]
struct Header {
    /// Version of the file format.
    format: u32,
}

/// Contents of `system.toml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SystemFile {
    /// Version of the file format, checked by [`Header`].
    #[expect(dead_code, reason = "checked before the file is read")]
    format: u32,
    /// Name of the system.
    name: String,
    /// Version of the system.
    version: String,
    /// Keys in steno order, separated by spaces.
    keys: String,
    /// Keys whose side needs no hyphen in notation, separated by spaces.
    #[serde(default)]
    implicit_hyphen_keys: String,
    /// Stroke that undoes the last translation when no dictionary maps it.
    undo_stroke: Option<String>,
    /// Keys that may be folded into a stroke as a suffix, tried in order.
    #[serde(default)]
    suffix_keys: Vec<String>,
    /// Keymaps by device.
    keymaps: Keymaps,
    /// Orthography rules of the system.
    #[serde(default)]
    orthography: OrthographySection,
    /// Dictionaries of the system.
    #[serde(default)]
    dictionaries: DictionariesSection,
}

/// Orthography of `system.toml`.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct OrthographySection {
    /// Patterns over `<word> ^ <suffix>` and their replacements, tried in order.
    #[serde(default)]
    rules: Vec<(String, String)>,
    /// Suffixes also tried as another suffix, when a word list confirms the result.
    #[serde(default)]
    aliases: BTreeMap<String, String>,
    /// File name of the word list that confirms the candidates of the rules.
    word_list: Option<String>,
}

/// Keymaps of `system.toml`, by device.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Keymaps {
    /// Device keys of each steno key on a Plover HID device.
    plover_hid: BTreeMap<String, Vec<String>>,
}

/// Dictionaries of `system.toml`.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DictionariesSection {
    /// Dictionaries that a profile uses when it lists none, the first taking precedence.
    #[serde(default)]
    default: Vec<String>,
}

/// Steno system read from a `system.toml` file.
#[derive(Debug, Clone)]
pub struct DataSystem {
    /// Name of the system.
    name: String,
    /// Version of the system.
    version: String,
    /// Keys of the system.
    kbd: StenoKeyboardLayout,
    /// Steno key of each bit of a Plover HID report.
    hid: [Option<LetterWithSide>; 64],
    /// Stroke that undoes the last translation when no dictionary maps it.
    undo: Option<Stroke>,
    /// Spelling of words with suffixes.
    orthography: Arc<Orthography>,
    /// File name of the word list of the orthography, as written in the file.
    word_list: Option<String>,
    /// Keys that may be folded into a stroke as a suffix, in order.
    suffixes: Vec<Stroke>,
    /// Dictionaries that a profile uses when it lists none, as written in the file.
    default_dictionaries: Vec<String>,
}

impl DataSystem {
    /// Reads a [`DataSystem`] from the text of a `system.toml` file.
    ///
    /// # Errors
    ///
    /// Returns a [`SystemError`] if the file is in another format, does not parse, or describes an
    /// invalid system.
    pub fn from_toml(text: &str) -> Result<Self, SystemError> {
        let header: Header = toml::from_str(text)?;
        if header.format != FORMAT {
            return Err(SystemError::Format {
                found: header.format,
            });
        }
        let file: SystemFile = toml::from_str(text)?;

        let parse_keys = |s: &str| keys::parse_keys(s).ok_or_else(|| SystemError::Key(s.into()));
        let keys = parse_keys(&file.keys)?;
        let implicit = parse_keys(&file.implicit_hyphen_keys)?;
        let range = match implicit.first() {
            None => None,
            Some(first) => {
                let start = keys.iter().position(|k| k == first);
                let start = start
                    .filter(|&i| keys.get(i..i + implicit.len()) == Some(&implicit[..]))
                    .ok_or(SystemError::ImplicitHyphenKeys(file.implicit_hyphen_keys))?;
                Some(start..start + implicit.len())
            }
        };
        let kbd = StenoKeyboardLayout::new(&keys, range)?;

        let stroke = |s: &str| {
            kbd.parse_stroke(s)
                .ok_or_else(|| SystemError::Key(s.into()))
        };
        let undo = file.undo_stroke.as_deref().map(stroke).transpose()?;
        let suffixes = file
            .suffix_keys
            .iter()
            .map(|s| stroke(s))
            .collect::<Result<_, _>>()?;

        let mut hid = [None; 64];
        for (key, device_keys) in &file.keymaps.plover_hid {
            let steno = LetterWithSide::parse(key)
                .filter(|k| keys.contains(k))
                .ok_or_else(|| SystemError::KeymapKey(key.clone()))?;
            for device_key in device_keys {
                let bit = hid_bit(device_key)
                    .ok_or_else(|| SystemError::DeviceKey(device_key.clone()))?;
                if hid[bit].replace(steno).is_some() {
                    return Err(SystemError::DeviceKeyTwice(device_key.clone()));
                }
            }
        }

        if let Some(name) = file
            .dictionaries
            .default
            .iter()
            .filter_map(|d| d.strip_prefix("builtin:"))
            .find(|name| Builtin::from_name(name).is_none())
        {
            return Err(SystemError::Dictionary(name.to_owned()));
        }

        let aliases = file.orthography.aliases.into_iter().collect();
        let orthography = Orthography::new(&file.orthography.rules, aliases)?;

        Ok(Self {
            name: file.name,
            version: file.version,
            kbd,
            hid,
            undo,
            orthography: Arc::new(orthography),
            word_list: file.orthography.word_list,
            suffixes,
            default_dictionaries: file.dictionaries.default,
        })
    }

    /// Returns the file name of the word list of the orthography, as written in the file.
    pub fn word_list(&self) -> Option<&str> {
        self.word_list.as_deref()
    }

    /// Loads a word list into the orthography, as Plover's `american_english_words.txt`.
    ///
    /// # Errors
    ///
    /// Returns [`OrthographyError::WordList`] if the text is not a word list.
    pub fn load_word_list(&mut self, text: &str) -> Result<(), OrthographyError> {
        let orthography = self.orthography.as_ref().clone().with_words(text)?;
        self.orthography = Arc::new(orthography);
        Ok(())
    }

    /// Returns the version of the system, as written in its file.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Returns the dictionaries that a profile uses when it lists none, as written in the file:
    /// `builtin:<name>` or a path relative to the folder of the file.
    pub fn default_dictionaries(&self) -> &[String] {
        &self.default_dictionaries
    }
}

/// Returns the bit of a Plover HID report that a device key name, such as `S1-` or `X1`, sets.
fn hid_bit(name: &str) -> Option<usize> {
    if let Some(n) = name.strip_prefix('X').and_then(|n| n.parse::<usize>().ok()) {
        return (1..=26).contains(&n).then(|| 26 - n);
    }
    plover_hid::STENO_KEY_CHART
        .iter()
        .position(|&key| key == Some(name))
}

impl StenoSystem for DataSystem {
    fn name(&self) -> &str {
        &self.name
    }

    fn keyboard(&self) -> &StenoKeyboardLayout {
        &self.kbd
    }

    fn hid_to_keys(&self, bits: u64) -> Vec<LetterWithSide> {
        (0..64)
            .filter(|&i| bits & (1 << i) != 0)
            .filter_map(|i| self.hid[i])
            .collect()
    }

    fn undo_stroke(&self) -> Option<Stroke> {
        self.undo
    }

    fn suffix_keys(&self) -> &[Stroke] {
        &self.suffixes
    }

    fn orthography(&self) -> &Arc<Orthography> {
        &self.orthography
    }
}
