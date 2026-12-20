//! Converts strokes into translations with the longest dictionary match, following Plover's
//! translator.
//!
//! [`crate::model::formatting::Formatter`] turns the translations into text.

#[cfg(test)]
mod test;

use std::fmt;

use crate::model::{
    dictionary::{Dictionaries, Outline, Output},
    formatting::Action,
    keys::Stroke,
    systems::StenoSystem,
};

/// Number of strokes kept for undo when the dictionaries have no longer outline, as Plover's
/// default.
pub const UNDO_LEVELS: usize = 100;

/// Dictionary output that runs Plover's undo macro, as `commands.json` maps `*` to.
const UNDO_MACRO: &str = "=undo";

/// Strokes with the [`Output`] that they translate to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Translation {
    /// Strokes of the translation.
    pub strokes: Vec<Stroke>,
    /// Strokes in canonical notation.
    pub outline: Outline,
    /// Dictionary output, or `None` if no dictionary translates the strokes.
    pub output: Option<Output>,
    /// Translations that this one replaced, restored when it is undone.
    replaced: Vec<Translation>,
    /// Actions that formatting the translation made, which later formatting reads.
    pub formatting: Vec<Action>,
}

impl Translation {
    /// Returns whether undoing the translation changes the text, so that an undo stops there.
    ///
    /// A translation that is not formatted, or that replaced others, always does.
    pub fn has_undo(&self) -> bool {
        self.formatting.is_empty()
            || !self.replaced.is_empty()
            || self.formatting.iter().any(|a| {
                a.text.as_ref().is_some_and(|t| !t.is_empty()) || !a.prev_replace.is_empty()
            })
    }
}

impl fmt::Display for Translation {
    /// Writes the output, or the outline if the strokes are untranslated.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.output {
            Some(Output::String(s)) => f.write_str(s),
            None => write!(f, "{}", self.outline),
        }
    }
}

/// Change of the translations by one stroke: what to take back, then what to emit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Diff {
    /// Translations to take back, oldest first.
    pub undone: Vec<Translation>,
    /// Translations to emit, oldest first.
    pub done: Vec<Translation>,
}

impl fmt::Display for Diff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let join = |ts: &[Translation]| {
            ts.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        };
        match (self.undone.is_empty(), self.done.is_empty()) {
            (true, _) => f.write_str(&join(&self.done)),
            (false, true) => write!(f, "undo {}", join(&self.undone)),
            (false, false) => write!(f, "{} (replacing {})", join(&self.done), join(&self.undone)),
        }
    }
}

/// Translates strokes into [`Translation`]s, keeping the recent ones so that a longer outline
/// or an undo can replace them.
#[derive(Debug, Clone)]
pub struct Translator {
    /// Recent translations, oldest first.
    translations: Vec<Translation>,
    /// Newest translation dropped from [`translations`](Self::translations), kept as the context
    /// of formatting when no recent one is left.
    tail: Option<Translation>,
    /// Number of strokes kept for undo, at least.
    undo_levels: usize,
}

impl Default for Translator {
    fn default() -> Self {
        Self::new()
    }
}

impl Translator {
    /// Creates a [`Translator`] that keeps [`UNDO_LEVELS`] strokes.
    pub fn new() -> Self {
        Self {
            translations: Vec::new(),
            tail: None,
            undo_levels: UNDO_LEVELS,
        }
    }

    /// Returns the recent translations, oldest first.
    pub fn translations(&self) -> &[Translation] {
        &self.translations
    }

    /// Forgets the recent translations, so that new strokes cannot replace them.
    pub fn clear(&mut self) {
        self.translations.clear();
        self.tail = None;
    }

    /// Splits the recent translations into the context of formatting and the last ones, which a
    /// [`Diff`] with as many done translations added.
    ///
    /// The context is the translations before the last ones, or the newest dropped translation
    /// if there are none.
    ///
    /// # Panics
    ///
    /// Panics if there are fewer recent translations than asked for.
    pub fn split_for_format(&mut self, n_done: usize) -> (&[Translation], &mut [Translation]) {
        let at = self.translations.len() - n_done;
        let (prev, done) = self.translations.split_at_mut(at);
        let prev = match (&*prev, &self.tail) {
            ([], Some(tail)) => std::slice::from_ref(tail),
            _ => prev,
        };
        (prev, done)
    }

    /// Translates a [`Stroke`] of a [`StenoSystem`] with [`Dictionaries`].
    ///
    /// In order, it tries an outline that ends with the stroke and replaces recent translations,
    /// the stroke alone, then the same with a suffix key folded off the stroke. The undo stroke
    /// takes back the last translation unless a dictionary maps it. A stroke that nothing
    /// translates becomes an untranslated [`Translation`].
    pub fn translate(
        &mut self,
        stroke: Stroke,
        system: &dyn StenoSystem,
        dicts: &Dictionaries,
    ) -> Diff {
        let lookup = Lookup { system, dicts };
        let max_len = dicts.longest_outline();

        let output = lookup.with_suffix(&[stroke], &[], max_len);
        let is_undo = match &output {
            None => system.undo_stroke() == Some(stroke),
            Some(Output::String(s)) => s == UNDO_MACRO,
        };
        if is_undo {
            return self.undo();
        }

        let t = self
            .longest_match(&lookup, 2, max_len, stroke, &[])
            .or_else(|| output.map(|output| lookup.translation(vec![stroke], Some(output))))
            .or_else(|| {
                let suffixes = lookup.involved_suffixes(stroke);
                if suffixes.is_empty() {
                    return None;
                }
                self.longest_match(&lookup, 1, max_len, stroke, &suffixes)
            })
            .unwrap_or_else(|| lookup.translation(vec![stroke], None));

        let undone = self
            .translations
            .split_off(self.translations.len() - t.replaced.len());
        self.translations.push(t.clone());
        self.restrict_size(max_len);
        Diff {
            undone,
            done: vec![t],
        }
    }

    /// Takes back the last translations up to one that changed the text, and restores the ones
    /// it replaced.
    ///
    /// Plover deletes the previous word with a key combination when there is nothing to undo.
    /// This takes back nothing instead.
    fn undo(&mut self) -> Diff {
        let mut diff = Diff::default();
        while let Some(t) = self.translations.pop() {
            let has_undo = t.has_undo();
            self.translations.extend(t.replaced.iter().cloned());
            diff.done = t.replaced.clone();
            diff.undone.insert(0, t);
            if has_undo {
                break;
            }
        }
        diff
    }

    /// Finds the longest outline of at least `min_len` and at most `max_len` strokes that ends
    /// with a [`Stroke`] and replaces recent translations.
    ///
    /// With suffixes, the stroke must contain one of them, which is looked up separately.
    fn longest_match(
        &self,
        lookup: &Lookup,
        min_len: usize,
        max_len: usize,
        stroke: Stroke,
        suffixes: &[(Stroke, Output)],
    ) -> Option<Translation> {
        let mut n_strokes = 1;
        let n_translations = self
            .translations
            .iter()
            .rev()
            .take_while(|t| {
                n_strokes += t.strokes.len();
                n_strokes <= max_len
            })
            .count();
        let candidates = &self.translations[self.translations.len() - n_translations..];

        (0..=candidates.len()).find_map(|i| {
            let replaced = &candidates[i..];
            let mut strokes = replaced
                .iter()
                .flat_map(|t| t.strokes.iter().copied())
                .collect::<Vec<_>>();
            strokes.push(stroke);
            if strokes.len() < min_len {
                return None;
            }
            let output = lookup.with_suffix(&strokes, suffixes, max_len)?;
            let mut t = lookup.translation(strokes, Some(output));
            t.replaced = replaced.to_vec();
            Some(t)
        })
    }

    /// Drops the oldest translations beyond what undo or a longest match can reach.
    fn restrict_size(&mut self, max_len: usize) {
        let n = max_len.max(self.undo_levels);
        let mut n_strokes = 0;
        let keep = self
            .translations
            .iter()
            .rev()
            .take_while(|t| {
                let take = n_strokes < n;
                n_strokes += t.strokes.len();
                take
            })
            .count();
        self.translations.drain(..self.translations.len() - keep);
    }
}

/// [`Dictionaries`] looked up with the notation of a [`StenoSystem`].
struct Lookup<'a> {
    /// System that renders strokes.
    system: &'a dyn StenoSystem,
    /// Dictionaries to look up.
    dicts: &'a Dictionaries,
}

impl Lookup<'_> {
    /// Renders [`Stroke`]s as an [`Outline`].
    fn outline(&self, strokes: &[Stroke]) -> Outline {
        let kbd = self.system.keyboard();
        Outline(
            strokes
                .iter()
                .map(|&s| kbd.canoncial_from_stroke(s))
                .collect(),
        )
    }

    /// Creates a [`Translation`] of [`Stroke`]s with an [`Output`].
    fn translation(&self, strokes: Vec<Stroke>, output: Option<Output>) -> Translation {
        Translation {
            outline: self.outline(&strokes),
            strokes,
            output,
            replaced: Vec::new(),
            formatting: Vec::new(),
        }
    }

    /// Looks up [`Stroke`]s of at most `max_len`.
    fn get(&self, strokes: &[Stroke], max_len: usize) -> Option<Output> {
        if strokes.len() > max_len {
            return None;
        }
        self.dicts.get(&self.outline(strokes)).cloned()
    }

    /// Looks up [`Stroke`]s, or with suffixes, the strokes with a suffix folded off the last one.
    ///
    /// The output of the suffix follows the main output after a space, as in Plover.
    fn with_suffix(
        &self,
        strokes: &[Stroke],
        suffixes: &[(Stroke, Output)],
        max_len: usize,
    ) -> Option<Output> {
        if suffixes.is_empty() {
            return self.get(strokes, max_len);
        }
        let (&last, init) = strokes.split_last()?;
        suffixes
            .iter()
            .find_map(|(suffix, Output::String(suffix_output))| {
                let mut main = init.to_vec();
                main.push(last.without(*suffix));
                let Output::String(main_output) = self.get(&main, max_len)?;
                Some(Output::String(format!("{main_output} {suffix_output}")))
            })
    }

    /// Finds the suffix keys in a [`Stroke`] that the dictionaries translate alone.
    fn involved_suffixes(&self, stroke: Stroke) -> Vec<(Stroke, Output)> {
        self.system
            .suffix_keys()
            .iter()
            .filter(|&&suffix| stroke.contains(suffix))
            .filter_map(|&suffix| Some((suffix, self.get(&[suffix], usize::MAX)?)))
            .collect()
    }
}
