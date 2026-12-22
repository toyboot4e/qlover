//! Steno dictionaries that map outlines to outputs.

#[cfg(test)]
mod test;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{MapAccess, Visitor},
};

use std::fmt;

use crate::model::keys::{DigitNotation, KeySide, LetterWithSide, StenoKeyboardLayout, Stroke};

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
        // TODO: validate each stroke
        Ok(Self(ss))
    }
}

/// Translation of an [`Outline`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Output {
    /// Text to type.
    String(String),
    // Command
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

/// Maps [`Outline`]s to [`Output`]s, with a reverse index from outputs to outlines.
///
/// # Serialization format
///
/// A dictionary is serialized as a map from outlines to outputs, without
/// [`enabled`](Self::enabled).
#[derive(Debug, Clone)]
pub struct StenoDictionary {
    /// Whether [`Dictionaries`] search the dictionary, as a dictionary checked in Plover's list.
    pub enabled: bool,
    /// Output of each outline.
    entries: FxHashMap<Outline, Output>,
    /// Outlines of each output, the reverse of [`entries`](Self::entries).
    rev: FxHashMap<Output, Vec<Outline>>,
    /// Outputs of each lowercased output.
    case_rev: FxHashMap<String, Vec<Output>>,
    /// Number of strokes in the longest outline.
    longest_outline: usize,
}

impl Serialize for StenoDictionary {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        self.entries.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for StenoDictionary {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries = FxHashMap::<Outline, Output>::deserialize(deserializer)?;
        Ok(Self::new(entries))
    }
}

impl StenoDictionary {
    /// _O(n)_ Creates a [`StenoDictionary`] from its entries and builds the reverse index.
    pub fn new(entries: FxHashMap<Outline, Output>) -> Self {
        let mut rev = FxHashMap::<Output, Vec<Outline>>::default();
        for (outline, output) in &entries {
            rev.entry(output.clone()).or_default().push(outline.clone());
        }
        let mut case_rev = FxHashMap::<String, Vec<Output>>::default();
        for output in rev.keys() {
            let Output::String(text) = output;
            case_rev
                .entry(text.to_lowercase())
                .or_default()
                .push(output.clone());
        }
        let longest_outline = entries.keys().map(|o| o.0.len()).max().unwrap_or(0);
        Self {
            enabled: true,
            entries,
            rev,
            case_rev,
            longest_outline,
        }
    }

    /// _O(n)_ Reads a dictionary in Plover JSON format, normalizing its outlines for a
    /// [`StenoKeyboardLayout`].
    ///
    /// Digits read as [`PLOVER_ENGLISH_DIGITS`]. Outlines that do not parse are dropped with a
    /// warning, and of outlines that normalize to the same one, the last in the file wins, as in
    /// Plover.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if the text is not a JSON object of strings.
    pub fn from_plover_json(
        json: &str,
        layout: &StenoKeyboardLayout,
    ) -> Result<Self, serde_json::Error> {
        let OrderedEntries(raw) = serde_json::from_str(json)?;
        let mut entries = FxHashMap::default();
        let mut invalid = Vec::new();
        for (outline, output) in raw {
            match outline.normalize(layout, Some(&PLOVER_ENGLISH_DIGITS)) {
                Some(outline) => {
                    entries.insert(outline, output);
                }
                None => invalid.push(outline),
            }
        }
        if !invalid.is_empty() {
            log::warn!(
                "dropped {} outlines that do not parse, such as {}",
                invalid.len(),
                invalid[0]
            );
        }
        Ok(Self::new(entries))
    }

    /// _O(2^d)_ Creates the builtin numbers dictionary of a [`StenoKeyboardLayout`], where `d` is
    /// the number of digits in a [`DigitNotation`].
    ///
    /// Each stroke of the number key with digit keys translates to its digits in steno order, so
    /// that `#SH` writes `14`, as Plover writes such strokes when they are untranslated. It is
    /// empty if the layout lacks the number key.
    pub fn numbers(layout: &StenoKeyboardLayout, digits: &DigitNotation) -> Self {
        let Some(number_key) = layout.keys.iter().position(|&k| k == digits.number_key) else {
            return Self::new(FxHashMap::default());
        };
        let digit_keys = layout
            .keys
            .iter()
            .enumerate()
            .filter_map(|(i, &k)| Some((i, digits.digit_of(k)?)))
            .collect::<Vec<_>>();

        let entries = (1usize..1 << digit_keys.len())
            .map(|subset| {
                let (mask, text) = digit_keys
                    .iter()
                    .enumerate()
                    .filter(|(bit, _)| subset & (1 << bit) != 0)
                    .fold(
                        (1 << number_key, String::new()),
                        |(mask, mut text), (_, &(i, digit))| {
                            text.push(digit);
                            (mask | 1 << i, text)
                        },
                    );
                let stroke = layout.canoncial_from_stroke(Stroke::new(mask));
                (Outline(vec![stroke]), Output::String(text))
            })
            .collect();
        Self::new(entries)
    }

    /// Looks up the [`Output`] of an [`Outline`].
    pub fn get(&self, outline: &Outline) -> Option<&Output> {
        self.entries.get(outline)
    }

    /// Looks up the [`Outline`]s that translate to an [`Output`].
    pub fn rev_get(&self, output: &Output) -> Option<&Vec<Outline>> {
        self.rev.get(output)
    }

    /// Maps an [`Outline`] to an [`Output`], replacing the output it had.
    pub fn insert(&mut self, outline: Outline, output: Output) {
        if let Some(old) = self.entries.insert(outline.clone(), output.clone()) {
            if old == output {
                return;
            }
            if let Some(outlines) = self.rev.get_mut(&old) {
                outlines.retain(|o| *o != outline);
                if outlines.is_empty() {
                    self.rev.remove(&old);
                    let Output::String(text) = &old;
                    let lowercase = text.to_lowercase();
                    if let Some(outputs) = self.case_rev.get_mut(&lowercase) {
                        outputs.retain(|o| *o != old);
                        if outputs.is_empty() {
                            self.case_rev.remove(&lowercase);
                        }
                    }
                }
            }
        }
        self.longest_outline = self.longest_outline.max(outline.0.len());
        let outlines = self.rev.entry(output.clone()).or_default();
        if outlines.is_empty() {
            let Output::String(text) = &output;
            self.case_rev
                .entry(text.to_lowercase())
                .or_default()
                .push(output.clone());
        }
        outlines.push(outline);
    }

    /// Returns a dictionary of the entries whose [`Output`] passes a test, enabled as this one.
    pub fn retain(&self, keep: impl Fn(&Output) -> bool) -> Self {
        let entries = self
            .entries
            .iter()
            .filter(|(_, output)| keep(output))
            .map(|(outline, output)| (outline.clone(), output.clone()))
            .collect();
        let mut dict = Self::new(entries);
        dict.enabled = self.enabled;
        dict
    }

    /// Looks up the [`Output`]s whose lowercase is the given text.
    pub fn case_rev_get(&self, lowercase: &str) -> &[Output] {
        self.case_rev.get(lowercase).map_or(&[], Vec::as_slice)
    }

    /// Returns the number of strokes in the longest [`Outline`].
    pub fn longest_outline(&self) -> usize {
        self.longest_outline
    }
}

/// Adds an entry to the text of a Plover JSON dictionary, and returns the text to save.
///
/// Entries keep their order, and the new one replaces those whose outlines normalize to its
/// [`Outline`] for a [`StenoKeyboardLayout`], or else comes last. The text is written as Plover
/// saves dictionaries: an entry per line, without indentation or escaped non-ASCII characters.
///
/// # Errors
///
/// Returns a [`serde_json::Error`] if the text is not a JSON object of strings.
pub fn add_to_plover_json(
    json: &str,
    outline: &Outline,
    output: &Output,
    layout: &StenoKeyboardLayout,
) -> Result<String, serde_json::Error> {
    let OrderedEntries(mut entries) = serde_json::from_str(json)?;
    let mut replaced = false;
    entries.retain_mut(|(o, v)| {
        if o.normalize(layout, Some(&PLOVER_ENGLISH_DIGITS)).as_ref() != Some(outline) {
            return true;
        }
        if replaced {
            return false;
        }
        replaced = true;
        *o = outline.clone();
        *v = output.clone();
        true
    });
    if !replaced {
        entries.push((outline.clone(), output.clone()));
    }
    let mut text = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"");
    let mut serializer = serde_json::Serializer::with_formatter(&mut text, formatter);
    serializer.collect_map(entries.iter().map(|(o, v)| (o, v)))?;
    let mut text = String::from_utf8_lossy(&text).into_owned();
    text.push('\n');
    Ok(text)
}

/// Entries of a JSON object in file order.
struct OrderedEntries(Vec<(Outline, Output)>);

impl<'de> Deserialize<'de> for OrderedEntries {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        /// Collects the entries of a map in order.
        struct EntriesVisitor;

        impl<'de> Visitor<'de> for EntriesVisitor {
            type Value = OrderedEntries;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map from outlines to outputs")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(0));
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(OrderedEntries(entries))
            }
        }

        deserializer.deserialize_map(EntriesVisitor)
    }
}

/// Dictionary that qlover generates instead of reading from a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    /// Strokes of the number key with digit keys, from [`StenoDictionary::numbers`].
    Numbers,
}

impl Builtin {
    /// Every builtin dictionary.
    pub const ALL: [Self; 1] = [Self::Numbers];

    /// Returns the name of the dictionary, as in `builtin:numbers`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Numbers => "numbers",
        }
    }

    /// Looks up a [`Builtin`] by name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }

    /// _O(2^d)_ Generates the dictionary for a [`StenoKeyboardLayout`].
    pub fn generate(self, layout: &StenoKeyboardLayout) -> StenoDictionary {
        match self {
            Self::Numbers => StenoDictionary::numbers(layout, &PLOVER_ENGLISH_DIGITS),
        }
    }
}

/// Stack of [`StenoDictionary`]s, searched from the first, skipping disabled ones.
#[derive(Debug, Clone, Default)]
pub struct Dictionaries {
    /// Dictionaries in search order.
    pub stack: Vec<StenoDictionary>,
}

impl Dictionaries {
    /// Returns the enabled dictionaries in search order.
    fn enabled(&self) -> impl Iterator<Item = &StenoDictionary> {
        self.stack.iter().filter(|d| d.enabled)
    }

    /// Looks up the [`Output`] of an [`Outline`] in the first dictionary that has it, or `None`
    /// if that one maps it to [`Output::DELETED`], as Plover's `lookup`.
    pub fn get(&self, outline: &Outline) -> Option<&Output> {
        self.enabled()
            .find_map(|d| d.get(outline))
            .filter(|o| !o.is_deleted())
    }

    /// Looks up the [`Outline`]s that translate to an [`Output`], leaving out those that an
    /// earlier dictionary maps to something else, [`Output::DELETED`] included, as Plover's
    /// `reverse_lookup`.
    pub fn reverse_lookup(&self, output: &Output) -> FxHashSet<&Outline> {
        let mut found = FxHashSet::default();
        for (i, dict) in self.stack.iter().enumerate() {
            let Some(outlines) = dict.rev_get(output).filter(|_| dict.enabled) else {
                continue;
            };
            found.extend(outlines.iter().filter(|o| {
                self.stack[..i]
                    .iter()
                    .all(|d| !d.enabled || d.get(o).is_none())
            }));
        }
        found
    }

    /// Looks up the [`Output`]s of any dictionary whose lowercase is the given text, as Plover's
    /// `casereverse_lookup`.
    pub fn case_reverse_lookup(&self, lowercase: &str) -> FxHashSet<&Output> {
        self.enabled()
            .flat_map(|d| d.case_rev_get(lowercase))
            .collect()
    }

    /// Returns the dictionaries with only the entries whose [`Output`] passes a test.
    pub fn retain(&self, keep: impl Fn(&Output) -> bool) -> Self {
        Self {
            stack: self.stack.iter().map(|d| d.retain(&keep)).collect(),
        }
    }

    /// Returns the number of strokes in the longest [`Outline`] of any enabled dictionary.
    pub fn longest_outline(&self) -> usize {
        self.enabled()
            .map(StenoDictionary::longest_outline)
            .max()
            .unwrap_or(0)
    }
}
