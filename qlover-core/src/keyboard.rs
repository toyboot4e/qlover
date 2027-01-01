//! Engine of a keyboard, which turns the keys held on it into keys to type.

use alloc::{string::String, vec::Vec};
use core::{mem, time::Duration};

use crate::{
    chord::ChordDetector,
    formatting::{Formatter, OutputCommand},
    hid::Tap,
    key::{Key, Modifiers, char_key},
    key_combo,
    keys::Stroke,
    program::Typist,
    systems::StenoSystem,
    table::Table,
    translation::Translator,
};

/// Number of marks that the formatter of a keyboard keeps beyond those that undo can take back.
const SPARE_MARKS: usize = 16;

/// What a keyboard does for a stroke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Presses and releases a key.
    Tap(Tap),
    /// Types a character that has no key.
    Char(char),
    /// Runs a command of the dictionaries, as `lookup` of `{PLOVER:lookup}`.
    Command(String),
}

/// Translator and formatter of a text.
#[derive(Debug, Default)]
struct Text {
    /// Translator of the text.
    translator: Translator,
    /// Formatter of the text.
    formatter: Formatter,
}

/// Engine that translates by a [`Table`].
#[derive(Debug)]
pub struct Keyboard<'a> {
    /// System and dictionaries.
    table: Table<'a>,
    /// Detector of the chords.
    chords: ChordDetector,
    /// Text that strokes add to.
    text: Text,
    /// Text typed before output was suspended, or `None` while it is not.
    suspended: Option<Text>,
    /// Types the text by the keys of the program.
    typist: Typist,
}

impl<'a> Keyboard<'a> {
    /// Creates an engine with nothing typed.
    pub fn new(table: Table<'a>) -> Self {
        let mut keyboard = Self {
            chords: ChordDetector::new(table.options.chord_mode),
            table,
            text: Text::default(),
            suspended: None,
            typist: Typist::default(),
        };
        keyboard.text = keyboard.blank();
        keyboard
    }

    /// Creates a text with nothing typed.
    fn blank(&self) -> Text {
        let mut text = Text::default();
        text.translator.undo_levels = self.table.options.undo_levels.into();
        text.formatter.options = self.table.options.format;
        text.formatter.spare_marks = SPARE_MARKS;
        text
    }

    /// Forgets the keys held and the text typed, so that undo cannot erase what other keys typed
    /// since.
    pub fn reset(&mut self) {
        self.chords.reset();
        self.text = self.blank();
        if self.suspended.is_some() {
            self.suspended = Some(self.blank());
        }
        self.typist = Typist::default();
    }

    /// Takes the keys held now as the bits of a Plover HID report, and returns what to do if a
    /// chord is complete.
    pub fn update(&mut self, held: u64) -> Vec<Event> {
        // The time counts only for repeat, which keyboards do by themselves.
        match self.chords.update(held, Duration::ZERO) {
            Some(bits) => self.chord(bits),
            None => Vec::new(),
        }
    }

    /// Translates a chord of keys, as the bits of a Plover HID report.
    pub fn chord(&mut self, bits: u64) -> Vec<Event> {
        let keys = self.table.hid_to_keys(bits);
        match self.table.keyboard().stroke_from_keys(&keys) {
            Some(stroke) if !stroke.is_empty() => self.stroke(stroke),
            _ => Vec::new(),
        }
    }

    /// Translates a [`Stroke`].
    pub fn stroke(&mut self, stroke: Stroke) -> Vec<Event> {
        let Text {
            translator,
            formatter,
        } = &mut self.text;
        let diff = translator.translate(stroke, &self.table, &self.table);
        if diff.undone.is_empty() && diff.done.is_empty() {
            return Vec::new();
        }
        let translations = translator.translations_mut();
        let commands = formatter.format(&diff.undone, translations, diff.done.len(), &self.table);
        self.run(commands)
    }

    /// Returns what to do for the edits of a stroke, and suspends or resumes output as they tell.
    ///
    /// A stroke made while output is suspended does nothing else.
    fn run(&mut self, commands: Vec<OutputCommand>) -> Vec<Event> {
        let was_enabled = self.suspended.is_none();
        let mut enabled = was_enabled;
        let mut output = Vec::new();
        for command in commands {
            if let OutputCommand::Command(name) = &command {
                match name.to_lowercase().as_str() {
                    "resume" => enabled = true,
                    "suspend" => enabled = false,
                    "toggle" => enabled = !enabled,
                    _ if enabled => output.push(command),
                    _ => {}
                }
            } else if enabled {
                output.push(command);
            }
        }
        if !was_enabled {
            output.clear();
        } else if let Some(program) = self.table.program {
            let mode = &self.text.translator.mode;
            output = self.typist.render(program, mode, output);
        }
        if enabled != was_enabled {
            self.text = match self.suspended.take() {
                Some(text) => text,
                None => {
                    let blank = self.blank();
                    self.suspended = Some(mem::take(&mut self.text));
                    blank
                }
            };
        }
        output.into_iter().flat_map(events).collect()
    }
}

/// Returns the [`Event`]s of an [`OutputCommand`].
///
/// A key combination that does not parse, and an action, do nothing.
pub fn events(command: OutputCommand) -> Vec<Event> {
    let typed = |text: String| {
        let taps = text.chars().map(|c| (char_key(c), Modifiers::empty()));
        taps.collect()
    };
    let taps: Vec<(Key, Modifiers)> = match command {
        OutputCommand::Backspace(count) => {
            alloc::vec![(Key::Backspace, Modifiers::empty()); count]
        }
        OutputCommand::Text(text) | OutputCommand::Type(text) => typed(text),
        OutputCommand::KeyCombo(combo) => key_combo::parse(&combo).unwrap_or_default(),
        OutputCommand::Command(name) => return alloc::vec![Event::Command(name)],
        // Keyboards have no configuration to find the keys in.
        OutputCommand::Action(_) => return Vec::new(),
    };
    let event = |(key, modifiers)| match (Tap::of(key, modifiers), key) {
        (Some(tap), _) => Some(Event::Tap(tap)),
        (None, Key::Char(c)) if modifiers.is_empty() => Some(Event::Char(c)),
        (None, _) => None,
    };
    taps.into_iter().filter_map(event).collect()
}
