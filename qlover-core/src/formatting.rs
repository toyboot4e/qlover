//! Turns translations into edits of the typed text.
//!
//! Each piece of dictionary text, a word or a command in `{…}`, becomes a mark: an edit
//! at the end of the text, with the pen that writes the next one. The [`Formatter`] keeps the
//! text and its marks, so that undo reverts them, and types the difference between the text
//! before a stroke and after it.

#[cfg(test)]
mod test;

mod command;
mod conditional;
mod number;
mod paper;
mod words;

use alloc::{
    borrow::ToOwned,
    boxed::Box,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt;

use crate::{
    dictionary::Output,
    formatting::{
        command::{Command, ModeChange},
        paper::{Choice, Edit, Joint, Mark, Paper, Pen, Root, Step, TextCase},
        words::{WordCase, char_len, has_boundary, last_chars, shared_len, unfinished_word},
    },
    spelling::Spelling,
    translation::Translation,
};

/// Number of marks that a [`Formatter`] keeps beyond those that undo can take back, by default.
const SPARE_MARKS: usize = 128;

/// Number of characters kept beyond those that the kept marks wrote.
const SPARE_CHARS: usize = 1024;

/// Edit for the output backend to send.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OutputCommand {
    /// Deletes this many characters before the cursor.
    Backspace(usize),
    /// Types text.
    Text(String),
    /// Presses the keys that type a text, for an input method to read.
    Type(String),
    /// Presses a key combination, in Plover's notation such as `control(c)`.
    KeyCombo(String),
    /// Does an action by its name, as `{@name}`, which the configuration and the plugin of the
    /// system define.
    Action(String),
    /// Runs a command of the engine.
    Command(String),
}

impl fmt::Display for OutputCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Backspace(n) => write!(f, "⌫{n}"),
            Self::Text(s) | Self::Type(s) => write!(f, "{s:?}"),
            Self::KeyCombo(combo) => write!(f, "{{#{combo}}}"),
            Self::Action(name) => write!(f, "{{@{name}}}"),
            Self::Command(command) => write!(f, "{{PLOVER:{command}}}"),
        }
    }
}

/// What formatting a [`Translation`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Printed {
    /// Number of marks that the [`Formatter`] made.
    marks: usize,
    /// Whether it changed the text.
    pub visible: bool,
    /// Whether it finished its last word, so that the next stroke may start a new one.
    pub word_is_finished: bool,
}

/// Settings of a [`Formatter`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FormatOptions {
    /// Whether spaces go after each word instead of before.
    pub spaces_after: bool,
    /// Whether the first word is capitalized.
    pub start_capitalized: bool,
    /// Whether the first word attaches to the text before it.
    pub start_attached: bool,
}

/// Formats translations into [`OutputCommand`]s.
#[derive(Debug, Clone)]
pub struct Formatter {
    /// Settings, which apply to the output from now on.
    pub options: FormatOptions,
    /// Text written for a space at the start.
    pub space: String,
    /// Number of marks kept beyond those that undo can take back.
    pub spare_marks: usize,
    /// Text typed so far, without the space after the last word.
    paper: Paper,
    /// Marks that made the text, oldest first.
    marks: Vec<Mark>,
    /// Whether the text was last typed with spaces after words.
    typed_spaces_after: bool,
}

impl Default for Formatter {
    fn default() -> Self {
        Self::new()
    }
}

impl Formatter {
    /// Creates a [`Formatter`] with spaces before words.
    pub fn new() -> Self {
        Self {
            options: FormatOptions::default(),
            space: " ".to_owned(),
            spare_marks: SPARE_MARKS,
            paper: Paper::default(),
            marks: Vec::new(),
            typed_spaces_after: false,
        }
    }

    /// Forgets the typed text, so that the next word starts anew.
    pub fn clear(&mut self) {
        self.paper = Paper::default();
        self.marks.clear();
    }

    /// Returns the last words of the typed text with the whitespace after them, oldest first,
    /// where symbols are words apart.
    pub fn last_words(&self, count: usize) -> Vec<String> {
        let words = words::runs(self.words());
        let skipped = words.len().saturating_sub(count);
        words[skipped..].iter().map(ToString::to_string).collect()
    }

    /// Returns the last word of the typed text.
    pub fn last_word(&self) -> Option<&str> {
        words::words(self.words()).pop().map(str::trim_end)
    }

    /// Reverts undone [`Translation`]s, and formats the last ones of those that undo can reach with
    /// the [`Spelling`] of the system.
    ///
    /// # Panics
    ///
    /// Panics if there are fewer translations than new ones.
    pub fn format(
        &mut self,
        undone: &[Translation],
        translations: &mut [Translation],
        n_new: usize,
        spelling: &dyn Spelling,
    ) -> Vec<OutputCommand> {
        let screen = self.screen(self.typed_spaces_after);
        let reverted = self.revert(undone);
        let kept = self.marks.len();
        let open = self.first_open();
        let choices = self.marks[open..].to_vec();
        if !undone.is_empty() {
            self.settle(open, spelling);
        }
        let n_old = translations.len() - n_new;
        for translation in &mut translations[n_old..] {
            translation.printed = Some(self.print(translation, spelling));
        }

        let same = if self.marks[open..kept] == choices {
            let new = &self.marks[kept..];
            reverted.iter().zip(new).take_while(|(a, b)| a == b).count()
        } else {
            0
        };
        let commands = self.type_marks(kept + same, screen);
        let reachable = translations.iter().filter_map(|t| t.printed);
        self.forget(reachable.map(|p| p.marks).sum());
        commands
    }

    /// Returns the typed text without the space before the first word, which is no part of a word
    /// even when a mode replaced it.
    fn words(&self) -> &str {
        let first = self.marks.first().and_then(Mark::edit);
        let Some(first) = first.filter(|_| !self.paper.trimmed) else {
            return &self.paper.text;
        };
        // Later edits may have erased the space, or a part of it.
        let (mut space, mut len) = (char_len(&first.space), first.written_len());
        for edit in self.marks[1..].iter().filter_map(Mark::edit) {
            len = len.saturating_sub(char_len(&edit.erased));
            space = space.min(len);
            len += edit.written_len();
        }
        let mut words = self.paper.text.chars();
        words.by_ref().take(space).for_each(drop);
        words.as_str()
    }

    /// Returns the typed text with the space after the last word, if spaces go there.
    fn screen(&self, spaces_after: bool) -> String {
        let trail = self.marks.last().map_or("", |m| m.pen.trail.as_str());
        self.paper.text.clone() + if spaces_after { trail } else { "" }
    }

    /// Returns the pen for the next text.
    fn pen(&self) -> Pen {
        if let Some(mark) = self.marks.last() {
            return mark.pen.clone();
        }
        let attached = self.options.start_attached || self.options.spaces_after;
        Pen {
            joint: if attached {
                Joint::Attach
            } else {
                Joint::Space
            },
            next_case: self.options.start_capitalized.then_some(WordCase::Capital),
            mode: None,
            space: self.space.clone(),
            trail: String::new(),
            root: None,
            shouting: false,
            finished: !attached,
        }
    }

    /// Takes back the marks of undone [`Translation`]s, and returns them.
    fn revert(&mut self, undone: &[Translation]) -> Vec<Mark> {
        let n = undone.iter().filter_map(|t| t.printed).map(|p| p.marks);
        let start = self.marks.len().saturating_sub(n.sum());
        self.lift(start)
    }

    /// Takes the marks from an index on off the paper.
    fn lift(&mut self, start: usize) -> Vec<Mark> {
        let lifted = self.marks.split_off(start);
        for edit in lifted.iter().rev().filter_map(Mark::edit) {
            self.paper.revert(edit);
        }
        lifted
    }

    /// Puts a mark on the paper.
    fn put(&mut self, mark: Mark) {
        if let Some(edit) = mark.edit() {
            self.paper.apply(edit);
        }
        self.marks.push(mark);
    }

    /// Returns the index of the first mark whose [`Choice`] the next text may change.
    fn first_open(&self) -> usize {
        let settles = |m: &Mark| matches!(&m.step, Step::Write(edit) if edit.is_visible());
        self.marks.iter().rposition(settles).map_or(0, |i| i + 1)
    }

    /// Makes the [`Choice`]s from an index on for the text after them.
    ///
    /// A choice that later marks erased a part of stays.
    fn settle(&mut self, start: usize, spelling: &dyn Spelling) {
        let mut marks = self.lift(start);
        let mut following = String::new();
        let mut erased = 0_usize;
        for mark in marks.iter_mut().rev() {
            if erased == 0 {
                mark.choose(&following, spelling);
            }
            let Some(edit) = mark.edit() else {
                continue;
            };
            if !edit.text.is_empty() {
                following.clone_from(&edit.text);
            }
            erased = erased.saturating_sub(edit.written_len()) + char_len(&edit.erased);
        }
        marks.into_iter().for_each(|mark| self.put(mark));
    }

    /// Puts the marks of a [`Translation`] on the paper.
    fn print(&mut self, translation: &Translation, spelling: &dyn Spelling) -> Printed {
        let open = self.first_open();
        let start = self.marks.len();
        match &translation.output {
            Some(Output::String(text)) if !text.is_empty() => self.print_text(text, spelling),
            _ => {
                let notation = translation.outline.0.first();
                self.put(self.untranslated(notation.map_or("", String::as_str)));
            }
        }
        self.settle(open, spelling);
        let marks = &self.marks[start..];
        Printed {
            marks: marks.len(),
            visible: marks.iter().filter_map(Mark::edit).any(Edit::is_visible),
            word_is_finished: self.pen().finished,
        }
    }

    /// Puts the marks of dictionary text on the paper, at least one.
    fn print_text(&mut self, text: &str, spelling: &dyn Spelling) {
        if text.chars().all(char::is_numeric) {
            self.put(self.mark(&Command::Glue(text), spelling));
            return;
        }
        let start = self.marks.len();
        for piece in pieces(text) {
            let piece = piece.trim_matches(' ');
            if piece.is_empty() {
                continue;
            }
            let inside = piece.strip_prefix('{').and_then(|p| p.strip_suffix('}'));
            let unescaped = unescape(inside.unwrap_or(piece));
            let command = match inside {
                Some(_) => Command::parse(&unescaped),
                None => Command::Write(&unescaped),
            };
            self.put(self.mark(&command, spelling));
        }
        if self.marks.len() == start {
            self.put(Mark {
                step: Step::Turn,
                pen: self.pen(),
            });
        }
    }

    /// Makes the [`Mark`] of a stroke without a translation, which writes its notation.
    fn untranslated(&self, notation: &str) -> Mark {
        let last = self.pen();
        let mut pen = last.new_word();
        pen.trail.clone_from(&pen.space);
        pen.root = Some(Root {
            word: notation.to_owned(),
            respell: true,
        });
        let space = if last.joint == Joint::Attach {
            String::new()
        } else {
            last.space
        };
        Mark {
            step: Step::Write(Edit {
                erased: String::new(),
                space,
                text: notation.to_owned(),
            }),
            pen,
        }
    }

    /// Makes the [`Mark`] of a [`Command`].
    fn mark(&self, command: &Command, spelling: &dyn Spelling) -> Mark {
        let last = self.pen();
        let word = Draft {
            text: String::new(),
            erased: 0,
            attached: last.joint == Joint::Attach,
            pen: last.new_word(),
        };
        let turn = |pen: Pen| Mark {
            step: Step::Turn,
            pen,
        };
        let glued = |text: String| Draft {
            text,
            attached: last.joint != Joint::Space,
            pen: Pen {
                joint: Joint::Glue,
                ..last.new_word()
            },
            ..word.clone()
        };
        let draft = match *command {
            Command::Write(text) => Draft {
                text: text.to_owned(),
                ..word
            },
            Command::Affix {
                text,
                before,
                after,
            } => self.affix(text, before, after, word, spelling),
            Command::Opening {
                text,
                before,
                after,
            } => {
                let mut pen = word.pen;
                pen.next_case = last.next_case.filter(|&c| c == WordCase::Capital);
                if after {
                    pen.attach_next();
                }
                if text.is_empty() && !before && !after {
                    return turn(pen);
                }
                Draft {
                    text: text.to_owned(),
                    attached: word.attached || before,
                    pen,
                    ..word
                }
            }
            Command::Punctuate {
                mark,
                ends_sentence,
            } => Draft {
                text: mark.to_owned(),
                attached: true,
                pen: Pen {
                    next_case: ends_sentence.then_some(WordCase::Capital),
                    ..word.pen
                },
                ..word
            },
            Command::Glue(text) => glued(text.to_owned()),
            Command::Stitch { text, delimiter } => glued(match last.joint {
                Joint::Glue => format!("{delimiter}{text}"),
                Joint::Space | Joint::Attach => text.to_owned(),
            }),
            Command::StitchLast { count, delimiter } => {
                let rewritten = self.rewrite(count, |words| Some(stitch(words, delimiter)));
                match rewritten {
                    Some(draft) => draft,
                    None => return turn(last),
                }
            }
            Command::Erase(count) => {
                let mut pen = word.pen;
                pen.attach_next();
                Draft {
                    erased: count,
                    attached: true,
                    pen,
                    ..word
                }
            }
            Command::Currency(format) => {
                let amount = |word: &str| {
                    let number = number::format_number(&word.replace(',', ""))?;
                    Some(format.replace('c', &number))
                };
                match self.rewrite(1, amount) {
                    Some(draft) => draft,
                    None => return turn(last),
                }
            }
            Command::LastCase(case) => {
                let draft = self.rewrite(1, |word| Some(case.apply(word)));
                let mut draft = draft.unwrap_or(Draft {
                    attached: true,
                    ..word
                });
                draft.pen = last.clone();
                draft
            }
            Command::NextCase(case) => {
                return turn(Pen {
                    next_case: Some(case),
                    ..last
                });
            }
            Command::Mode(change) => return turn(change_mode(last, change)),
            Command::EndWord => {
                return turn(Pen {
                    finished: true,
                    ..last
                });
            }
            Command::Press(combo) => {
                return Mark {
                    step: Step::Press(combo.to_owned()),
                    pen: last,
                };
            }
            Command::Act(name) => {
                return Mark {
                    step: Step::Act(name.to_owned()),
                    pen: last,
                };
            }
            Command::Run(command) => {
                return Mark {
                    step: Step::Run(command.to_owned()),
                    pen: last,
                };
            }
            Command::Choose([ref pattern, ref matching, ref otherwise]) => {
                return self.choice(pattern, [matching, otherwise], &word, spelling);
            }
            Command::Unknown => return turn(word.pen),
        };
        let (edit, pen) = self.finish(draft);
        Mark {
            step: Step::Write(edit),
            pen,
        }
    }

    /// Drafts text that replaces the last words, or returns `None` if there are none or they
    /// cannot be rewritten.
    fn rewrite(&self, count: usize, write: impl Fn(&str) -> Option<String>) -> Option<Draft> {
        let words = words::words(self.words());
        let last = words[words.len().saturating_sub(count)..].concat();
        if last.is_empty() {
            return None;
        }
        Some(Draft {
            text: write(&last)?,
            erased: char_len(&last),
            attached: true,
            pen: Pen {
                root: None,
                ..self.pen()
            },
        })
    }

    /// Drafts text attached to its neighbors, as a suffix of the last word if it can be one.
    fn affix(
        &self,
        text: &str,
        before: bool,
        after: bool,
        word: Draft,
        spelling: &dyn Spelling,
    ) -> Draft {
        let mut draft = Draft {
            text: text.to_owned(),
            attached: word.attached || before,
            ..word
        };
        if after {
            draft.pen.attach_next();
        }
        let root = self.pen().root;
        let (mut stem, respell) = root.map_or_else(Default::default, |r| (r.word, r.respell));
        let is_suffix = before && !text.trim().is_empty() && (!after || has_boundary(text));
        if is_suffix && respell && !stem.is_empty() {
            let spelled = spelling.add_suffix(&stem, text);
            let shared = shared_len(&stem, &spelled);
            draft.erased = char_len(&stem[shared..]);
            draft.text = spelled[shared..].to_owned();
            stem.truncate(shared);
        }
        if draft.attached {
            stem.push_str(&draft.text);
            draft.pen.root = Some(Root {
                word: unfinished_word(&stem).to_owned(),
                // An empty affix keeps the next one from changing the word.
                respell: !text.is_empty(),
            });
        }
        draft
    }

    /// Makes the [`Mark`] of a [`Choice`], for no text after it yet.
    fn choice(
        &self,
        pattern: &str,
        texts: [&String; 2],
        word: &Draft,
        spelling: &dyn Spelling,
    ) -> Mark {
        let [(edit, pen), otherwise] = texts.map(|text| {
            self.finish(Draft {
                text: text.clone(),
                ..word.clone()
            })
        });
        let choice = Choice {
            pattern: pattern.to_owned(),
            matching: (edit.text.clone(), pen.clone()),
            otherwise: (otherwise.0.text, otherwise.1),
        };
        let mut mark = Mark {
            step: Step::Choose(edit, Box::new(choice)),
            pen,
        };
        mark.choose("", spelling);
        mark
    }

    /// Applies the cases and modes to a [`Draft`].
    fn finish(&self, draft: Draft) -> (Edit, Pen) {
        let last = self.pen();
        let Draft {
            text,
            erased,
            attached,
            mut pen,
        } = draft;
        if pen.root.is_none() {
            let glued = pen.joint == Joint::Glue && last.joint == Joint::Glue;
            let start = last.root.filter(|_| glued).map(|r| r.word);
            pen.root = Some(Root {
                word: unfinished_word(&(start.unwrap_or_default() + &text)).to_owned(),
                respell: true,
            });
        }

        let shouted = (attached && last.shouting).then_some(WordCase::Shout);
        let case = last.next_case.or(shouted);
        let mut text = case.map_or(text.clone(), |c| c.apply(&text));
        if case == Some(WordCase::Shout) {
            pen.shouting = !has_boundary(&text);
        }
        let titled = pen.mode == Some(TextCase::Title) && !attached;
        text = match pen.mode {
            Some(TextCase::Upper) => text.to_uppercase(),
            Some(TextCase::Lower) => text.to_lowercase(),
            Some(TextCase::Title) if titled => words::title(&text),
            Some(TextCase::Title) | None => text,
        }
        .replace(' ', &pen.space);
        if titled && last.next_case == Some(WordCase::Uncapital) {
            text = WordCase::Uncapital.apply(&text);
        }

        pen.trail = match pen.joint {
            Joint::Attach => String::new(),
            Joint::Space | Joint::Glue => pen.space.clone(),
        };
        let edit = Edit {
            erased: last_chars(&self.paper.text, erased).to_owned(),
            space: if attached {
                String::new()
            } else {
                pen.space.clone()
            },
            text,
        };
        (edit, pen)
    }

    /// Returns the commands that turn the text on the screen into that of the marks, pressing
    /// the keys and running the commands of those from an index on.
    fn type_marks(&mut self, start: usize, mut screen: String) -> Vec<OutputCommand> {
        let spaces_after = self.options.spaces_after;
        let mut commands = Vec::new();
        for mark in self.lift(start) {
            let event = match &mark.step {
                Step::Write(_) | Step::Choose(..) => {
                    self.put(mark);
                    continue;
                }
                Step::Press(combo) => Some(OutputCommand::KeyCombo(combo.clone())),
                Step::Act(name) => Some(OutputCommand::Action(name.clone())),
                Step::Run(command) => Some(OutputCommand::Command(command.clone())),
                Step::Turn => None,
            };
            retype(&mut screen, self.screen(spaces_after), &mut commands);
            commands.extend(event);
            self.put(mark);
        }
        retype(&mut screen, self.screen(spaces_after), &mut commands);
        self.typed_spaces_after = spaces_after;
        commands
    }

    /// Forgets old marks and text, but none of a number of marks that undo can reach.
    fn forget(&mut self, reachable: usize) {
        let kept = reachable + self.spare_marks;
        if self.marks.len() < kept + self.spare_marks {
            return;
        }
        let end = (self.marks.len() - kept).min(self.first_open());
        self.marks.drain(..end);
        let written = self.marks.iter().filter_map(Mark::edit);
        let written = written.map(Edit::written_len).sum::<usize>();
        self.paper.keep_last(written + SPARE_CHARS);
    }
}

/// Returns the patterns that the conditionals of dictionary text have, such as `[aeiou]` of
/// `{=[aeiou]/an/a}`.
pub fn conditional_patterns(text: &str) -> Vec<String> {
    let commands = pieces(text).into_iter().filter_map(|piece| {
        let inside = piece.trim_matches(' ').strip_prefix('{')?;
        match Command::parse(&unescape(inside.strip_suffix('}')?)) {
            Command::Choose([pattern, ..]) => Some(pattern),
            _ => None,
        }
    });
    commands.collect()
}

/// Returns the names of the actions that dictionary text does, as `ime_on` of `{@ime_on}`.
pub fn actions(text: &str) -> Vec<String> {
    let actions = pieces(text).into_iter().filter_map(|piece| {
        let inside = piece.trim_matches(' ').strip_prefix('{')?;
        match Command::parse(&unescape(inside.strip_suffix('}')?)) {
            Command::Act(name) => Some(name.to_owned()),
            _ => None,
        }
    });
    actions.collect()
}

/// Returns whether all characters that dictionary text may write pass a test, such as `é` of
/// `{^é}`, without those of its commands.
pub fn writes_only(text: &str, test: impl Fn(char) -> bool) -> bool {
    text.chars().all(&test)
        || pieces(text).into_iter().all(|piece| {
            let piece = piece.trim_matches(' ');
            let inside = piece.strip_prefix('{').and_then(|p| p.strip_suffix('}'));
            let unescaped = unescape(inside.unwrap_or(piece));
            let command = match inside {
                Some(_) => Command::parse(&unescaped),
                None => Command::Write(&unescaped),
            };
            command.texts().iter().all(|t| t.chars().all(&test))
        })
}

/// Text to write before the cases and modes apply.
#[derive(Clone)]
struct Draft {
    /// Text to write.
    text: String,
    /// Number of characters to erase first.
    erased: usize,
    /// Whether no space goes before the text.
    attached: bool,
    /// Pen after the text.
    pen: Pen,
}

/// Returns a [`Pen`] with its modes changed.
fn change_mode(mut pen: Pen, change: ModeChange) -> Pen {
    match change {
        ModeChange::Case(case) => pen.mode = case,
        ModeChange::Space(space) => space.clone_into(&mut pen.space),
        ModeChange::Camel => {
            pen.mode = Some(TextCase::Title);
            pen.space.clear();
            pen.next_case = Some(WordCase::Uncapital);
        }
        ModeChange::Reset => {
            pen.mode = None;
            " ".clone_into(&mut pen.space);
        }
        ModeChange::Unknown => {}
    }
    pen
}

/// Puts a delimiter between the letters of each word.
fn stitch(text: &str, delimiter: &str) -> String {
    let stitched = words::words(text).into_iter().map(|word| {
        let letters = word.trim_end();
        let spelled = letters.chars().map(String::from).collect::<Vec<_>>();
        spelled.join(delimiter) + &word[letters.len()..]
    });
    stitched.collect()
}

/// Adds the commands that turn one text into another, which replaces it.
fn retype(screen: &mut String, text: String, commands: &mut Vec<OutputCommand>) {
    let shared = shared_len(screen, &text);
    let (extra, missing) = (&screen[shared..], &text[shared..]);
    if !extra.is_empty() {
        commands.push(OutputCommand::Backspace(char_len(extra)));
    }
    if !missing.is_empty() {
        commands.push(OutputCommand::Text(missing.to_owned()));
    }
    *screen = text;
}

/// Splits dictionary text into plain text and commands in `{…}`, dropping unmatched braces.
///
/// Braces after a backslash are plain text, but the last one before an unmatched `{` closes a
/// command, so that `{\{x\}` is the command `\{x\`.
fn pieces(text: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let bytes = rest.as_bytes();
        let brace = (1..rest.len())
            .find(|&i| matches!(bytes[i], b'{' | b'}') && bytes[i - 1] != b'\\')
            .unwrap_or(rest.len());
        let end = match first {
            '}' => None,
            '{' if bytes.get(brace) == Some(&b'}') => Some(brace + 1),
            '{' => rest[..brace].rfind('}').map(|i| i + 1),
            _ => Some(brace),
        };
        pieces.extend(end.map(|end| &rest[..end]));
        rest = &rest[end.unwrap_or(1)..];
    }
    pieces
}

/// Replaces `\{` and `\}` with braces.
fn unescape(s: &str) -> String {
    s.replace("\\{", "{").replace("\\}", "}")
}
