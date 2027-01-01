//! Steno dictionaries that map outlines to outputs.

#[cfg(test)]
mod test;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, MapAccess, Visitor},
};

use std::{borrow::Cow, fmt};

use crate::model::{
    formatting::{actions, writes_only},
    keys::{self, DigitNotation, StenoKeyboardLayout, Stroke},
};

pub use qlover_core::dictionary::*;

/// Bank of [`Banks`] as written in a file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BankFile {
    /// Keys of the bank, separated by spaces.
    keys: String,
    /// Text of each chord of the keys.
    outputs: FxHashMap<String, String>,
}

/// Spells a stroke by the text of the chord in each bank of keys, as Pinchord does.
#[derive(Debug, Clone)]
pub(crate) struct Banks {
    /// Layout that the outlines are in.
    layout: StenoKeyboardLayout,
    /// Keys of each bank with the texts of their chords, in the order of the text.
    pub(crate) banks: Vec<(Stroke, FxHashMap<Stroke, String>)>,
}

impl Banks {
    /// Spells an [`Outline`], or returns `None` if it has several strokes or a key in no bank.
    ///
    /// The letters of its keys stand for a chord without a text.
    fn spell(&self, outline: &Outline) -> Option<Output> {
        let [notation] = &outline.0[..] else {
            return None;
        };
        let mut rest = self.layout.parse_stroke(notation)?;
        let mut text = String::new();
        for (keys, outputs) in &self.banks {
            let chord = rest & *keys;
            rest = rest.without(chord);
            match outputs.get(&chord) {
                Some(output) => text.push_str(output),
                None => text.extend(self.layout.stroke_to_keys(chord).map(|k| k.letter)),
            }
        }
        rest.is_empty().then_some(Output::String(text))
    }
}

/// Maps [`Outline`]s to [`Output`]s, with a reverse index from outputs to outlines.
///
/// # Serialization format
///
/// A dictionary is serialized as a map from outlines to outputs, without
/// [`enabled`](Self::enabled) and what [`from_banks_json`](Self::from_banks_json) reads.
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
    /// Entries of one stroke that translate only right after a translation by this dictionary, as
    /// the `dict` of a `.modal` dictionary.
    pub(crate) sustained: FxHashMap<Outline, Output>,
    /// Spells the strokes without an entry.
    pub(crate) banks: Option<Banks>,
    /// Entries of the file that were left out, if any.
    skipped: Option<Skipped>,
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
    /// Returns the number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns which entries of its file were left out when it was read, if any.
    pub fn skipped(&self) -> Option<&Skipped> {
        self.skipped.as_ref()
    }

    /// Returns whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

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
            sustained: FxHashMap::default(),
            banks: None,
            skipped: None,
        }
    }

    /// _O(n)_ Reads a dictionary of the Plover plugin `plover-modal-dictionary`, as
    /// [`StenoDictionary::from_plover_json`] reads one in Plover JSON format.
    ///
    /// Its `entry` always translates, and after that its `dict` too, until a stroke that neither
    /// has. Only dictionaries with the default options, and strokes for `dict`, are read.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if the text is not such a dictionary.
    pub fn from_modal_json(
        json: &str,
        layout: &StenoKeyboardLayout,
    ) -> Result<Self, serde_json::Error> {
        let modal: ModalFile = serde_json::from_str(json)?;
        let options = [
            ("exclude_entry", modal.exclude_entry, false),
            ("exit_on_mismatch", modal.exit_on_mismatch, true),
            ("exit_on_match", modal.exit_on_match, false),
            ("ignore_folding", modal.ignore_folding, true),
        ];
        if let Some((name, value, _)) = options.iter().find(|o| o.1 != o.2) {
            return Err(de::Error::custom(format!(
                "{name} = {value} is not supported"
            )));
        }
        let (sustained, of_dict) = normalized(modal.dict, layout);
        if let Some(outline) = sustained.keys().find(|o| o.0.len() != 1) {
            return Err(de::Error::custom(format!(
                "dict has an outline of several strokes: {outline}"
            )));
        }
        let (entries, of_entry) = normalized(modal.entry, layout);
        let read = of_entry.total + of_dict.total;
        Ok(Self {
            sustained,
            skipped: Skipped {
                count: of_entry.count + of_dict.count,
                total: read,
                example: if of_entry.count > 0 {
                    of_entry.example
                } else {
                    of_dict.example
                },
            }
            .if_any(),
            ..Self::new(entries)
        })
    }

    /// Reads a dictionary that spells every stroke by its banks of keys: a JSON list of the `keys`
    /// of each bank and the `outputs` of their chords.
    ///
    /// It has no entries, and is empty if the [`StenoKeyboardLayout`] lacks a key.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if the text is not such a list, or has an invalid chord.
    pub fn from_banks_json(
        json: &str,
        layout: &StenoKeyboardLayout,
    ) -> Result<Self, serde_json::Error> {
        let files: Vec<BankFile> = serde_json::from_str(json)?;
        let empty = Self::new(FxHashMap::default());
        let total = files.iter().map(|bank| bank.outputs.len()).sum();
        let mut banks = Vec::new();
        for BankFile { keys, outputs } in files {
            let parsed = keys::parse_keys(&keys)
                .ok_or_else(|| de::Error::custom(format!("invalid keys {keys:?}")))?;
            let Some(keys) = layout.stroke_from_keys(&parsed) else {
                let skipped = Skipped {
                    count: total,
                    total,
                    example: keys.clone(),
                };
                return Ok(Self {
                    skipped: skipped.if_any(),
                    ..empty
                });
            };
            let outputs = outputs.into_iter().map(|(chord, text)| {
                let stroke = layout.parse_stroke(&chord).filter(|&s| keys.contains(s));
                let stroke =
                    stroke.ok_or_else(|| de::Error::custom(format!("invalid chord {chord:?}")))?;
                Ok((stroke, text))
            });
            banks.push((keys, outputs.collect::<Result<_, serde_json::Error>>()?));
        }
        let layout = layout.clone();
        Ok(Self {
            banks: Some(Banks { layout, banks }),
            ..empty
        })
    }

    /// Looks up a stroke that translates only right after a translation by this dictionary, given
    /// that translation.
    fn get_sustained(
        &self,
        stroke: &Outline,
        last: &Outline,
        last_output: &Output,
    ) -> Option<&Output> {
        [&self.entries, &self.sustained]
            .iter()
            .any(|entries| entries.get(last) == Some(last_output))
            .then(|| self.sustained.get(stroke))?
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
        let (entries, skipped) = normalized(serde_json::from_str(json)?, layout);
        Ok(Self {
            skipped: skipped.if_any(),
            ..Self::new(entries)
        })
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
                let (mut stroke, text): (Stroke, String) = digit_keys
                    .iter()
                    .enumerate()
                    .filter(|(bit, _)| subset & (1 << bit) != 0)
                    .map(|(_, &key)| key)
                    .unzip();
                stroke.insert(number_key);
                let stroke = layout.canoncial_from_stroke(stroke);
                (Outline(vec![stroke]), Output::String(text))
            })
            .collect();
        Self::new(entries)
    }

    /// Looks up the [`Output`] of the entry of an [`Outline`], or else spells it by the banks of
    /// keys, if the dictionary has any.
    pub fn translate(&self, outline: &Outline) -> Option<Cow<'_, Output>> {
        let spell = || Some(Cow::Owned(self.banks.as_ref()?.spell(outline)?));
        self.get(outline).map(Cow::Borrowed).or_else(spell)
    }

    /// Looks up the [`Output`] of the entry of an [`Outline`].
    pub fn get(&self, outline: &Outline) -> Option<&Output> {
        self.entries.get(outline)
    }

    /// Looks up the [`Outline`]s that translate to an [`Output`].
    pub fn rev_get(&self, output: &Output) -> Option<&Vec<Outline>> {
        self.rev.get(output)
    }

    /// Returns the entries, in no order.
    pub fn iter(&self) -> impl Iterator<Item = (&Outline, &Output)> {
        self.entries.iter()
    }

    /// Takes an [`Outline`] out of the reverse index of an [`Output`].
    fn forget(&mut self, outline: &Outline, output: &Output) {
        let Some(outlines) = self.rev.get_mut(output) else {
            return;
        };
        outlines.retain(|o| o != outline);
        if !outlines.is_empty() {
            return;
        }
        self.rev.remove(output);
        let Output::String(text) = output;
        let lowercase = text.to_lowercase();
        if let Some(outputs) = self.case_rev.get_mut(&lowercase) {
            outputs.retain(|o| o != output);
            if outputs.is_empty() {
                self.case_rev.remove(&lowercase);
            }
        }
    }

    /// Removes the entry of an [`Outline`] and returns its [`Output`].
    ///
    /// _O(n)_ if the outline is one of the longest.
    pub fn remove(&mut self, outline: &Outline) -> Option<Output> {
        let output = self.entries.remove(outline)?;
        self.forget(outline, &output);
        if outline.0.len() == self.longest_outline {
            self.longest_outline = self.entries.keys().map(|o| o.0.len()).max().unwrap_or(0);
        }
        Some(output)
    }

    /// Maps an [`Outline`] to an [`Output`], replacing the output it had.
    pub fn insert(&mut self, outline: Outline, output: Output) {
        if let Some(old) = self.entries.insert(outline.clone(), output.clone()) {
            if old == output {
                return;
            }
            self.forget(&outline, &old);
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

    /// _O(n)_ Counts the entries that write characters without a key or do actions that are not
    /// there, by tests of the characters with a key and of the names of the actions, or returns
    /// `None` if there are none.
    ///
    /// It leaves out what is spelled by banks of keys.
    pub fn untypable(
        &self,
        has_key: impl Fn(char) -> bool,
        has_action: impl Fn(&str) -> bool,
    ) -> Option<Untypable> {
        let outputs = self.entries.values().chain(self.sustained.values());
        let texts = outputs.map(|Output::String(text)| text);
        let can_type = |text: &&String| {
            writes_only(text, &has_key) && actions(text).iter().all(|name| has_action(name))
        };
        let mut found = texts.filter(|text| !can_type(text));
        let first = found.next()?;
        let (count, example) = found.fold((1, first), |(n, least), text| (n + 1, least.min(text)));
        Some(Untypable {
            count,
            example: example.clone(),
        })
    }

    /// Returns a dictionary of the entries whose [`Output`] passes a test, enabled as this one.
    ///
    /// It spells nothing by banks of keys.
    pub fn retain(&self, keep: impl Fn(&Output) -> bool) -> Self {
        let entries = self
            .entries
            .iter()
            .filter(|(_, output)| keep(output))
            .map(|(outline, output)| (outline.clone(), output.clone()))
            .collect();
        let mut dict = Self::new(entries);
        dict.enabled = self.enabled;
        dict.sustained = self.sustained.clone();
        dict.sustained.retain(|_, output| keep(output));
        dict
    }

    /// Looks up the [`Output`]s whose lowercase is the given text.
    pub fn case_rev_get(&self, lowercase: &str) -> &[Output] {
        self.case_rev.get(lowercase).map_or(&[], Vec::as_slice)
    }

    /// Returns the number of strokes in the longest [`Outline`].
    pub fn longest_outline(&self) -> usize {
        self.longest_outline.max(self.banks.is_some().into())
    }
}

/// Writes line breaks and tabs as `\n`, `\r` and `\t`, and those escapes with another backslash.
pub fn escape(text: &str) -> String {
    ["n", "r", "t"]
        .iter()
        .fold(text.to_owned(), |text, c| {
            text.replace(&format!("\\{c}"), &format!("\\\\{c}"))
        })
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

/// Reads the escapes that [`escape`] writes, as Plover does what the user types.
pub fn unescape(text: &str) -> String {
    let mut read = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let (from, to) = match rest.as_bytes() {
            [b'\\', b'\\', b'n', ..] => (3, "\\n"),
            [b'\\', b'\\', b'r', ..] => (3, "\\r"),
            [b'\\', b'\\', b't', ..] => (3, "\\t"),
            [b'\\', b'n', ..] => (2, "\n"),
            [b'\\', b'r', ..] => (2, "\r"),
            [b'\\', b't', ..] => (2, "\t"),
            _ => (c.len_utf8(), &rest[..c.len_utf8()]),
        };
        read.push_str(to);
        rest = &rest[from..];
    }
    read
}

/// Entry to write to a dictionary, or to remove from it if the output is `None`.
pub type EntryChange = (Outline, Option<Output>);

/// Changes entries in the text of a Plover JSON dictionary, and returns the text to save with the
/// changes that undo these.
///
/// Entries keep their order, and a new one replaces those whose outlines normalize to its
/// [`Outline`] for a [`StenoKeyboardLayout`], or else comes last. The text is written as Plover
/// saves dictionaries: an entry per line, without indentation or escaped non-ASCII characters.
///
/// The changes must have different outlines.
///
/// # Errors
///
/// Returns a [`serde_json::Error`] if the text is not a JSON object of strings.
pub fn edit_plover_json(
    json: &str,
    changes: &[EntryChange],
    layout: &StenoKeyboardLayout,
) -> Result<(String, Vec<EntryChange>), serde_json::Error> {
    let OrderedEntries(mut entries) = serde_json::from_str(json)?;
    let mut undo = changes
        .iter()
        .map(|(outline, _)| (outline.clone(), None))
        .collect::<Vec<EntryChange>>();
    let mut placed = vec![false; changes.len()];
    entries.retain_mut(|(o, v)| {
        let outline = o.normalize(layout, Some(&PLOVER_ENGLISH_DIGITS));
        let change = outline.and_then(|outline| changes.iter().position(|c| c.0 == outline));
        let Some(i) = change else {
            return true;
        };
        // The last of them is the one that translated.
        undo[i].1 = Some(v.clone());
        let (outline, Some(output)) = &changes[i] else {
            return false;
        };
        if placed[i] {
            return false;
        }
        placed[i] = true;
        *o = outline.clone();
        *v = output.clone();
        true
    });
    for ((outline, output), placed) in changes.iter().zip(placed) {
        if let (Some(output), false) = (output, placed) {
            entries.push((outline.clone(), output.clone()));
        }
    }
    let mut text = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"");
    let mut serializer = serde_json::Serializer::with_formatter(&mut text, formatter);
    serializer.collect_map(entries.iter().map(|(o, v)| (o, v)))?;
    let mut text = String::from_utf8_lossy(&text).into_owned();
    text.push('\n');
    Ok((text, undo))
}

/// Entries of a dictionary that write characters without a key or do actions that are not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untypable {
    /// How many there are.
    pub count: usize,
    /// Text of one of them.
    pub example: String,
}

/// Entries of a dictionary file that were left out, as their outlines do not fit the
/// [`StenoKeyboardLayout`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// How many were left out.
    pub count: usize,
    /// How many the file has.
    pub total: usize,
    /// One of their outlines, or the keys of a bank.
    pub example: String,
}

impl Skipped {
    /// Returns `None` if nothing was left out.
    fn if_any(self) -> Option<Self> {
        (self.count > 0).then_some(self)
    }
}

/// Normalizes the outlines of a file for a [`StenoKeyboardLayout`], dropping those that do not
/// parse with a warning, and returns which.
fn normalized(
    OrderedEntries(raw): OrderedEntries,
    layout: &StenoKeyboardLayout,
) -> (FxHashMap<Outline, Output>, Skipped) {
    let total = raw.len();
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
    let skipped = Skipped {
        count: invalid.len(),
        total,
        example: invalid.first().map(ToString::to_string).unwrap_or_default(),
    };
    (entries, skipped)
}

/// Contents of a `.modal` dictionary.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct ModalFile {
    /// Whether `entry` stops translating once `dict` does.
    exclude_entry: bool,
    /// Whether a stroke that the dictionary lacks ends `dict`.
    exit_on_mismatch: bool,
    /// Whether a stroke of `dict` ends it.
    exit_on_match: bool,
    /// Whether strokes with a suffix key folded off do not count.
    ignore_folding: bool,
    /// Entries that always translate.
    entry: OrderedEntries,
    /// Entries that translate after one of the dictionary did.
    dict: OrderedEntries,
}

impl Default for ModalFile {
    fn default() -> Self {
        Self {
            exclude_entry: false,
            exit_on_mismatch: true,
            exit_on_match: false,
            ignore_folding: true,
            entry: OrderedEntries::default(),
            dict: OrderedEntries::default(),
        }
    }
}

/// Entries of a JSON object in file order.
#[derive(Default)]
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

/// Dictionary built into qlover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    /// No entries.
    Empty,
    /// Strokes of the number key with digit keys, from [`StenoDictionary::numbers`].
    Numbers,
}

impl Builtin {
    /// Every builtin dictionary.
    pub const ALL: [Self; 2] = [Self::Empty, Self::Numbers];

    /// Returns the name of the dictionary, as in `builtin:numbers`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Numbers => "numbers",
        }
    }

    /// Looks up a [`Builtin`] by name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }

    /// Generates the dictionary for a [`StenoKeyboardLayout`].
    pub fn load(self, layout: &StenoKeyboardLayout) -> StenoDictionary {
        match self {
            Self::Empty => StenoDictionary::new(FxHashMap::default()),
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
    pub fn get(&self, outline: &Outline) -> Option<Cow<'_, Output>> {
        self.enabled()
            .find_map(|d| d.translate(outline))
            .filter(|o| !o.is_deleted())
    }

    /// Looks up a stroke that translates only right after the last translation, given its
    /// [`Outline`] and [`Output`], unless an earlier dictionary has the stroke.
    pub fn get_sustained(
        &self,
        stroke: &Outline,
        last: &Outline,
        last_output: &Output,
    ) -> Option<&Output> {
        self.enabled()
            .map(|d| {
                (
                    d.get_sustained(stroke, last, last_output),
                    d.translate(stroke),
                )
            })
            .find(|(sustained, always)| sustained.is_some() || always.is_some())?
            .0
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
                    .all(|d| !d.enabled || d.translate(o).is_none())
            }));
        }
        found
    }

    /// Looks up the [`Output`]s of any enabled dictionary whose lowercase is the given text, as
    /// Plover's `casereverse_lookup`.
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

impl Dictionary for Dictionaries {
    fn get(&self, outline: &[Stroke], layout: &StenoKeyboardLayout) -> Option<Output> {
        let output = self.get(&Outline::from_strokes(outline, layout))?;
        Some(output.into_owned())
    }

    fn get_sustained(
        &self,
        stroke: Stroke,
        last: &[Stroke],
        last_output: &Output,
        layout: &StenoKeyboardLayout,
    ) -> Option<Output> {
        let [stroke, last] = [&[stroke], last].map(|s| Outline::from_strokes(s, layout));
        self.get_sustained(&stroke, &last, last_output).cloned()
    }

    fn longest_outline(&self) -> usize {
        self.longest_outline()
    }
}
