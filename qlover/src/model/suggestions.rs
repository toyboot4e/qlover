//! Outlines that write a text, for looking it up, following Plover's suggestions.

#[cfg(test)]
mod test;

use crate::model::dictionary::{Dictionaries, Outline, Output};

/// Forms of a text that Plover looks up too: as is, attached, glued and as a key combination.
const MODS: &[(&str, &str)] = &[
    ("", ""),
    ("{^", "}"),
    ("{^}", ""),
    ("{^", "^}"),
    ("{^}", "{^}"),
    ("{", "^}"),
    ("", "{^}"),
    ("{&", "}"),
    ("{#", "}"),
];

/// Dictionary text that writes a looked-up text, with the outlines that translate to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// Dictionary text.
    pub text: String,
    /// Outlines, fewest strokes first, then fewest keys.
    pub outlines: Vec<Outline>,
}

/// Finds the outlines that write a text, as Plover's lookup does.
///
/// Besides the text, it looks up the text without surrounding spaces, its lowercase, the texts of
/// the dictionaries that differ from it only in case, and each of those attached `{^…}`, glued
/// `{&…}` or as a key combination `{#…}`. Plover lists them in no fixed order; here the text comes
/// first, then the others in order of characters.
pub fn find(dicts: &Dictionaries, text: &str) -> Vec<Suggestion> {
    let mut texts = vec![text.to_owned()];
    let stripped = text.trim_matches(' ');
    if !stripped.is_empty() && stripped != text {
        texts.push(stripped.to_owned());
    }
    let lowercase = text.to_lowercase();
    let mut similar = dicts
        .case_reverse_lookup(&lowercase)
        .into_iter()
        .map(|Output::String(s)| s.clone())
        .collect::<Vec<_>>();
    similar.push(lowercase);
    similar.sort();
    for t in similar {
        if !texts.contains(&t) {
            texts.push(t);
        }
    }

    let mut suggestions = Vec::new();
    for t in &texts {
        for (before, after) in MODS {
            let text = format!("{before}{t}{after}");
            let mut outlines = dicts
                .reverse_lookup(&Output::String(text.clone()))
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            if outlines.is_empty() {
                continue;
            }
            outlines.sort_by_cached_key(|o| {
                let keys = o.0.iter().map(|s| s.chars().count()).sum::<usize>();
                (o.0.len(), keys, o.0.clone())
            });
            suggestions.push(Suggestion { text, outlines });
        }
    }
    suggestions
}
