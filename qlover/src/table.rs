//! Writing of a profile as a [table](qlover_core::table), by which a keyboard translates on its
//! own.

#[cfg(test)]
mod test;

mod pattern;

use qlover_core::{
    formatting::conditional_patterns,
    table::{MAGIC, NO_KEY, Options, VERSION, flags, map, words},
};
use rustc_hash::{FxHashMap, FxHashSet};
use thiserror::Error;

use crate::{
    config::Setup,
    input::chord::ChordMode,
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        keys::{KeySide, StenoKeyboardLayout, Stroke},
        orthography::Orthography,
        systems::{StenoSystem, data::DataSystem},
    },
};

/// Average number of entries in a bucket of a dictionary.
const ENTRIES_PER_BUCKET: usize = 8;

/// Average number of words in a bucket of a word list.
const WORDS_PER_BUCKET: usize = 16;

/// Error of writing a table.
#[derive(Debug, Error)]
pub enum TableError {
    /// The system has a program, which keyboards cannot run.
    #[error("keyboards cannot run the program of the system")]
    Program,
    /// A pattern does not compile.
    #[error("invalid pattern {0:?}")]
    Pattern(
        String,
        #[source] Box<regex_automata::nfa::thompson::BuildError>,
    ),
    /// A pattern has something that keyboards do not match.
    #[error("keyboards cannot match {1} in the pattern {0:?}")]
    UnsupportedPattern(String, &'static str),
    /// Something is too large for the format.
    #[error("too many or too large {0}")]
    TooLarge(&'static str),
    /// The rank of a word does not fit.
    #[error("the word list has rank {0}, and keyboards take ranks to 255")]
    Rank(u32),
}

/// Bytes of a table in the making.
#[derive(Debug, Default)]
struct Writer {
    /// Bytes so far.
    bytes: Vec<u8>,
}

impl Writer {
    /// Writes bytes.
    fn put(&mut self, bytes: impl AsRef<[u8]>) {
        self.bytes.extend_from_slice(bytes.as_ref());
    }

    /// Writes a size of 8 bits.
    fn size8(&mut self, size: usize, what: &'static str) -> Result<(), TableError> {
        let size = u8::try_from(size).map_err(|_| TableError::TooLarge(what))?;
        self.put([size]);
        Ok(())
    }

    /// Writes a size of 16 bits.
    fn size16(&mut self, size: usize, what: &'static str) -> Result<(), TableError> {
        let size = u16::try_from(size).map_err(|_| TableError::TooLarge(what))?;
        self.put(size.to_le_bytes());
        Ok(())
    }

    /// Writes a size or an offset of 32 bits.
    fn size32(&mut self, size: usize) -> Result<(), TableError> {
        let size = u32::try_from(size).map_err(|_| TableError::TooLarge("dictionaries"))?;
        self.put(size.to_le_bytes());
        Ok(())
    }

    /// Writes text after its size.
    fn str(&mut self, text: &str) -> Result<(), TableError> {
        let mut size = text.len();
        if size >= 1 << 28 {
            return Err(TableError::TooLarge("texts"));
        }
        while size >= 0x80 {
            self.put([size.to_le_bytes()[0] | 0x80]);
            size >>= 7;
        }
        self.size8(size, "texts")?;
        self.put(text);
        Ok(())
    }

    /// Writes a [`Stroke`].
    fn stroke(&mut self, stroke: Stroke) {
        self.put(stroke.bits().to_le_bytes());
    }

    /// Writes an offset to fill in later, and returns where it is.
    fn hole(&mut self) -> usize {
        self.put([0; 4]);
        self.bytes.len() - 4
    }

    /// Fills in the offset at a [`hole`](Self::hole) with the current position.
    fn fill(&mut self, hole: usize) -> Result<(), TableError> {
        let mut here = Self::default();
        here.size32(self.bytes.len())?;
        self.bytes[hole..hole + 4].copy_from_slice(&here.bytes);
        Ok(())
    }
}

/// Entries of a dictionary, by the strokes of their outlines.
type Entries = Vec<(Vec<Stroke>, String)>;

/// Writes a profile as a table.
///
/// Disabled dictionaries are left out, and so is the word list of the orthography if it is not
/// wanted.
///
/// # Errors
///
/// Returns a [`TableError`] if the system has something that keyboards lack.
pub fn write(setup: &Setup, with_words: bool) -> Result<Vec<u8>, TableError> {
    let profile = &setup.profile;
    let options = Options {
        format: profile.format_options(),
        chord_mode: profile.chord_mode,
        undo_levels: profile.undo_levels.get().try_into().unwrap_or(u16::MAX),
    };
    write_parts(&setup.system, &setup.dicts, options, with_words)
}

/// Writes a system, dictionaries and [`Options`] as a table.
fn write_parts(
    system: &DataSystem,
    dicts: &Dictionaries,
    options: Options,
    with_words: bool,
) -> Result<Vec<u8>, TableError> {
    if system.program_file().is_some() {
        return Err(TableError::Program);
    }
    let layout = system.keyboard();
    let mut w = Writer::default();
    w.put(MAGIC);
    w.put(VERSION.to_le_bytes());
    let end = w.hole();
    let parts = [(); 4].map(|()| w.hole());

    w.fill(parts[0])?;
    write_system(&mut w, system, options)?;

    w.fill(parts[1])?;
    let enabled = dicts.stack.iter().filter(|d| d.enabled).collect::<Vec<_>>();
    write_dictionaries(&mut w, &enabled, layout)?;

    w.fill(parts[2])?;
    let texts = enabled.iter().flat_map(|d| {
        let entries = d.iter().chain(&d.sustained);
        entries.map(|(_, Output::String(text))| text.as_str())
    });
    write_spelling(&mut w, system, texts)?;

    w.fill(parts[3])?;
    let words = &system.orthography().words;
    if with_words && !words.is_empty() {
        w.put([1]);
        write_words(&mut w, words)?;
    } else {
        w.put([0]);
    }
    w.fill(end)?;
    Ok(w.bytes)
}

/// Writes the keys of a system, and the [`Options`].
fn write_system(w: &mut Writer, system: &DataSystem, options: Options) -> Result<(), TableError> {
    let layout = system.keyboard();
    w.str(system.name())?;
    w.size16(layout.keys.len(), "keys")?;
    for key in &layout.keys {
        w.put(u32::from(key.letter).to_le_bytes());
        w.put([match key.side {
            KeySide::None => 0,
            KeySide::Left => 1,
            KeySide::Right => 2,
        }]);
    }
    let implicit = layout.implicit_hyphen_keys();
    let start = implicit.keys().next().unwrap_or(0);
    w.size8(start, "keys")?;
    w.size8(start + implicit.keys().count(), "keys")?;

    for bit in 0..64 {
        let pressed = system.hid_to_keys(1 << bit);
        let key = pressed.first();
        match key.and_then(|key| layout.keys.iter().position(|k| k == key)) {
            Some(key) => w.size8(key, "keys")?,
            None => w.put([NO_KEY]),
        }
    }
    match system.undo_stroke() {
        Some(stroke) => {
            w.put([1]);
            w.stroke(stroke);
        }
        None => w.put([0]),
    }
    w.size16(system.suffix_keys().len(), "suffix keys")?;
    system.suffix_keys().iter().for_each(|&key| w.stroke(key));
    let affixes = system.affix_keys();
    for texts in [&affixes.prefixes, &affixes.suffixes] {
        w.size16(texts.len(), "affix keys")?;
        for (chord, text) in texts {
            w.stroke(*chord);
            w.str(text)?;
        }
    }

    let switches = [
        (options.format.spaces_after, flags::SPACES_AFTER),
        (options.format.start_capitalized, flags::START_CAPITALIZED),
        (options.format.start_attached, flags::START_ATTACHED),
        (options.chord_mode == ChordMode::FirstUp, flags::FIRST_UP),
    ];
    let switches = switches.iter().filter(|(on, _)| *on);
    w.put([switches.fold(0, |flags, (_, flag)| flags | flag)]);
    w.put(options.undo_levels.to_le_bytes());
    Ok(())
}

/// Writes dictionaries, those in a row with only entries as one.
fn write_dictionaries(
    w: &mut Writer,
    dicts: &[&StenoDictionary],
    layout: &StenoKeyboardLayout,
) -> Result<(), TableError> {
    let is_plain = |d: &StenoDictionary| d.sustained.is_empty() && d.banks.is_none();
    let groups = dicts
        .chunk_by(|a, b| is_plain(a) && is_plain(b))
        .collect::<Vec<_>>();
    w.size16(groups.len(), "dictionaries")?;
    let mut maps = Vec::<(usize, Entries)>::new();
    for group in groups {
        let longest = group.iter().map(|d| d.longest_outline()).max();
        w.size8(longest.unwrap_or(0), "outlines")?;
        let mut seen = FxHashSet::default();
        let first = group.iter().flat_map(|d| d.iter());
        maps.push((
            w.hole(),
            entries(first.filter(|(outline, _)| seen.insert(*outline)), layout),
        ));
        let hole = w.hole();
        let sustained = group.iter().flat_map(|d| &d.sustained);
        let sustained = entries(sustained, layout);
        if !sustained.is_empty() {
            maps.push((hole, sustained));
        }
        let banks = group.iter().filter_map(|d| d.banks.as_ref());
        let banks = banks.flat_map(|b| &b.banks).collect::<Vec<_>>();
        w.size16(banks.len(), "banks")?;
        for (keys, outputs) in banks {
            w.stroke(*keys);
            let outputs = outputs.iter();
            let outputs = outputs.map(|(&chord, text)| (vec![chord], text.clone()));
            maps.push((w.hole(), outputs.collect()));
        }
    }
    for (hole, entries) in maps {
        w.fill(hole)?;
        write_map(w, entries)?;
    }
    Ok(())
}

/// Reads the strokes of outlines, leaving out outlines that no strokes make.
fn entries<'a>(
    entries: impl Iterator<Item = (&'a Outline, &'a Output)>,
    layout: &StenoKeyboardLayout,
) -> Entries {
    let entry = |(outline, Output::String(text)): (&Outline, &Output)| {
        let strokes = outline.0.iter().map(|s| layout.parse_stroke(s));
        let strokes = strokes.collect::<Option<Vec<_>>>()?;
        (Outline::from_strokes(&strokes, layout) == *outline).then(|| (strokes, text.clone()))
    };
    entries.filter_map(entry).collect()
}

/// Writes a [`Map`](map::Map).
fn write_map(w: &mut Writer, mut entries: Entries) -> Result<(), TableError> {
    let bits = entries.iter().flat_map(|(outline, _)| outline);
    let bits = bits.fold(0, |bits, stroke| bits | stroke.bits());
    let stroke_size = (u64::BITS - bits.leading_zeros()).div_ceil(8).max(1) as usize;
    let count = entries.len().div_ceil(ENTRIES_PER_BUCKET).max(1);
    let buckets = u32::try_from(count).map_err(|_| TableError::TooLarge("dictionaries"))?;

    // The order of equal hashes is fixed, so that the same profile makes the same table.
    entries.sort_by_cached_key(|(outline, _)| (map::hash(outline) % buckets, outline.clone()));
    w.size8(stroke_size, "strokes")?;
    w.put(buckets.to_le_bytes());
    let mut offsets = Vec::with_capacity(count + 1);
    let mut data = Writer::default();
    let mut rest = entries.iter().peekable();
    for bucket in 0..buckets {
        offsets.push(data.bytes.len());
        while let Some((outline, text)) =
            rest.next_if(|(outline, _)| map::hash(outline) % buckets == bucket)
        {
            data.size8(outline.len(), "outlines")?;
            for stroke in outline {
                data.put(&stroke.bits().to_le_bytes()[..stroke_size]);
            }
            data.str(text)?;
        }
    }
    offsets.push(data.bytes.len());
    for offset in offsets {
        w.size32(offset)?;
    }
    w.put(data.bytes);
    Ok(())
}

/// Writes the orthography of a system, and the patterns of the conditionals in dictionary texts.
fn write_spelling<'a>(
    w: &mut Writer,
    system: &'a DataSystem,
    texts: impl Iterator<Item = &'a str>,
) -> Result<(), TableError> {
    let Orthography { rules, aliases, .. } = system.orthography();
    let mut aliases = aliases.iter().collect::<Vec<_>>();
    aliases.sort();
    w.size16(aliases.len(), "aliases")?;
    for (from, to) in aliases {
        w.str(from)?;
        w.str(to)?;
    }

    w.size16(rules.len(), "orthography rules")?;
    let holes = rules
        .iter()
        .map(|_| [w.hole(), w.hole()])
        .collect::<Vec<_>>();
    let affixes = system.affix_keys();
    let affixes = affixes.prefixes.iter().chain(&affixes.suffixes);
    let mut patterns = texts
        .chain(affixes.map(|(_, text)| text.as_str()))
        .filter(|text| text.contains("{=") || text.contains("{ ="))
        .flat_map(conditional_patterns)
        .collect::<Vec<_>>();
    patterns.sort();
    patterns.dedup();
    // An invalid one matches nothing, as one that is not in the table.
    patterns.retain(|pattern| regex::Regex::new(&pattern::anchored(pattern)).is_ok());
    w.size16(patterns.len(), "conditionals")?;
    let mut pattern_holes = Vec::new();
    for pattern in &patterns {
        w.str(pattern)?;
        pattern_holes.push(w.hole());
    }

    for ((rule, replacement), [rule_hole, replacement_hole]) in rules.iter().zip(holes) {
        w.fill(rule_hole)?;
        pattern::write(w, rule.as_str(), true)?;
        w.fill(replacement_hole)?;
        pattern::write_replacement(w, rule, replacement)?;
    }
    for (pattern, hole) in patterns.iter().zip(pattern_holes) {
        w.fill(hole)?;
        pattern::write(w, &pattern::anchored(pattern), false)?;
    }
    Ok(())
}

/// Writes a word list as [`Words`](words::Words).
fn write_words(w: &mut Writer, ranks: &FxHashMap<String, u32>) -> Result<(), TableError> {
    let count = ranks.len().div_ceil(WORDS_PER_BUCKET).max(1);
    let buckets = u32::try_from(count).map_err(|_| TableError::TooLarge("word list"))?;
    let locate_all = |seed: u32| {
        let ranks = ranks.iter();
        let mut located = ranks
            .map(|(word, &rank)| (words::locate(word, seed, buckets), rank))
            .collect::<Vec<_>>();
        located.sort_unstable();
        let unique = located.windows(2).all(|pair| pair[0].0 != pair[1].0);
        unique.then_some((seed, located))
    };
    let (seed, located) = (0..=u16::MAX)
        .find_map(|seed| locate_all(seed.into()))
        .ok_or(TableError::TooLarge("word list"))?;
    w.put(seed.to_le_bytes());
    w.put(buckets.to_le_bytes());
    for bucket in 0..=buckets {
        w.size32(located.partition_point(|((b, _), _)| *b < bucket))?;
    }
    for ((_, fingerprint), rank) in located {
        w.put(fingerprint);
        w.put([u8::try_from(rank).map_err(|_| TableError::Rank(rank))?]);
    }
    Ok(())
}
