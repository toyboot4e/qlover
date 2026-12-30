//! Systems and dictionaries as one block of bytes, which a keyboard reads in place from its flash.
//!
//! The `qlover` crate writes it. Numbers are little-endian and need no alignment, and offsets
//! count from the start of the block. A damaged block reads as one with fewer entries.
//!
//! | Part | Contents |
//! |------|----------|
//! | Header | [`MAGIC`], [`VERSION`], length of the block, then an offset for each other part |
//! | System | Name, keys, device keys, special keys and [`Options`] |
//! | Dictionaries | For each, offsets of its entries, sustained entries and banks, or 0 |
//! | Spelling | Aliases, rules and patterns of conditionals |
//! | Words | Ranks of the word list, or nothing |

pub mod map;
pub mod pattern;
pub mod read;
pub mod words;

use alloc::{
    borrow::ToOwned,
    string::{String, ToString},
    vec::Vec,
};

use thiserror::Error;

use crate::{
    chord::ChordMode,
    dictionary::{Dictionary, Output},
    formatting::FormatOptions,
    keys::{KeySide, LetterWithSide, StenoKeyboardLayout, Stroke},
    program::Program,
    spelling::Spelling,
    systems::{AffixKeys, StenoSystem},
    table::{map::Map, pattern::Pattern, read::Reader, words::Words},
};

/// Bytes that a table starts with.
pub const MAGIC: [u8; 4] = *b"QLVR";

/// Version of the format, which changes when old readers cannot read new tables.
pub const VERSION: u32 = 1;

/// Number of a device key that presses nothing.
pub const NO_KEY: u8 = 0xFF;

/// Bits of the byte that holds the switches of [`Options`].
pub mod flags {
    /// [`FormatOptions::spaces_after`](crate::formatting::FormatOptions::spaces_after).
    pub const SPACES_AFTER: u8 = 1 << 0;
    /// [`FormatOptions::start_capitalized`](crate::formatting::FormatOptions::start_capitalized).
    pub const START_CAPITALIZED: u8 = 1 << 1;
    /// [`FormatOptions::start_attached`](crate::formatting::FormatOptions::start_attached).
    pub const START_ATTACHED: u8 = 1 << 2;
    /// [`ChordMode::FirstUp`](crate::chord::ChordMode::FirstUp).
    pub const FIRST_UP: u8 = 1 << 3;
}

/// Error of opening a [`Table`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TableError {
    /// The bytes do not start with [`MAGIC`].
    #[error("not a table of qlover")]
    Magic,
    /// The table has another version than [`VERSION`].
    #[error("table version {0} is not supported")]
    Version(u32),
    /// The table is cut off, or its system is not valid.
    #[error("damaged table")]
    Damaged,
}

/// Settings of a profile that a keyboard uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Output settings.
    pub format: FormatOptions,
    /// When chords are reported.
    pub chord_mode: ChordMode,
    /// Number of strokes that undo can erase at least.
    pub undo_levels: u16,
}

/// Dictionary of a [`Table`].
#[derive(Debug, Clone)]
struct Entries<'a> {
    /// Entries that always translate.
    always: Map<'a>,
    /// Entries of one stroke that translate only right after a translation by this dictionary.
    sustained: Option<Map<'a>>,
    /// Keys of each bank with the texts of their chords, for strokes without an entry.
    banks: Vec<(Stroke, Map<'a>)>,
    /// Number of strokes in the longest outline.
    longest_outline: usize,
}

impl<'a> Entries<'a> {
    /// Looks up an outline, or else spells it by the banks.
    fn translate(&self, outline: &[Stroke], layout: &StenoKeyboardLayout) -> Option<String> {
        if let Some(text) = self.always.get(outline) {
            return Some(text.to_owned());
        }
        let &[mut rest] = outline else {
            return None;
        };
        if self.banks.is_empty() {
            return None;
        }
        let mut text = String::new();
        for (keys, outputs) in &self.banks {
            let chord = rest & *keys;
            rest = rest.without(chord);
            match outputs.get(&[chord]) {
                Some(output) => text.push_str(output),
                None => text.extend(layout.stroke_to_keys(chord).map(|k| k.letter)),
            }
        }
        rest.is_empty().then_some(text)
    }

    /// Looks up a stroke that translates only after the last translation, if that is of this
    /// dictionary.
    fn sustained(&self, stroke: Stroke, last: &[Stroke], last_text: &str) -> Option<&'a str> {
        let sustained = self.sustained.as_ref()?;
        [&self.always, sustained]
            .iter()
            .any(|entries| entries.get(last) == Some(last_text))
            .then(|| sustained.get(&[stroke]))?
    }
}

/// Orthography rule of a [`Table`].
#[derive(Debug, Clone)]
struct Rule<'a> {
    /// Pattern over `<word> ^ <suffix>`.
    pattern: Pattern<'a>,
    /// Pieces of the replacement, from their number on.
    replacement: Reader<'a>,
}

impl Rule<'_> {
    /// Spells a word with a suffix that are joined as the pattern reads them.
    fn spell(&self, joined: &str) -> Option<String> {
        let groups = self.pattern.captures(joined)?;
        let mut replacement = self.replacement.clone();
        let mut spelling = String::new();
        for _ in 0..replacement.u8()? {
            spelling.push_str(replacement.str()?);
            let group = usize::from(replacement.u8()?);
            // A group that is missing, or matched nothing, is empty.
            spelling.push_str(
                groups
                    .get(group)
                    .and_then(|g| joined.get(g.clone()?))
                    .unwrap_or(""),
            );
        }
        Some(spelling)
    }
}

/// System, dictionaries and settings of a profile, read from a block of bytes.
#[derive(Debug, Clone)]
pub struct Table<'a> {
    /// Name of the system.
    name: &'a str,
    /// Keys of the system.
    layout: StenoKeyboardLayout,
    /// Number of the steno key of each bit of a Plover HID report, or [`NO_KEY`].
    hid: [u8; 64],
    /// Stroke that undoes the last translation when no dictionary maps it.
    undo: Option<Stroke>,
    /// Keys that may be folded into a stroke as a suffix, in order.
    suffix_keys: Vec<Stroke>,
    /// Keys whose text wraps the translation of the rest of a stroke.
    affix_keys: AffixKeys,
    /// Settings of the profile.
    pub options: Options,
    /// Dictionaries in search order.
    dictionaries: Vec<Entries<'a>>,
    /// Suffixes also tried as another suffix.
    aliases: Vec<(&'a str, &'a str)>,
    /// Orthography rules in order.
    rules: Vec<Rule<'a>>,
    /// Patterns of conditionals, by their text.
    patterns: Vec<(&'a str, Pattern<'a>)>,
    /// Ranks of the word list.
    words: Option<Words<'a>>,
    /// Program that translates the strokes that no dictionary does.
    pub program: Option<&'a dyn Program>,
}

impl<'a> Table<'a> {
    /// Opens a table.
    ///
    /// Bytes after it are left alone, so that it can lie in a partition of any size.
    ///
    /// # Errors
    ///
    /// Returns a [`TableError`] if the bytes are not a table that this version reads.
    pub fn new(bytes: &'a [u8]) -> Result<Self, TableError> {
        let mut header = Reader::new(bytes);
        if header.array() != Some(MAGIC) {
            return Err(TableError::Magic);
        }
        let version = header.u32().ok_or(TableError::Damaged)?;
        if version != VERSION {
            return Err(TableError::Version(version));
        }
        Self::read(header, bytes).ok_or(TableError::Damaged)
    }

    /// Reads the parts of a table, from the length of the block on.
    fn read(mut header: Reader<'a>, bytes: &'a [u8]) -> Option<Self> {
        let bytes = bytes.get(..header.usize()?)?;
        let mut part = || Reader::at(bytes, header.usize()?);
        let (mut system, mut stack, mut spelling, mut words) = (part()?, part()?, part()?, part()?);

        let name = system.str()?;
        let (layout, n_keys) = read_layout(&mut system)?;
        let hid = system.array::<64>()?;
        if hid
            .iter()
            .any(|&key| key != NO_KEY && usize::from(key) >= n_keys)
        {
            return None;
        }
        let stroke = |r: &mut Reader| layout.stroke_from_bits(r.u64()?);
        let undo = match system.u8()? {
            0 => None,
            _ => Some(stroke(&mut system)?),
        };
        let suffix_keys = system.list(stroke)?;
        let affix = |r: &mut Reader<'a>| Some((stroke(r)?, r.str()?.to_string()));
        let affix_keys = AffixKeys {
            prefixes: system.list(affix)?,
            suffixes: system.list(affix)?,
        };
        let flags = system.u8()?;
        let options = Options {
            format: FormatOptions {
                spaces_after: flags & flags::SPACES_AFTER != 0,
                start_capitalized: flags & flags::START_CAPITALIZED != 0,
                start_attached: flags & flags::START_ATTACHED != 0,
            },
            chord_mode: if flags & flags::FIRST_UP != 0 {
                ChordMode::FirstUp
            } else {
                ChordMode::AllKeysUp
            },
            undo_levels: system.u16()?,
        };

        let map = |offset| Map::new(bytes, offset);
        let dictionaries = stack.list(|r| {
            let longest_outline = usize::from(r.u8()?);
            let always = map(r.usize()?)?;
            let sustained = match r.usize()? {
                0 => None,
                offset => Some(map(offset)?),
            };
            Some(Entries {
                always,
                sustained,
                banks: r.list(|r| Some((stroke(r)?, map(r.usize()?)?)))?,
                longest_outline,
            })
        })?;

        let pattern = |offset| Pattern::new(bytes, offset);
        Some(Self {
            name,
            hid,
            undo,
            suffix_keys,
            affix_keys,
            options,
            dictionaries,
            aliases: spelling.list(|r| Some((r.str()?, r.str()?)))?,
            rules: spelling.list(|r| {
                Some(Rule {
                    pattern: pattern(r.usize()?)?,
                    replacement: Reader::at(bytes, r.usize()?)?,
                })
            })?,
            patterns: spelling.list(|r| Some((r.str()?, pattern(r.usize()?)?)))?,
            words: match words.u8()? {
                0 => None,
                _ => Some(Words::new(words)?),
            },
            program: None,
            layout,
        })
    }
}

/// Reads the keys of a system, and returns their number too.
fn read_layout(r: &mut Reader) -> Option<(StenoKeyboardLayout, usize)> {
    let keys = r.list(|r| {
        Some(LetterWithSide {
            letter: char::from_u32(r.u32()?)?,
            side: match r.u8()? {
                0 => KeySide::None,
                1 => KeySide::Left,
                2 => KeySide::Right,
                _ => return None,
            },
        })
    })?;
    let implicit = usize::from(r.u8()?)..usize::from(r.u8()?);
    if keys.len() > 64 || implicit.start > implicit.end {
        return None;
    }
    let layout = StenoKeyboardLayout::new(&keys, Some(implicit)).ok()?;
    Some((layout, keys.len()))
}

impl StenoSystem for Table<'_> {
    fn name(&self) -> &str {
        self.name
    }

    fn keyboard(&self) -> &StenoKeyboardLayout {
        &self.layout
    }

    fn hid_to_keys(&self, bits: u64) -> Vec<LetterWithSide> {
        let pressed = Stroke::from_bits(bits).keys().map(|bit| self.hid[bit]);
        pressed
            .filter_map(|key| self.layout.keys.get(usize::from(key)).copied())
            .collect()
    }

    fn undo_stroke(&self) -> Option<Stroke> {
        self.undo
    }

    fn suffix_keys(&self) -> &[Stroke] {
        &self.suffix_keys
    }

    fn affix_keys(&self) -> &AffixKeys {
        &self.affix_keys
    }

    fn spelling(&self) -> &dyn Spelling {
        self
    }

    fn program(&self) -> Option<&dyn Program> {
        self.program
    }
}

impl Dictionary for Table<'_> {
    fn get(&self, outline: &[Stroke], layout: &StenoKeyboardLayout) -> Option<Output> {
        let found = self.dictionaries.iter();
        let text = found
            .into_iter()
            .find_map(|d| d.translate(outline, layout))?;
        Some(Output::String(text)).filter(|output| !output.is_deleted())
    }

    fn get_sustained(
        &self,
        stroke: Stroke,
        last: &[Stroke],
        last_output: &Output,
        layout: &StenoKeyboardLayout,
    ) -> Option<Output> {
        // Only some dictionaries have such entries, and this runs for each stroke.
        self.dictionaries.iter().find(|d| d.sustained.is_some())?;
        let Output::String(last_text) = last_output;
        for dictionary in &self.dictionaries {
            if let Some(text) = dictionary.sustained(stroke, last, last_text) {
                return Some(Output::String(text.to_owned()));
            }
            if dictionary.translate(&[stroke], layout).is_some() {
                return None;
            }
        }
        None
    }

    fn longest_outline(&self) -> usize {
        let lengths = self.dictionaries.iter().map(|d| d.longest_outline);
        lengths.max().unwrap_or(0)
    }
}

impl Spelling for Table<'_> {
    fn rank(&self, word: &str) -> Option<u32> {
        self.words.as_ref()?.rank(word)
    }

    fn alias(&self, suffix: &str) -> Option<&str> {
        let mut aliases = self.aliases.iter();
        aliases.find_map(|&(from, to)| (from == suffix).then_some(to))
    }

    fn spellings(&self, word: &str, suffix: &str) -> Vec<String> {
        let joined = alloc::format!("{word} ^ {suffix}");
        self.rules.iter().filter_map(|r| r.spell(&joined)).collect()
    }

    fn matches(&self, pattern: &str, text: &str) -> bool {
        let mut patterns = self.patterns.iter();
        patterns
            .find(|(p, _)| *p == pattern)
            .is_some_and(|(_, p)| p.captures(text).is_some())
    }
}
