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
    /// Whether a retrospective macro made the translation, which the next one leaves alone.
    is_retrospective_command: bool,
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
    pub fn split_for_format(&mut self, n_done: usize) -> (&mut [Translation], &mut [Translation]) {
        let at = self.translations.len() - n_done;
        let (prev, done) = self.translations.split_at_mut(at);
        let prev = match (prev.is_empty(), &mut self.tail) {
            (true, Some(tail)) => std::slice::from_mut(tail),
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
        let lookup = Lookup {
            system,
            dicts,
            max_len: dicts.longest_outline(),
        };
        let mut pending = Pending::default();
        self.translate_stroke(&lookup, stroke, &mut pending);
        let done = self.translations[self.translations.len() - pending.n_done..].to_vec();
        self.restrict_size(lookup.max_len);
        Diff {
            undone: pending.undone,
            done,
        }
    }

    /// Translates a [`Stroke`], or runs the macro that it maps to.
    fn translate_stroke(&mut self, lookup: &Lookup, stroke: Stroke, pending: &mut Pending) {
        let output = lookup.with_prefix(&self.translations, &[stroke], &[]);
        if let Some(m) = Macro::of(output.as_ref(), stroke, lookup.system) {
            self.run_macro(lookup, m, stroke, pending);
            return;
        }
        let t = self
            .longest_match(lookup, 2, stroke, &[])
            .or_else(|| output.map(|output| lookup.translation(vec![stroke], Some(output))))
            .or_else(|| {
                let suffixes = lookup.involved_suffixes(stroke);
                if suffixes.is_empty() {
                    return None;
                }
                self.longest_match(lookup, 1, stroke, &suffixes)
            })
            .unwrap_or_else(|| lookup.translation(vec![stroke], None));
        self.translate_translation(t, pending);
    }

    /// Adds a [`Translation`] in place of the ones it replaced.
    fn translate_translation(&mut self, t: Translation, pending: &mut Pending) {
        self.take_back(&t.replaced, pending);
        self.push(vec![t], pending);
    }

    /// Takes back a [`Translation`] and restores the ones it replaced.
    fn untranslate_translation(&mut self, t: Translation, pending: &mut Pending) {
        let replaced = t.replaced.clone();
        self.take_back(&[t], pending);
        self.push(replaced, pending);
    }

    /// Pops the given [`Translation`]s off the end of the recent ones, cancelling ones added by the
    /// same stroke.
    fn take_back(&mut self, ts: &[Translation], pending: &mut Pending) {
        for expected in ts.iter().rev() {
            let t = self
                .translations
                .pop()
                .expect("translations to take back exist");
            debug_assert_eq!(&t, expected);
            if pending.n_done > 0 {
                pending.n_done -= 1;
            } else {
                pending.undone.insert(0, t);
            }
        }
    }

    /// Appends translations.
    fn push(&mut self, ts: Vec<Translation>, pending: &mut Pending) {
        pending.n_done += ts.len();
        self.translations.extend(ts);
    }

    /// Runs one of Plover's builtin macros.
    ///
    /// Plover deletes the previous word with a key combination when there is nothing to undo.
    /// Undo takes back nothing instead.
    fn run_macro(&mut self, lookup: &Lookup, m: Macro, stroke: Stroke, pending: &mut Pending) {
        match m {
            Macro::Undo => {
                while let Some(t) = self.translations.last().cloned() {
                    let has_undo = t.has_undo();
                    self.untranslate_translation(t, pending);
                    if has_undo {
                        break;
                    }
                }
            }
            Macro::RepeatLastStroke => {
                let last = self.translations.last().and_then(|t| t.strokes.last());
                if let Some(&last) = last {
                    self.translate_stroke(lookup, last, pending);
                }
            }
            Macro::ToggleAsterisk => {
                let Some(asterisk) = lookup.asterisk() else {
                    return;
                };
                let Some(t) = self.translations.last().cloned() else {
                    return;
                };
                let last = *t.strokes.last().expect("translations have strokes");
                self.untranslate_translation(t, pending);
                let toggled = Stroke::new(last.mask ^ asterisk.mask);
                self.translate_stroke(lookup, toggled, pending);
            }
            Macro::DeleteSpace => {
                let n = self.translations.len();
                if n < 2 || self.translations[n - 1].is_retrospective_command {
                    return;
                }
                let replaced = self.translations[n - 2..].to_vec();
                let texts = replaced
                    .iter()
                    .filter_map(|t| t.output.as_ref())
                    .map(|Output::String(s)| s.as_str())
                    .collect::<Vec<_>>();
                if texts.len() > 1 {
                    let output = Output::String(texts.join("{^~|^}"));
                    let mut t = lookup.translation(vec![stroke], Some(output));
                    t.replaced = replaced;
                    t.is_retrospective_command = true;
                    self.translate_translation(t, pending);
                }
            }
            Macro::InsertSpace => {
                let Some(last) = self.translations.last() else {
                    return;
                };
                if last.is_retrospective_command || last.replaced.is_empty() {
                    return;
                }
                let lookup_stroke = *last.strokes.last().expect("translations have strokes");
                let mut texts = last
                    .replaced
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>();
                texts.push(match lookup.with_suffix_fallback(lookup_stroke) {
                    Some(Output::String(s)) => s,
                    None => lookup.outline(&[lookup_stroke]).to_string(),
                });
                let mut t = lookup.translation(vec![stroke], Some(Output::String(texts.join(" "))));
                t.replaced = vec![last.clone()];
                t.is_retrospective_command = true;
                self.translate_translation(t, pending);
            }
            Macro::Unknown(name) => log::warn!("skipping unknown macro {name:?}"),
        }
    }

    /// Finds the longest outline of at least a minimum number of strokes that ends with a
    /// [`Stroke`] and replaces recent translations.
    ///
    /// Given suffix keys, the stroke must contain one of them, which is looked up separately.
    fn longest_match(
        &self,
        lookup: &Lookup,
        min_len: usize,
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
                n_strokes <= lookup.max_len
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
            let output = lookup.with_prefix(&candidates[..i], &strokes, suffixes)?;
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

/// Translations that one stroke took back and added, as Plover's translator counts them.
#[derive(Default)]
struct Pending {
    /// Translations taken back that were there before the stroke, oldest first.
    undone: Vec<Translation>,
    /// Number of translations at the end added by the stroke.
    n_done: usize,
}

/// Macro of Plover that a dictionary output, or the undo stroke, runs.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Macro {
    /// `=undo`: takes back the last translation.
    Undo,
    /// `=repeat_last_stroke`: strokes the last stroke again.
    RepeatLastStroke,
    /// `=retro_toggle_asterisk`: strokes the last stroke again with `*` toggled.
    ToggleAsterisk,
    /// `=retro_delete_space`: joins the last two translations.
    DeleteSpace,
    /// `=retro_insert_space`: splits the last translation into the strokes it replaced.
    InsertSpace,
    /// A macro that qlover does not have.
    Unknown(String),
}

impl Macro {
    /// Returns the macro that a dictionary output runs, as `=name` or `=name:arguments`, or the
    /// undo of an unmapped undo stroke.
    fn of(output: Option<&Output>, stroke: Stroke, system: &dyn StenoSystem) -> Option<Self> {
        let Some(Output::String(s)) = output else {
            return (system.undo_stroke() == Some(stroke)).then_some(Self::Undo);
        };
        let rest = s.strip_prefix('=')?;
        let name_len = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let (name, after) = rest.split_at(name_len);
        if name.is_empty() || !(after.is_empty() || after.starts_with(':')) {
            return None;
        }
        Some(match name {
            "undo" => Self::Undo,
            "repeat_last_stroke" => Self::RepeatLastStroke,
            "retro_toggle_asterisk" | "retrospective_toggle_asterisk" => Self::ToggleAsterisk,
            "retro_delete_space" | "retrospective_delete_space" => Self::DeleteSpace,
            "retro_insert_space" | "retrospective_insert_space" => Self::InsertSpace,
            name => Self::Unknown(name.to_owned()),
        })
    }
}

/// [`Dictionaries`] looked up with the notation of a [`StenoSystem`].
struct Lookup<'a> {
    /// System that renders strokes.
    system: &'a dyn StenoSystem,
    /// Dictionaries to look up.
    dicts: &'a Dictionaries,
    /// Number of strokes of the longest outline.
    max_len: usize,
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
            is_retrospective_command: false,
            formatting: Vec::new(),
        }
    }

    /// Returns the stroke of the `*` key, or `None` if the system has none.
    fn asterisk(&self) -> Option<Stroke> {
        self.system.keyboard().parse_stroke("*")
    }

    /// Looks up [`Stroke`]s of at most the longest outline.
    fn get(&self, strokes: &[Stroke]) -> Option<Output> {
        if strokes.len() > self.max_len {
            return None;
        }
        self.dicts.get(&self.outline(strokes)).cloned()
    }

    /// Looks up [`Stroke`]s like [`Lookup::with_suffix`], first as the rest of a prefix outline
    /// when the previous translation finished its word.
    ///
    /// A prefix outline starts with an empty stroke, written with a leading `/` as in `/S`.
    fn with_prefix(
        &self,
        previous: &[Translation],
        strokes: &[Stroke],
        suffixes: &[(Stroke, Output)],
    ) -> Option<Output> {
        let word_is_finished = previous
            .last()
            .and_then(|t| t.formatting.last())
            .is_none_or(|a| a.word_is_finished);
        if strokes.len() < self.max_len && word_is_finished {
            let mut prefixed = vec![Stroke::new(0)];
            prefixed.extend_from_slice(strokes);
            if let Some(output) = self.with_suffix(&prefixed, suffixes) {
                return Some(output);
            }
        }
        self.with_suffix(strokes, suffixes)
    }

    /// Looks up a [`Stroke`] alone, or else with a suffix key folded off it.
    fn with_suffix_fallback(&self, stroke: Stroke) -> Option<Output> {
        self.get(&[stroke])
            .or_else(|| self.with_suffix(&[stroke], &self.involved_suffixes(stroke)))
    }

    /// Looks up [`Stroke`]s, or given suffix keys, the strokes with one folded off the last stroke.
    ///
    /// The output of the suffix follows the main output after a space, as in Plover.
    fn with_suffix(&self, strokes: &[Stroke], suffixes: &[(Stroke, Output)]) -> Option<Output> {
        if suffixes.is_empty() {
            return self.get(strokes);
        }
        let (&last, init) = strokes.split_last()?;
        suffixes
            .iter()
            .find_map(|(suffix, Output::String(suffix_output))| {
                let mut main = init.to_vec();
                main.push(last.without(*suffix));
                let Output::String(main_output) = self.get(&main)?;
                Some(Output::String(format!("{main_output} {suffix_output}")))
            })
    }

    /// Finds the suffix keys in a [`Stroke`] that the dictionaries translate alone.
    fn involved_suffixes(&self, stroke: Stroke) -> Vec<(Stroke, Output)> {
        self.system
            .suffix_keys()
            .iter()
            .filter(|&&suffix| stroke.contains(suffix))
            .filter_map(|&suffix| Some((suffix, self.dicts.get(&self.outline(&[suffix]))?.clone())))
            .collect()
    }
}
