//! Turns translations into text edits, following Plover's formatter.
//!
//! Dictionary text is split into atoms: plain text, or one [`Meta`] in `{…}`. Each atom becomes an
//! [`Action`] that holds the text to write and the state that the next action reads, such as
//! whether it attaches to the previous word or the case of the next word. Comparing the actions
//! of undone and new translations yields the [`OutputCommand`]s to send.

#[cfg(test)]
mod test;

pub mod conditional;
pub mod meta;
pub mod words;

use std::{fmt, sync::Arc};

use crate::model::{
    dictionary::Output,
    formatting::{
        conditional::LookAhead,
        meta::Meta,
        words::{
            capitalize_all_words, capitalize_first_word, char_len, common_prefix_len,
            drop_last_chars, fragments, has_word_boundary, last_chars, lower_first_character,
            rightmost_word, take_chars, upper_first_word,
        },
    },
    orthography::Orthography,
    translation::Translation,
};

/// Case change of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Case {
    /// Uppercases the first character, from `{-|}`.
    CapFirstWord,
    /// Lowercases everything, from `{MODE:lower}`.
    Lower,
    /// Lowercases the first character, from `{>}`.
    LowerFirstChar,
    /// Capitalizes each word, from `{MODE:title}`.
    Title,
    /// Uppercases everything, from `{MODE:caps}`.
    Upper,
    /// Uppercases the first word, from `{<}`.
    UpperFirstWord,
}

impl Case {
    /// Looks up a [`Case`] by its Plover name, such as `cap_first_word`, in any case.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_lowercase().as_str() {
            "cap_first_word" => Self::CapFirstWord,
            "lower" => Self::Lower,
            "lower_first_char" => Self::LowerFirstChar,
            "title" => Self::Title,
            "upper" => Self::Upper,
            "upper_first_word" => Self::UpperFirstWord,
            _ => return None,
        })
    }

    /// Applies a case of the next or previous word to text.
    ///
    /// Only [`Case::CapFirstWord`], [`Case::LowerFirstChar`] and [`Case::UpperFirstWord`] change
    /// a word. The others belong to modes and keep the text as is.
    pub fn apply(self, text: &str) -> String {
        match self {
            Self::CapFirstWord => capitalize_first_word(text),
            Self::LowerFirstChar => lower_first_character(text),
            Self::UpperFirstWord => upper_first_word(text),
            Self::Lower | Self::Title | Self::Upper => text.to_string(),
        }
    }

    /// Applies the case of a mode to text.
    ///
    /// Title case leaves text attached to the previous word as is.
    fn apply_mode(self, text: &str, attached: bool) -> String {
        match self {
            Self::Lower => text.to_lowercase(),
            Self::Upper => text.to_uppercase(),
            Self::Title if attached => text.to_string(),
            Self::Title => capitalize_all_words(text),
            Self::CapFirstWord | Self::LowerFirstChar | Self::UpperFirstWord => text.to_string(),
        }
    }
}

/// Result of one atom of dictionary text: what to write, and the state for the next action.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Action {
    /// Whether no space goes between the previous action and this one.
    pub prev_attach: bool,
    /// Text of the previous actions to delete first.
    pub prev_replace: String,
    /// Whether this action attaches to the next one if that is glued too.
    pub glue: bool,
    /// Last word, without case changes, that a suffix attaches to.
    pub word: Option<String>,
    /// Whether the orthography rules may change [`word`](Self::word) to add a suffix.
    pub orthography: bool,
    /// Character that replaces spaces.
    pub space_char: String,
    /// Whether the word is being uppercased.
    pub upper_carry: bool,
    /// Case mode of the text.
    pub case: Option<Case>,
    /// Text to write, or `None` for an action that writes nothing.
    pub text: Option<String>,
    /// Space that follows the text when spaces go after the output.
    pub trailing_space: String,
    /// Whether the word is finished, so that the next stroke may start a new word.
    pub word_is_finished: bool,
    /// Key combination to press, from `{#…}`.
    pub combo: Option<String>,
    /// Command of the engine to run, from `{PLOVER:…}`.
    pub command: Option<String>,
    /// Whether no space goes between this action and the next one.
    pub next_attach: bool,
    /// Case of the next word.
    pub next_case: Option<Case>,
    /// Choice by the text that follows that made this action, from `{=…}`.
    pub look_ahead: Option<Box<LookAhead>>,
}

impl Default for Action {
    fn default() -> Self {
        Self {
            prev_attach: false,
            prev_replace: String::new(),
            glue: false,
            word: None,
            orthography: true,
            space_char: " ".to_string(),
            upper_carry: false,
            case: None,
            text: None,
            trailing_space: String::new(),
            word_is_finished: true,
            combo: None,
            command: None,
            next_attach: false,
            next_case: None,
            look_ahead: None,
        }
    }
}

impl Action {
    /// Creates the next [`Action`] with all of the state of this one.
    fn copy_state(&self) -> Self {
        Self {
            prev_attach: self.next_attach,
            case: self.case,
            glue: self.glue,
            orthography: self.orthography,
            space_char: self.space_char.clone(),
            upper_carry: self.upper_carry,
            word: self.word.clone(),
            trailing_space: self.trailing_space.clone(),
            word_is_finished: self.word_is_finished,
            next_attach: self.next_attach,
            next_case: self.next_case,
            ..Self::default()
        }
    }

    /// Creates the next [`Action`] with only the state that lasts across words.
    fn new_state(&self) -> Self {
        Self {
            prev_attach: self.next_attach,
            space_char: self.space_char.clone(),
            case: self.case,
            trailing_space: self.trailing_space.clone(),
            ..Self::default()
        }
    }
}

/// Edit for the output backend to send.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum OutputCommand {
    /// Deletes this many characters before the cursor.
    Backspace(usize),
    /// Types text.
    Text(String),
    /// Presses a key combination, in Plover's notation such as `control(c)`.
    KeyCombo(String),
    /// Runs a command of the engine.
    Command(String),
}

impl fmt::Display for OutputCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Backspace(n) => write!(f, "⌫{n}"),
            Self::Text(s) => write!(f, "{s:?}"),
            Self::KeyCombo(combo) => write!(f, "{{#{combo}}}"),
            Self::Command(command) => write!(f, "{{PLOVER:{command}}}"),
        }
    }
}

/// Place of an [`Action`] that a [`Context`] reaches.
#[derive(Debug, Clone, Copy)]
enum Slot {
    /// Action of a previous translation, by the indices of the translation and of the action.
    Prev(usize, usize),
    /// Action made so far, by its index.
    New(usize),
}

/// Previous translations and the actions made so far, which metas read.
pub(crate) struct Context<'a> {
    /// Translations before the ones being formatted, whose `{=…}` choices may still change.
    prev: &'a mut [Translation],
    /// Actions made so far.
    translated: Vec<Action>,
    /// Last of the actions, or of the previous translations.
    last_action: Action,
    /// Spelling of words with suffixes.
    pub(crate) orthography: &'a Orthography,
}

impl<'a> Context<'a> {
    /// Creates a [`Context`] after previous [`Translation`]s, whose last [`Action`] is given.
    fn new(prev: &'a mut [Translation], last_action: Action, orthography: &'a Orthography) -> Self {
        Self {
            prev,
            translated: Vec::new(),
            last_action,
            orthography,
        }
    }

    /// Creates an [`Action`] with only the state that lasts across words.
    fn new_action(&self) -> Action {
        self.last_action.new_state()
    }

    /// Creates an [`Action`] with all of the state of the last one.
    fn copy_last_action(&self) -> Action {
        self.last_action.copy_state()
    }

    /// Records a new [`Action`].
    fn translated(&mut self, action: Action) {
        self.last_action = action.clone();
        self.translated.push(action);
    }

    /// Returns the [`Action`] at a [`Slot`].
    fn slot(&mut self, slot: Slot) -> &mut Action {
        match slot {
            Slot::Prev(t, a) => &mut self.prev[t].formatting[a],
            Slot::New(a) => &mut self.translated[a],
        }
    }

    /// Makes the `{=…}` choices of pending actions for the text after them, last first, and drops
    /// the actions before the last one with text, which nothing after it can change.
    ///
    /// A choice whose text a later action deletes stays as it was.
    fn resolve_look_aheads(&mut self, pending: &mut Vec<Slot>) {
        let mut text = String::new();
        let mut replaced = 0_usize;
        let mut settled = 0;
        for i in (0..pending.len()).rev() {
            let action = self.slot(pending[i]);
            if action.look_ahead.is_some() {
                if replaced == 0 {
                    action.look_ahead(&text);
                }
            } else if (action.text.as_ref().is_some_and(|t| !t.is_empty())
                || !action.prev_replace.is_empty())
                && settled == 0
            {
                settled = i + 1;
            }
            let Some(action_text) = &action.text else {
                continue;
            };
            if !action_text.is_empty() {
                text.clone_from(action_text);
            }
            // A retro rewrite can reach back across several attached actions.
            if replaced > 0 {
                let space = if action.prev_attach {
                    0
                } else {
                    char_len(&action.space_char)
                };
                replaced = replaced.saturating_sub(char_len(action_text) + space);
            }
            replaced += char_len(&action.prev_replace);
        }
        pending.drain(..settled);
        // Plover's last action is the same object as the one it chose for.
        if let Some(last) = self
            .translated
            .last()
            .or_else(|| self.prev.last().and_then(|t| t.formatting.last()))
        {
            self.last_action = last.clone();
        }
    }

    /// Iterates the actions so far, last first.
    fn last_actions(&self) -> impl Iterator<Item = &Action> {
        self.translated.iter().rev().chain(
            self.prev
                .iter()
                .rev()
                .flat_map(|t| t.formatting.iter().rev()),
        )
    }

    /// Visits the fragments of the written text, last first, until the visitor returns `false`.
    ///
    /// A fragment is a run of non-space characters with its trailing whitespace. Text that later
    /// actions replaced is skipped.
    fn visit_last_fragments(&self, mut visit: impl FnMut(&str) -> bool) {
        let mut replace = 0;
        let mut next_action: Option<&Action> = None;
        let mut current = String::new();
        for action in self.last_actions() {
            let mut part = action.text.clone().unwrap_or_default();
            if let Some(next) = next_action
                && next.text.is_some()
                && !next.prev_attach
            {
                part += &next.space_char;
            }
            if replace > 0 {
                let len = char_len(&part);
                if len > replace {
                    part = drop_last_chars(&part, replace).to_string();
                    replace = 0;
                } else {
                    replace -= len;
                    part.clear();
                }
            }
            if !part.is_empty() {
                let joined = part + &current;
                let frags = fragments(&joined);
                for frag in frags[1..].iter().rev() {
                    if !visit(frag) {
                        return;
                    }
                }
                current = frags[0].to_string();
            }
            replace += char_len(&action.prev_replace);
            next_action = Some(action);
        }
        if current.is_empty() || !current.chars().all(char::is_whitespace) {
            visit(current.trim_start());
        }
    }

    /// Returns the last words of the written text, oldest first, with their trailing whitespace.
    fn last_words(&self, count: usize) -> Vec<String> {
        let mut found = Vec::new();
        if count == 0 {
            return found;
        }
        self.visit_last_fragments(|frag| {
            for word in words::words(frag).into_iter().rev() {
                found.push(word.to_string());
                if found.len() == count {
                    return false;
                }
            }
            true
        });
        found.reverse();
        found
    }

    /// Returns the last characters of the written text.
    fn last_text(&self, size: usize) -> String {
        let mut text = String::new();
        if size == 0 {
            return text;
        }
        self.visit_last_fragments(|frag| {
            text = frag.to_string() + &text;
            char_len(&text) < size
        });
        last_chars(&text, size).to_string()
    }
}

/// Splits dictionary text into atoms: runs of plain text, and `{…}` metas.
///
/// Braces may be escaped as `\{` and `\}`, and unmatched braces are dropped.
///
/// It matches `ATOM_RE` of Plover's formatter, including its backtracking: a meta ends at the
/// last `}` before the first unescaped brace, so `{\{x\}` is a meta of `\{x\`.
fn atoms(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let is_brace = |i: usize| matches!(bytes[i], b'{' | b'}');
    let escaped_brace = |i: usize| is_brace(i) && i > 0 && bytes[i - 1] == b'\\';

    let mut atoms = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if !is_brace(i) {
            let start = i;
            i += 1;
            while i < s.len() && (!is_brace(i) || escaped_brace(i)) {
                i += 1;
            }
            atoms.push(&s[start..i]);
        } else if bytes[i] == b'{' {
            let mut close = None;
            let mut j = i + 1;
            while j < s.len() {
                if is_brace(j) && (j == i + 1 || !escaped_brace(j)) {
                    if bytes[j] == b'}' {
                        close = Some(j);
                    }
                    break;
                }
                if bytes[j] == b'}' {
                    close = Some(j);
                }
                j += 1;
            }
            match close {
                Some(j) => {
                    atoms.push(&s[i..=j]);
                    i = j + 1;
                }
                None => i += 1,
            }
        } else {
            i += 1;
        }
    }
    atoms
}

/// Replaces `\{` and `\}` with braces.
fn unescape(s: &str) -> String {
    s.replace("\\{", "{").replace("\\}", "}")
}

/// Returns the trailing `{=…}` actions of previous translations, with the empty actions between
/// them, oldest first, each with its place and the action as it is now.
fn trailing_look_aheads(prev: &[Translation]) -> Vec<(Slot, Action)> {
    let mut history = Vec::new();
    'translations: for (t, translation) in prev.iter().enumerate().rev() {
        for (a, action) in translation.formatting.iter().enumerate().rev() {
            if action.look_ahead.is_none()
                && (action.text.as_ref().is_some_and(|t| !t.is_empty())
                    || !action.prev_replace.is_empty())
            {
                break 'translations;
            }
            if action.look_ahead.is_some() || action.text.is_some() {
                history.push((Slot::Prev(t, a), action.clone()));
            }
        }
    }
    history.reverse();
    history
}

/// Creates the actions of dictionary text in a [`Context`].
fn translation_to_actions(text: &str, ctx: &mut Context) {
    let start = ctx.translated.len();
    if !text.is_empty() && text.chars().all(char::is_numeric) {
        // Digits glue to neighboring digits.
        let atom = format!("{{&{text}}}");
        let action = atom_to_action(&atom, ctx);
        ctx.translated(action);
    } else {
        for atom in atoms(text) {
            let atom = atom.trim_matches(' ');
            if atom.is_empty() {
                continue;
            }
            let action = atom_to_action(atom, ctx);
            ctx.translated(action);
        }
    }
    if ctx.translated.len() == start {
        let action = ctx.copy_last_action();
        ctx.translated(action);
    }
}

/// Creates the action of an untranslated stroke, which writes its notation.
fn raw_to_actions(stroke: &str, ctx: &mut Context) {
    let last = &ctx.last_action;
    let action = Action {
        text: Some(stroke.to_string()),
        word: Some(stroke.to_string()),
        case: last.case,
        prev_attach: last.next_attach,
        space_char: last.space_char.clone(),
        trailing_space: last.space_char.clone(),
        ..Action::default()
    };
    ctx.translated(action);
}

/// Creates the [`Action`] of an atom.
fn atom_to_action(atom: &str, ctx: &Context) -> Action {
    let mut action = match atom.strip_prefix('{').and_then(|a| a.strip_suffix('}')) {
        Some(meta) => {
            let meta = unescape(meta);
            match Meta::parse(&meta) {
                Some(meta) => meta.to_action(ctx),
                None => ctx.new_action(),
            }
        }
        None => Action {
            text: Some(unescape(atom)),
            ..ctx.new_action()
        },
    };
    finalize_action(&mut action, ctx);
    action
}

/// Applies the cases and the space mode to the text of an [`Action`], and records its word.
///
/// Both choices of a `{=…}` action are finalized, and the one for no text after it is made.
fn finalize_action(action: &mut Action, ctx: &Context) {
    if let Some(look_ahead) = &mut action.look_ahead {
        for choice in &mut look_ahead.choices {
            finalize_action(choice, ctx);
        }
        action.look_ahead("");
        return;
    }
    let Some(text) = &action.text else {
        return;
    };
    let last = &ctx.last_action;
    if action.word.is_none() {
        let last_word = if action.glue && last.glue {
            last.word.as_deref().unwrap_or_default()
        } else {
            ""
        };
        action.word = Some(rightmost_word(&format!("{last_word}{text}")));
    }

    let mut case = last.next_case;
    if case.is_none() && action.prev_attach && last.upper_carry {
        case = Some(Case::UpperFirstWord);
    }
    let mut text = case.map_or_else(|| text.clone(), |c| c.apply(text));
    if case == Some(Case::UpperFirstWord) {
        action.upper_carry = !has_word_boundary(&text);
    }

    let attached_title =
        action.prev_attach && !matches!(last.case, Some(Case::CapFirstWord | Case::UpperFirstWord));
    if let Some(mode) = action.case {
        text = mode.apply_mode(&text, attached_title);
    }
    if action.space_char != " " {
        text = text.replace(' ', &action.space_char);
    }
    if last.next_case == Some(Case::LowerFirstChar)
        && !text.is_empty()
        && action.case == Some(Case::Title)
    {
        text = lower_first_character(&text);
    }
    action.text = Some(text);
    action.trailing_space = if action.next_attach {
        String::new()
    } else {
        action.space_char.clone()
    };
}

/// Text that a series of actions writes, with what it deletes before.
struct TextFormatter {
    /// Whether spaces go after each word instead of before.
    spaces_after: bool,
    /// Text before the actions that they delete.
    replaced_text: String,
    /// Text that the actions write.
    appended_text: String,
    /// Space at the end of [`appended_text`](Self::appended_text) when spaces go after words.
    trailing_space: String,
}

impl TextFormatter {
    /// Creates a [`TextFormatter`] with spaces before or after words.
    fn new(spaces_after: bool) -> Self {
        Self {
            spaces_after,
            replaced_text: String::new(),
            appended_text: String::new(),
            trailing_space: String::new(),
        }
    }

    /// Starts after the last [`Action`] before the ones to render.
    fn start(&mut self, last_action: Option<&Action>) {
        if self.spaces_after
            && let Some(last) = last_action
        {
            self.trailing_space = last.trailing_space.clone();
            self.appended_text = last.trailing_space.clone();
        }
    }

    /// Adds the text of an [`Action`].
    fn render_action(&mut self, action: &Action) {
        let text = action.text.as_deref().unwrap_or_default();
        if self.spaces_after && !self.trailing_space.is_empty() {
            self.appended_text =
                drop_last_chars(&self.appended_text, char_len(&self.trailing_space)).to_string();
        }
        if !action.prev_replace.is_empty() {
            let mut replaced = char_len(&action.prev_replace);
            let appended = char_len(&self.appended_text);
            if replaced > appended {
                replaced -= appended;
                self.replaced_text =
                    take_chars(&action.prev_replace, replaced).to_string() + &self.replaced_text;
                self.appended_text.clear();
            } else {
                self.appended_text = drop_last_chars(&self.appended_text, replaced).to_string();
            }
        }
        if !action.prev_attach {
            self.appended_text += &action.space_char;
        }
        self.appended_text += text;
        if self.spaces_after && !action.next_attach {
            self.appended_text += &action.space_char;
            self.trailing_space = action.space_char.clone();
        } else {
            self.trailing_space.clear();
        }
    }

    /// Forgets the rendered text, keeping a trailing space.
    fn reset(&mut self, trailing_space: &str) {
        self.replaced_text.clear();
        self.appended_text = trailing_space.to_string();
    }
}

/// Renders undone and new actions into the fewest [`OutputCommand`]s.
struct OutputHelper {
    /// Text of the undone actions.
    before: TextFormatter,
    /// Text of the new actions.
    after: TextFormatter,
    /// Commands so far.
    commands: Vec<OutputCommand>,
}

impl OutputHelper {
    /// Compares the texts so far and adds the backspaces and text that turn one into the other.
    fn flush(&mut self) {
        let (before, after) = (&self.before, &self.after);
        let replaced = if char_len(&before.replaced_text) > char_len(&after.replaced_text) {
            &before.replaced_text
        } else {
            &after.replaced_text
        };
        let replaced_len = char_len(replaced);
        let old = take_chars(replaced, replaced_len - char_len(&before.replaced_text)).to_string()
            + &before.appended_text;
        let new = take_chars(replaced, replaced_len - char_len(&after.replaced_text)).to_string()
            + &after.appended_text;
        let common = common_prefix_len(&old, &new);
        let erased = char_len(&old) - common;
        if erased > 0 {
            self.commands.push(OutputCommand::Backspace(erased));
        }
        let appended = new.chars().skip(common).collect::<String>();
        if !appended.is_empty() {
            self.commands.push(OutputCommand::Text(appended));
        }
        let trailing = self.after.trailing_space.clone();
        self.before.reset(&trailing);
        self.after.reset(&trailing);
    }

    /// Renders undone and new actions after the last [`Action`] that both share.
    fn render(&mut self, last_action: Option<&Action>, undo: &[Action], new: &[Action]) {
        self.before.start(last_action);
        for action in undo.iter().filter(|a| a.text.is_some()) {
            self.before.render_action(action);
        }
        self.after.start(last_action);
        for action in new {
            if action.text.is_some() {
                self.after.render_action(action);
                continue;
            }
            self.flush();
            if let Some(combo) = &action.combo {
                self.commands.push(OutputCommand::KeyCombo(combo.clone()));
            } else if let Some(command) = &action.command {
                self.commands.push(OutputCommand::Command(command.clone()));
            }
        }
        self.flush();
    }
}

/// Settings of a [`Formatter`], as in Plover's output settings.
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
    /// Whether spaces go after each word instead of before.
    pub spaces_after: bool,
    /// Whether the first word is capitalized.
    pub start_capitalized: bool,
    /// Whether the first word attaches to the text before it.
    pub start_attached: bool,
    /// Character that replaces spaces at the start.
    pub space_char: String,
    /// Spelling of words with suffixes, from the system.
    pub orthography: Arc<Orthography>,
    /// [`spaces_after`](Self::spaces_after) of the last output.
    last_output_spaces_after: bool,
}

impl Default for Formatter {
    fn default() -> Self {
        Self::new()
    }
}

impl Formatter {
    /// Creates a [`Formatter`] with spaces before words, as Plover's default.
    pub fn new() -> Self {
        Self {
            spaces_after: false,
            start_capitalized: false,
            start_attached: false,
            space_char: " ".to_string(),
            orthography: Arc::default(),
            last_output_spaces_after: false,
        }
    }

    /// Applies [`FormatOptions`]. Output written before keeps its spaces until it is undone.
    pub fn set_options(&mut self, options: FormatOptions) {
        let FormatOptions {
            spaces_after,
            start_capitalized,
            start_attached,
        } = options;
        self.spaces_after = spaces_after;
        self.start_capitalized = start_capitalized;
        self.start_attached = start_attached;
    }

    /// Returns the last [`Action`] of previous [`Translation`]s, or the state at the start.
    fn last_action(&self, prev: &[Translation]) -> Action {
        if let Some(action) = prev.last().and_then(|t| t.formatting.last()) {
            return action.clone();
        }
        let next_attach = self.start_attached || self.spaces_after;
        Action {
            next_attach,
            word_is_finished: !next_attach,
            next_case: self.start_capitalized.then_some(Case::CapFirstWord),
            space_char: self.space_char.clone(),
            ..Action::default()
        }
    }

    /// Formats undone and new [`Translation`]s after previous ones, filling in the actions of the
    /// new ones.
    ///
    /// The undone translations must hold the actions that formatting them filled in.
    pub fn format(
        &mut self,
        undone: &[Translation],
        done: &mut [Translation],
        prev: &mut [Translation],
    ) -> Vec<OutputCommand> {
        // Only the trailing `{=…}` choices of the previous output can still change, along with
        // the empty actions between them, which affect spacing.
        let history = trailing_look_aheads(prev);
        let mut pending = history.iter().map(|&(slot, _)| slot).collect::<Vec<_>>();

        let mut old = undone
            .iter()
            .flat_map(|t| t.formatting.iter().cloned())
            .collect::<Vec<_>>();
        let last_action = self.last_action(prev);
        let mut ctx = Context::new(prev, last_action, &self.orthography);
        if !undone.is_empty() {
            ctx.resolve_look_aheads(&mut pending);
        }
        let mut ranges = Vec::with_capacity(done.len());
        for t in done.iter() {
            let start = ctx.translated.len();
            match &t.output {
                Some(Output::String(text)) if !text.is_empty() => {
                    translation_to_actions(text, &mut ctx);
                }
                _ => raw_to_actions(t.outline.0.first().map_or("", String::as_str), &mut ctx),
            }
            let end = ctx.translated.len();
            ranges.push(start..end);
            // Resolve each translation before a later one can use its text as the source of a
            // suffix or retro command.
            pending.extend((start..end).map(Slot::New));
            ctx.resolve_look_aheads(&mut pending);
        }
        let Context {
            translated: mut new,
            prev,
            ..
        } = ctx;
        for (t, range) in done.iter_mut().zip(ranges) {
            t.formatting = new[range].to_vec();
        }

        if let Some(i) = history.iter().position(|(slot, before)| {
            let Slot::Prev(t, a) = *slot else {
                unreachable!("history holds previous actions")
            };
            before
                .look_ahead
                .as_ref()
                .zip(prev[t].formatting[a].look_ahead.as_ref())
                .is_some_and(|(before, now)| before.matched != now.matched)
        }) {
            let tail = &history[i..];
            old.splice(0..0, tail.iter().map(|(_, before)| before.chosen()));
            new.splice(
                0..0,
                tail.iter().map(|&(slot, _)| {
                    let Slot::Prev(t, a) = slot else {
                        unreachable!("history holds previous actions")
                    };
                    prev[t].formatting[a].chosen()
                }),
            );
        }

        let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let last_action = match same {
            0 => prev.last().and_then(|t| t.formatting.last()),
            n => old.get(n - 1),
        };
        let mut helper = OutputHelper {
            before: TextFormatter::new(self.last_output_spaces_after),
            after: TextFormatter::new(self.spaces_after),
            commands: Vec::new(),
        };
        helper.render(last_action, &old[same..], &new[same..]);
        self.last_output_spaces_after = self.spaces_after;
        helper.commands
    }
}
