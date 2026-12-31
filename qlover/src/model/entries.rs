//! Searches the entries of dictionaries by how they start, as Plover's dictionary editor does, but
//! ignoring case.

#[cfg(test)]
mod test;

use crate::model::{
    dictionary::{Dictionaries, Outline, Output, StenoDictionary, escape},
    keys::StenoKeyboardLayout,
};

/// Which entries to find: those that start with both texts, ignoring case.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct EntryFilter {
    /// Start of the outline.
    pub outline: String,
    /// Start of the text, with line breaks and tabs written as `\n`, `\r` and `\t`.
    pub text: String,
}

/// Entry of a dictionary that [`EntryFilter::find`] found.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FoundEntry {
    /// Index of the dictionary.
    pub dictionary: usize,
    /// Outline of the entry.
    pub outline: Outline,
    /// Text of the entry, with line breaks and tabs written as `\n`, `\r` and `\t`.
    pub text: String,
}

/// Returns whether a text starts with another, which is lowercase, ignoring case.
fn starts_with(text: &str, lowercase: &str) -> bool {
    let mut chars = text.chars().flat_map(char::to_lowercase);
    lowercase.chars().all(|c| chars.next() == Some(c))
}

impl EntryFilter {
    /// Returns whether the filter is blank, which finds nothing.
    pub fn is_blank(&self) -> bool {
        self.outline.trim().is_empty() && self.text.trim().is_empty()
    }

    /// Finds entries of enabled and disabled dictionaries, up to a number of them, and returns them
    /// with how many there are.
    ///
    /// Those that the filter has in full come first, as they are what a lookup is for. Both parts
    /// are in the steno order of a [`StenoKeyboardLayout`].
    pub fn find(
        &self,
        dictionaries: &Dictionaries,
        layout: &StenoKeyboardLayout,
        limit: usize,
    ) -> (Vec<FoundEntry>, usize) {
        if self.is_blank() {
            return (Vec::new(), 0);
        }
        self.find_among(dictionaries.stack.iter().enumerate(), layout, limit)
    }

    /// Finds entries of one dictionary, by its index, in the order of [`find`](Self::find).
    ///
    /// A blank filter finds all.
    pub fn find_in(
        &self,
        dictionaries: &Dictionaries,
        index: usize,
        layout: &StenoKeyboardLayout,
    ) -> Vec<FoundEntry> {
        let dictionary = dictionaries.stack.get(index).map(|dict| (index, dict));
        self.find_among(dictionary.into_iter(), layout, usize::MAX)
            .0
    }

    /// Finds entries of dictionaries with their indices, as [`find`](Self::find) does.
    fn find_among<'a>(
        &self,
        dictionaries: impl Iterator<Item = (usize, &'a StenoDictionary)>,
        layout: &StenoKeyboardLayout,
        limit: usize,
    ) -> (Vec<FoundEntry>, usize) {
        let outline_start = self.outline.trim().to_lowercase();
        let text_start = self.text.trim().to_lowercase();
        let mut found = Vec::new();
        for (dictionary, dict) in dictionaries {
            for (outline, Output::String(text)) in dict.iter() {
                if starts_with(&escape(text), &text_start)
                    && starts_with(&outline.to_string(), &outline_start)
                {
                    found.push((dictionary, outline, text));
                }
            }
        }
        let goes_on = |text: &str, start: &str| !start.is_empty() && text.to_lowercase() != start;
        found.sort_by_cached_key(|&(dictionary, outline, text)| {
            let strokes = outline.0.iter().map(|s| sort_key(s, layout));
            let partial = goes_on(&escape(text), &text_start)
                || goes_on(&outline.to_string(), &outline_start);
            (partial, strokes.collect::<Vec<_>>(), outline, dictionary)
        });
        let count = found.len();
        let entries = found.into_iter().take(limit);
        let entries = entries.map(|(dictionary, outline, text)| FoundEntry {
            dictionary,
            outline: outline.clone(),
            text: escape(text),
        });
        (entries.collect(), count)
    }
}

/// Returns the positions of the keys of a stroke in the layout, which order strokes as in Plover.
fn sort_key(stroke: &str, layout: &StenoKeyboardLayout) -> Vec<usize> {
    let Some(stroke) = layout.parse_stroke(stroke) else {
        return Vec::new();
    };
    let keys = layout.stroke_to_keys(stroke);
    keys.filter_map(|key| layout.keys.iter().position(|&k| k == key))
        .collect()
}
