//! Typed text, and the edits that made it.

use regex::Regex;

use crate::model::formatting::words::{WordCase, char_len, last_chars};

/// Case of all text while a mode lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextCase {
    /// Uppercase.
    Upper,
    /// Lowercase.
    Lower,
    /// Each word capitalized.
    Title,
}

/// What goes between text and the text after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Joint {
    /// A space.
    Space,
    /// Nothing.
    Attach,
    /// Nothing if the text after it is glued too, or else a space.
    Glue,
}

/// Word that a suffix would join, in its case in the dictionary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Root {
    /// Letters of the word so far.
    pub(super) word: String,
    /// Whether a suffix may change the spelling of the word.
    pub(super) respell: bool,
}

/// How the next text is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pen {
    /// What goes before the next text.
    pub(super) joint: Joint,
    /// Case of the next word.
    pub(super) next_case: Option<WordCase>,
    /// Case of all text.
    pub(super) mode: Option<TextCase>,
    /// Text written for a space.
    pub(super) space: String,
    /// Space shown after the last text when spaces go after words.
    pub(super) trail: String,
    /// Word that the next text may continue, or `None` if there is none.
    pub(super) root: Option<Root>,
    /// Whether text attached to the last word is uppercased as that was.
    pub(super) shouting: bool,
    /// Whether the last word is finished.
    pub(super) finished: bool,
}

impl Pen {
    /// Returns the pen for a new word, which keeps only the modes.
    pub(super) fn new_word(&self) -> Self {
        Self {
            joint: Joint::Space,
            next_case: None,
            mode: self.mode,
            space: self.space.clone(),
            trail: self.trail.clone(),
            root: None,
            shouting: false,
            finished: true,
        }
    }

    /// Attaches the next text.
    pub(super) fn attach_next(&mut self) {
        self.joint = Joint::Attach;
        self.finished = false;
    }
}

/// Edit at the end of the [`Paper`], which can be taken back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Edit {
    /// Text that the edit erases.
    pub(super) erased: String,
    /// Space before the text.
    pub(super) space: String,
    /// Text that the edit writes.
    pub(super) text: String,
}

impl Edit {
    /// Returns whether the edit changes more than a space.
    pub(super) fn is_visible(&self) -> bool {
        !(self.text.is_empty() && self.erased.is_empty())
    }

    /// Returns the number of characters that the edit writes.
    pub(super) fn written_len(&self) -> usize {
        char_len(&self.space) + char_len(&self.text)
    }
}

/// Text that depends on the text after it.
#[derive(Debug, Clone)]
pub(super) struct Choice {
    /// Pattern of the text after it, or `None` for an invalid one, which matches nothing.
    pub(super) pattern: Option<Regex>,
    /// Text and [`Pen`] if the pattern matches.
    pub(super) matching: (String, Pen),
    /// Text and [`Pen`] otherwise.
    pub(super) otherwise: (String, Pen),
}

impl PartialEq for Choice {
    fn eq(&self, other: &Self) -> bool {
        let pattern = |c: &Self| c.pattern.as_ref().map(|p| p.as_str().to_owned());
        pattern(self) == pattern(other)
            && self.matching == other.matching
            && self.otherwise == other.otherwise
    }
}

/// Step of formatting.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Step {
    /// Changes the text.
    Write(Edit),
    /// Writes one of the texts of a [`Choice`].
    Choose(Edit, Box<Choice>),
    /// Presses a key combination.
    Press(String),
    /// Runs a command of the engine.
    Run(String),
    /// Changes only the [`Pen`].
    Turn,
}

/// [`Step`] with the [`Pen`] after it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Mark {
    /// What was done.
    pub(super) step: Step,
    /// Pen after the step.
    pub(super) pen: Pen,
}

impl Mark {
    /// Returns the [`Edit`] of the step, or `None` if it leaves the text alone.
    pub(super) fn edit(&self) -> Option<&Edit> {
        match &self.step {
            Step::Write(edit) | Step::Choose(edit, _) => Some(edit),
            Step::Press(_) | Step::Run(_) | Step::Turn => None,
        }
    }

    /// Picks the text of a [`Choice`] for the text after it.
    pub(super) fn choose(&mut self, following: &str) {
        if let Step::Choose(edit, choice) = &mut self.step {
            let matches = choice
                .pattern
                .as_ref()
                .is_some_and(|p| p.is_match(following));
            let (text, pen) = if matches {
                &choice.matching
            } else {
                &choice.otherwise
            };
            edit.text.clone_from(text);
            self.pen.clone_from(pen);
        }
    }
}

/// End of the typed text.
#[derive(Debug, Clone, Default)]
pub(super) struct Paper {
    /// Text.
    pub(super) text: String,
    /// Whether the start of the text was forgotten.
    pub(super) trimmed: bool,
}

impl Paper {
    /// Applies an [`Edit`].
    pub(super) fn apply(&mut self, edit: &Edit) {
        let erased = last_chars(&self.text, char_len(&edit.erased)).len();
        self.text.truncate(self.text.len() - erased);
        self.text.push_str(&edit.space);
        self.text.push_str(&edit.text);
    }

    /// Takes back the last [`Edit`].
    pub(super) fn revert(&mut self, edit: &Edit) {
        for written in [&edit.text, &edit.space] {
            if let Some(rest) = self.text.strip_suffix(written.as_str()) {
                self.text.truncate(rest.len());
            }
        }
        self.text.push_str(&edit.erased);
    }

    /// Forgets all but the last characters.
    pub(super) fn keep_last(&mut self, n: usize) {
        let kept = last_chars(&self.text, n).len();
        let forgotten = self.text.len() - kept;
        self.trimmed |= forgotten > 0;
        self.text.drain(..forgotten);
    }
}
