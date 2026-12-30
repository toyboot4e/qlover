//! Converts strokes into translations with the longest dictionary match.
//!
//! [`crate::formatting::Formatter`] turns the translations into text.

#[cfg(test)]
mod test;

use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::{fmt, mem};

use serde_json::Value;

use crate::{
    dictionary::{Dictionary, Outline, Output},
    formatting::Printed,
    keys::Stroke,
    program::StrokeRequest,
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
    /// Whether a macro made the translation from the last ones, which such macros leave alone.
    rewrites: bool,
    /// State of the program of the system that made the translation, or `None` for others.
    state: Option<Value>,
    /// What formatting did, or `None` before it.
    pub printed: Option<Printed>,
}

impl Translation {
    /// Returns whether undoing the translation changes the text, so that an undo stops there.
    pub fn has_undo(&self) -> bool {
        !self.replaced.is_empty() || self.printed.is_none_or(|p| p.visible)
    }

    /// Returns the last stroke.
    fn last_stroke(&self) -> Stroke {
        *self.strokes.last().expect("translations have strokes")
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

/// Recent translations, with what changed since a [`Diff`] was last taken.
#[derive(Debug, Clone, Default)]
struct History {
    /// Translations, oldest first.
    translations: Vec<Translation>,
    /// Translations taken off that were there at the last [`Diff`], newest first.
    undone: Vec<Translation>,
    /// Number of translations that have stayed since the last [`Diff`].
    untouched: usize,
}

impl History {
    /// Takes off the last translation.
    fn pop(&mut self) -> Option<Translation> {
        let last = self.translations.pop()?;
        if self.translations.len() < self.untouched {
            self.untouched = self.translations.len();
            self.undone.push(last.clone());
        }
        Some(last)
    }

    /// Takes off the last translation and restores those that it replaced.
    fn undo(&mut self) -> Option<Translation> {
        let last = self.pop()?;
        self.translations.extend(last.replaced.iter().cloned());
        Some(last)
    }

    /// Adds a translation in place of the last ones.
    fn replace_last(&mut self, count: usize, mut new: Translation) {
        new.replaced = (0..count).filter_map(|_| self.pop()).collect();
        new.replaced.reverse();
        self.translations.push(new);
    }

    /// Returns what changed since the last time, and forgets the translations before the last ones
    /// that have a number of strokes together.
    fn take_diff(&mut self, n_strokes: usize) -> Diff {
        let mut undone = mem::take(&mut self.undone);
        undone.reverse();
        let done = self.translations[self.untouched..].to_vec();

        let mut reached = 0;
        let kept = self.translations.iter().rposition(|t| {
            reached += t.strokes.len();
            reached >= n_strokes
        });
        let forgotten = kept.unwrap_or(0).min(self.untouched);
        self.translations.drain(..forgotten);
        self.untouched = self.translations.len();
        Diff { undone, done }
    }
}

/// Translates strokes into [`Translation`]s, keeping the recent ones so that a longer outline
/// or an undo can replace them.
#[derive(Debug, Clone)]
pub struct Translator {
    /// Recent translations.
    history: History,
    /// Number of strokes kept for undo, at least.
    pub undo_levels: usize,
    /// Mode that the program of the system last set, or `null`, which undo leaves alone.
    pub mode: Value,
    /// Tells the outputs of the program to translate to, or `None` for all.
    pub accepts: Option<fn(&Output) -> bool>,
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
            history: History::default(),
            undo_levels: UNDO_LEVELS,
            mode: Value::Null,
            accepts: None,
        }
    }

    /// Takes the translations out, leaving a translator with none that has the same settings and
    /// mode.
    pub fn take(&mut self) -> Self {
        Self {
            history: mem::take(&mut self.history),
            undo_levels: self.undo_levels,
            mode: self.mode.clone(),
            accepts: self.accepts,
        }
    }

    /// Returns the recent translations, oldest first.
    pub fn translations(&self) -> &[Translation] {
        &self.history.translations
    }

    /// Returns the recent translations, oldest first, for formatting the new ones.
    pub fn translations_mut(&mut self) -> &mut [Translation] {
        &mut self.history.translations
    }

    /// Forgets the recent translations, so that new strokes cannot replace them.
    pub fn clear(&mut self) {
        self.history = History::default();
    }

    /// Translates a [`Stroke`] of a [`StenoSystem`] with a [`Dictionary`].
    ///
    /// The longest outline that ends with the stroke wins, replacing recent translations. If
    /// there is none, it is looked up again with a suffix key folded off the stroke, and then left
    /// to the program of the system. The undo stroke takes back the last translation unless a
    /// dictionary maps it. A stroke that nothing translates becomes an untranslated
    /// [`Translation`].
    pub fn translate(
        &mut self,
        stroke: Stroke,
        system: &dyn StenoSystem,
        dicts: &dyn Dictionary,
    ) -> Diff {
        let lookup = Lookup {
            system,
            dicts,
            max_len: dicts.longest_outline(),
        };
        self.enter(&lookup, stroke);
        self.history.take_diff(self.undo_levels.max(lookup.max_len))
    }

    /// Translates a [`Stroke`], or runs the macro that it maps to.
    fn enter(&mut self, lookup: &Lookup, stroke: Stroke) {
        let past = self.translations();
        let alone = lookup
            .sustained(past.last(), stroke)
            .or_else(|| lookup.ending(past, 0, stroke, &[]));
        if let Some(m) = Macro::of(alone.as_ref(), stroke, lookup.system) {
            self.run_macro(lookup, m, stroke);
            return;
        }

        let reach = lookup.reach(past);
        // As in Plover, a word starts at the first translation in reach, whatever comes before.
        let past = &past[past.len() - reach..];
        let longest = |shortest: usize, suffixes: &[Suffix]| {
            (shortest..=reach)
                .rev()
                .find_map(|n| Some((n, lookup.ending(past, n, stroke, suffixes)?)))
        };
        let found = longest(1, &[])
            .or_else(|| alone.map(|output| (0, output)))
            .or_else(|| {
                let suffixes = lookup.suffixes(stroke);
                (!suffixes.is_empty()).then(|| longest(0, &suffixes))?
            });
        if found.is_none() && self.run_program(lookup, stroke) {
            return;
        }
        let past = self.translations();
        let (n, output) = found.map_or((0, None), |(n, output)| (n, Some(output)));
        let strokes = strokes_of(&past[past.len() - n..], stroke);
        let translation = lookup.translation(strokes, output);
        self.history.replace_last(n, translation);
    }

    /// Translates a [`Stroke`] with the program of the system, and returns whether it did.
    fn run_program(&mut self, lookup: &Lookup, stroke: Stroke) -> bool {
        let Some(program) = lookup.system.program() else {
            return false;
        };
        let past = self.translations();
        let mut states = past.iter().rev().filter_map(|t| t.state.as_ref());
        let request = StrokeRequest {
            stroke: lookup.system.keyboard().canoncial_from_stroke(stroke),
            state: states.next().cloned().unwrap_or_default(),
            continues: past.last().is_some_and(|t| t.state.is_some()),
            undoable: past.iter().any(Translation::has_undo),
            mode: self.mode.clone(),
        };
        let Some(reply) = program.translate(&request) else {
            return false;
        };
        let output = reply.output.map(Output::String);
        if let Some(accepts) = self.accepts
            && !output.as_ref().is_some_and(accepts)
        {
            return false;
        }
        if let Some(mode) = reply.mode {
            self.mode = mode;
        }
        match Macro::of(output.as_ref(), stroke, lookup.system) {
            // The program may answer the stroke that these make in the same way, without end.
            Some(m @ (Macro::RepeatLastStroke | Macro::ToggleAsterisk)) => {
                log::warn!("skipping {m:?} of the program of the system");
            }
            Some(m) if output.is_some() => self.run_macro(lookup, m, stroke),
            _ if output.is_some() => {
                let mut translation = lookup.translation(vec![stroke], output);
                translation.state = Some(reply.state);
                self.history.replace_last(0, translation);
            }
            _ => {}
        }
        true
    }

    /// Runs a [`Macro`] that a [`Stroke`] maps to.
    fn run_macro(&mut self, lookup: &Lookup, m: Macro, stroke: Stroke) {
        let past = self.translations();
        match m {
            Macro::Undo => while self.history.undo().is_some_and(|t| !t.has_undo()) {},
            Macro::RepeatLastStroke => {
                let last = past.last().map(Translation::last_stroke);
                // A sustained entry can make the last stroke repeat itself, without end.
                if let Some(last) = last.filter(|&last| last != stroke) {
                    self.enter(lookup, last);
                }
            }
            Macro::ToggleAsterisk => {
                let Some(asterisk) = lookup.asterisk() else {
                    return;
                };
                if let Some(last) = self.history.undo() {
                    let toggled = last.last_stroke() ^ asterisk;
                    self.enter(lookup, toggled);
                }
            }
            Macro::DeleteSpace => {
                if let [.., first, second] = past
                    && let Some(Output::String(first)) = &first.output
                    && let Some(Output::String(text)) = &second.output
                    && !second.rewrites
                {
                    let joined = format!("{first}{{^~|^}}{text}");
                    self.rewrite_last(2, lookup, stroke, joined);
                }
            }
            Macro::InsertSpace => {
                if let Some(last) = past.last()
                    && !last.rewrites
                    && !last.replaced.is_empty()
                {
                    let mut texts = last
                        .replaced
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>();
                    texts.push(lookup.text_of(last.last_stroke()));
                    self.rewrite_last(1, lookup, stroke, texts.join(" "));
                }
            }
            Macro::RepeatLastTranslation(count) => {
                let last = &past[past.len().saturating_sub(count)..];
                let repeated = last
                    .iter()
                    .map(|t| lookup.translation(t.strokes.clone(), t.output.clone()))
                    .collect::<Vec<_>>();
                for t in repeated {
                    self.history.replace_last(0, t);
                }
            }
            Macro::Unknown(name) => log::warn!("skipping unknown macro {name:?}"),
        }
    }

    /// Replaces the last translations with one text for the [`Stroke`] of a macro.
    fn rewrite_last(&mut self, count: usize, lookup: &Lookup, stroke: Stroke, text: String) {
        let mut rewritten = lookup.translation(vec![stroke], Some(Output::String(text)));
        rewritten.rewrites = true;
        self.history.replace_last(count, rewritten);
    }
}

/// Returns the strokes of [`Translation`]s and one more.
fn strokes_of(translations: &[Translation], last: Stroke) -> Vec<Stroke> {
    let strokes = translations.iter().flat_map(|t| &t.strokes).copied();
    strokes.chain([last]).collect()
}

/// Macro of Plover, or of its plugin `plover-last-translation`, that a dictionary output or the
/// undo stroke runs.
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
    /// `=repeat_last_translation:<count>`: repeats the last translations, one by default.
    RepeatLastTranslation(usize),
    /// A macro that qlover does not have.
    Unknown(String),
}

impl Macro {
    /// Returns the macro that a dictionary output runs, or the undo of an unmapped undo stroke.
    fn of(output: Option<&Output>, stroke: Stroke, system: &dyn StenoSystem) -> Option<Self> {
        match output {
            Some(Output::String(text)) => Self::parse(text),
            None => (system.undo_stroke() == Some(stroke)).then_some(Self::Undo),
        }
    }

    /// Parses the macro of a text, as `=name` or `=name:arguments` or by an old alias such as
    /// `{*}`.
    fn parse(text: &str) -> Option<Self> {
        match text {
            "{*}" => return Some(Self::ToggleAsterisk),
            "{*!}" => return Some(Self::DeleteSpace),
            "{*?}" => return Some(Self::InsertSpace),
            "{*+}" => return Some(Self::RepeatLastStroke),
            _ => {}
        }
        let rest = text.strip_prefix('=')?;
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
            "repeat_last_translation" => {
                let count = after
                    .trim_start_matches(':')
                    .split(',')
                    .next()
                    .and_then(|n| n.trim().parse().ok());
                Self::RepeatLastTranslation(count.filter(|&n| n > 0).unwrap_or(1))
            }
            name => Self::Unknown(name.to_owned()),
        })
    }
}

/// Suffix key in a stroke, with the text of the key alone.
type Suffix = (Stroke, String);

/// [`Dictionary`] looked up with the keys of a [`StenoSystem`].
struct Lookup<'a> {
    /// System that renders strokes.
    system: &'a dyn StenoSystem,
    /// Dictionaries to look up.
    dicts: &'a dyn Dictionary,
    /// Number of strokes of the longest outline.
    max_len: usize,
}

impl Lookup<'_> {
    /// Renders [`Stroke`]s as an [`Outline`].
    fn outline(&self, strokes: &[Stroke]) -> Outline {
        Outline::from_strokes(strokes, self.system.keyboard())
    }

    /// Creates a [`Translation`] of [`Stroke`]s with an [`Output`].
    fn translation(&self, strokes: Vec<Stroke>, output: Option<Output>) -> Translation {
        Translation {
            outline: self.outline(&strokes),
            strokes,
            output,
            replaced: Vec::new(),
            rewrites: false,
            state: None,
            printed: None,
        }
    }

    /// Returns the stroke of the `*` key, or `None` if the system has none.
    fn asterisk(&self) -> Option<Stroke> {
        self.system.keyboard().parse_stroke("*")
    }

    /// Returns how many of the last [`Translation`]s the longest outline can replace.
    fn reach(&self, past: &[Translation]) -> usize {
        let mut free = self.max_len.saturating_sub(1);
        let fits = |t: &&Translation| {
            let left = free.checked_sub(t.strokes.len());
            free = left.unwrap_or(0);
            left.is_some()
        };
        past.iter().rev().take_while(fits).count()
    }

    /// Looks up a [`Stroke`] among the entries that the last [`Translation`] sustains, as
    /// [`Dictionary::get_sustained`] does.
    fn sustained(&self, last: Option<&Translation>, stroke: Stroke) -> Option<Output> {
        let last = last?;
        let output = last.output.as_ref()?;
        self.dicts
            .get_sustained(stroke, &last.strokes, output, self.system.keyboard())
    }

    /// Looks up [`Stroke`]s of at most the longest outline, with the
    /// [`AffixKeys`](crate::systems::AffixKeys) of a single one.
    fn get(&self, strokes: &[Stroke]) -> Option<Output> {
        if strokes.len() > self.max_len {
            return None;
        }
        match strokes {
            &[stroke] if !self.system.affix_keys().is_empty() => self.with_affixes(stroke),
            _ => self.entry(strokes),
        }
    }

    /// Looks up [`Stroke`]s in the dictionaries alone.
    fn entry(&self, strokes: &[Stroke]) -> Option<Output> {
        self.dicts.get(strokes, self.system.keyboard())
    }

    /// Looks up a [`Stroke`], or else the rest of it without the affix keys, and wraps that in
    /// their texts.
    ///
    /// Macros take no affixes.
    fn with_affixes(&self, stroke: Stroke) -> Option<Output> {
        /// Returns the chord of a stroke among those with a text.
        fn chord(stroke: Stroke, texts: &[(Stroke, String)]) -> Stroke {
            let keys = texts
                .iter()
                .fold(Stroke::EMPTY, |keys, &(chord, _)| keys | chord);
            stroke & keys
        }
        /// Returns the text of a chord, which only the empty one may lack.
        fn text(chord: Stroke, texts: &[(Stroke, String)]) -> Option<&str> {
            let found = texts.iter().find(|(c, _)| *c == chord);
            found
                .map(|(_, text)| text.as_str())
                .or(chord.is_empty().then_some(""))
        }
        let affixes = self.system.affix_keys();
        let prefix = chord(stroke, &affixes.prefixes);
        let suffix = chord(stroke, &affixes.suffixes);
        let rest = stroke.without(prefix).without(suffix);
        if rest != stroke
            && let Some(output) = self.entry(&[stroke])
        {
            return Some(output);
        }
        let output = if rest.is_empty() && !suffix.is_empty() {
            Output::String(String::new())
        } else {
            self.entry(&[rest])?
        };
        if Macro::of(Some(&output), stroke, self.system).is_some() {
            return (rest == stroke).then_some(output);
        }
        let Output::String(main) = output;
        let prefix = text(prefix, &affixes.prefixes)?;
        let suffix = text(suffix, &affixes.suffixes)?;
        Some(Output::String(format!("{prefix}{main}{suffix}")))
    }

    /// Looks up the outline of the last [`Translation`]s and a [`Stroke`], with one of the suffix
    /// keys folded off the stroke if any are given.
    ///
    /// An outline that starts with an empty stroke, written with a leading `/` as in `/S`, comes
    /// first where a word starts.
    fn ending(
        &self,
        past: &[Translation],
        count: usize,
        stroke: Stroke,
        suffixes: &[Suffix],
    ) -> Option<Output> {
        let (before, replaced) = past.split_at(past.len() - count);
        let starts_word = before
            .last()
            .and_then(|t| t.printed)
            .is_none_or(|p| p.word_is_finished);
        let strokes = strokes_of(replaced, stroke);
        let prefixed = starts_word.then(|| [&[Stroke::EMPTY], &strokes[..]].concat());
        prefixed
            .into_iter()
            .chain([strokes])
            .find_map(|strokes| self.folded(strokes, suffixes))
    }

    /// Looks up [`Stroke`]s, or if suffix keys are given, those with one folded off the last.
    fn folded(&self, mut strokes: Vec<Stroke>, suffixes: &[Suffix]) -> Option<Output> {
        if suffixes.is_empty() {
            return self.get(&strokes);
        }
        let whole = strokes.pop()?;
        suffixes.iter().find_map(|(key, suffix)| {
            strokes.push(whole.without(*key));
            let main = self.get(&strokes);
            strokes.pop();
            main.map(|Output::String(main)| Output::String(format!("{main} {suffix}")))
        })
    }

    /// Returns the suffix keys in a [`Stroke`] that the dictionaries translate alone.
    fn suffixes(&self, stroke: Stroke) -> Vec<Suffix> {
        let held = self.system.suffix_keys().iter().copied();
        held.filter(|&key| stroke.contains(key))
            .filter_map(|key| self.get(&[key]).map(|Output::String(text)| (key, text)))
            .collect()
    }

    /// Returns the text of a [`Stroke`] alone, or its notation if nothing translates it.
    fn text_of(&self, stroke: Stroke) -> String {
        let alone = self.get(&[stroke]);
        let found = alone.or_else(|| self.folded(vec![stroke], &self.suffixes(stroke)));
        match found {
            Some(Output::String(text)) => text,
            None => self.outline(&[stroke]).to_string(),
        }
    }
}
