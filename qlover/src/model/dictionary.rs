//! Steno dictionaries that map outlines to outputs.
//!
//! `{plover:deleted}` entries are not supported.

#[cfg(test)]
mod test;

use rustc_hash::FxHashMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use std::fmt;

/// Sequence of strokes, each in string notation.
///
/// # Serialization format
///
/// An outline is serialized as one string of its strokes joined with `/`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Outline(pub Vec<String>);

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

/// Maps [`Outline`]s to [`Output`]s, with a reverse index from outputs to outlines.
///
/// # Serialization format
///
/// A dictionary is serialized as a map from outlines to outputs.
#[derive(Debug, Clone)]
pub struct StenoDictionary {
    /// Output of each outline.
    entries: FxHashMap<Outline, Output>,
    /// Outlines of each output, the reverse of [`entries`](Self::entries).
    rev: FxHashMap<Output, Vec<Outline>>,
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
        Self { entries, rev }
    }

    /// Looks up the [`Output`] of an [`Outline`].
    pub fn get(&self, outline: &Outline) -> Option<&Output> {
        self.entries.get(outline)
    }

    /// Looks up the [`Outline`]s that translate to an [`Output`].
    pub fn rev_get(&self, output: &Output) -> Option<&Vec<Outline>> {
        self.rev.get(output)
    }
}

/// Stack of [`StenoDictionary`]s, searched from the first.
#[derive(Debug, Clone, Default)]
pub struct Dictionaries {
    /// Dictionaries in search order.
    pub stack: Vec<StenoDictionary>,
}

impl Dictionaries {
    /// Looks up the [`Output`] of an [`Outline`] in the first dictionary that has it.
    pub fn get(&self, outline: &Outline) -> Option<&Output> {
        self.stack.iter().find_map(|d| d.get(outline))
    }

    /// Looks up the [`Outline`]s of an [`Output`] in the first dictionary that has it.
    pub fn rev_get(&self, output: &Output) -> Option<&Vec<Outline>> {
        self.stack.iter().find_map(|d| d.rev_get(output))
    }
}
