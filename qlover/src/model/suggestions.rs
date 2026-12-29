//! Outlines that write a text, for looking it up.

#[cfg(test)]
mod test;

use std::collections::BTreeSet;

use crate::model::dictionary::{Dictionaries, Outline, Output};

/// Dictionary text that writes a looked-up text, with the outlines that translate to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// Dictionary text.
    pub text: String,
    /// Outlines, fewest strokes first, then fewest keys.
    pub outlines: Vec<Outline>,
}

/// Finds the outlines that write a text, in any case, attached, glued or as a key
/// combination.
///
/// The text comes first, then the text without the spaces around it, then the others in order of
/// characters.
pub fn find(dicts: &Dictionaries, text: &str) -> Vec<Suggestion> {
    let lowercase = text.to_lowercase();
    let similar = dicts.case_reverse_lookup(&lowercase).into_iter();
    let mut others = similar
        .map(|Output::String(s)| s.clone())
        .chain([lowercase])
        .collect::<BTreeSet<_>>();
    let mut texts = Vec::new();
    for first in [text, text.trim_matches(' ')] {
        others.remove(first);
        if (text.is_empty() || !first.is_empty()) && !texts.iter().any(|t| t == first) {
            texts.push(first.to_owned());
        }
    }
    texts.extend(others);
    texts
        .iter()
        .flat_map(|text| forms(text))
        .filter_map(|text| suggestion(dicts, text))
        .collect()
}

/// Returns the dictionary texts that write a text: as a word, attached on either side or both,
/// glued, or as a key combination.
fn forms(text: &str) -> Vec<String> {
    let mut forms = vec![text.to_owned()];
    for (before, after) in [("^", ""), ("", "^"), ("^", "^")] {
        forms.push(format!("{{{before}{text}{after}}}"));
        let joint = |side: &str| if side.is_empty() { "" } else { "{^}" };
        forms.push([joint(before), text, joint(after)].concat());
    }
    forms.extend(["&", "#"].map(|sign| format!("{{{sign}{text}}}")));
    forms
}

/// Looks up the outlines of a dictionary text, or returns `None` if there are none.
fn suggestion(dicts: &Dictionaries, text: String) -> Option<Suggestion> {
    let output = Output::String(text);
    let found = dicts.reverse_lookup(&output);
    let mut outlines = found.into_iter().cloned().collect::<Vec<_>>();
    outlines.sort_by_cached_key(|Outline(strokes)| {
        let keys = strokes.iter().map(|s| s.chars().count()).sum::<usize>();
        (strokes.len(), keys, strokes.clone())
    });
    let Output::String(text) = output;
    (!outlines.is_empty()).then_some(Suggestion { text, outlines })
}
