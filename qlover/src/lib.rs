//! A stenography engine in Rust.
//!
//! Most of the content was learnt from the [Plover] engine.
//!
//! Throughout this library, we denote time complexity of functions with [big O notation].
//!
//! [big O notation]: https://en.wikipedia.org/wiki/Big_O_notation
//! [Plover]: https://github.com/openstenoproject/plover

#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod config;
pub mod input;
pub mod model;
pub mod output;
#[cfg(not(target_family = "wasm"))]
pub mod permission;
#[cfg(not(target_family = "wasm"))]
pub mod remote;
pub mod session;
pub mod state;
pub mod stroke_log;
pub mod table;

#[cfg(test)]
mod test;

#[cfg(not(target_family = "wasm"))]
pub use hidapi;

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use serde_json::Value;

use crate::{
    input::{
        MachineConfig,
        chord::{ChordDetector, ChordMode, Repeat},
        keyboard, plover_hid,
    },
    model::{
        dictionary::{Dictionaries, EntryChange, Outline, Output, StenoDictionary},
        formatting::{FormatOptions, Formatter, OutputCommand},
        keymap::DeviceKeys,
        keys::Stroke,
        program::Typist,
        suggestions::{self, Suggestion},
        systems::StenoSystem,
        translation::{Diff, Translator},
    },
    stroke_log::StrokeLog,
};

/// Number of words that [`Engine::suggest`] looks up together, as in Plover.
const SUGGESTED_WORDS: usize = 10;

/// Event that [`Engine::update_keys`] reports.
#[derive(Debug, Clone)]
pub enum EngineCommand {
    /// A chord formed a valid stroke.
    Translated {
        /// Stroke in canonical steno notation, such as `KAT`.
        stroke: String,
        /// Stroke as a line of Plover's paper tape, under
        /// [`paper_tape_header`](model::keys::StenoKeyboardLayout::paper_tape_header).
        paper: String,
        /// Change of the translations by the stroke.
        diff: Diff,
        /// Edits and commands to send, at most `{PLOVER:quit}` while output is suspended.
        output: Vec<OutputCommand>,
        /// Edits and commands that the stroke translates to, even while output is suspended.
        translation: Vec<OutputCommand>,
    },
    /// A chord did not form a valid stroke, with a message.
    NotTranslated(String),
    /// The device disconnected, and [`Engine::connect`] must run again.
    #[cfg(not(target_family = "wasm"))]
    Disconnected,
}

/// Request of a `{PLOVER:…}` command for the frontend, as Plover's engine hooks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EngineRequest {
    /// `{PLOVER:quit}`: quit, which works while output is suspended too.
    Quit,
    /// `{PLOVER:lookup}`: open a window to look up the outlines of a text.
    Lookup,
    /// `{PLOVER:add_translation}`: open a window to add an entry to a dictionary.
    AddTranslation,
    /// `{PLOVER:suggestions}`: show the outlines of the last words.
    Suggestions,
    /// `{PLOVER:configure}`: open the settings.
    Configure,
    /// `{PLOVER:focus}`: bring the window to the front.
    Focus,
    /// `{PLOVER:reload_dictionaries}`: read the dictionaries of the profile again, keeping the
    /// translations that undo can erase.
    ReloadDictionaries,
    /// `{PLOVER:reload_config}`: read the configuration file again and apply the profile, keeping
    /// the current one if it fails.
    ReloadConfig,
    /// `{PLOVER:reconnect_machine}`: reconnect to the device and read the dictionaries again.
    ReconnectMachine,
    /// `{PLOVER:set_config:…}`: change settings of the profile, which
    /// [`Setting::from_command`](config::Setting::from_command) reads from the argument.
    SetConfig(String),
}

impl EngineRequest {
    /// Reads the request of an [`OutputCommand::Command`], if it is one, ignoring case as Plover
    /// does, and an argument that it does not take.
    pub fn of(command: &OutputCommand) -> Option<Self> {
        let OutputCommand::Command(command) = command else {
            return None;
        };
        let (name, argument) = command.split_once(':').unwrap_or((command, ""));
        match name.to_lowercase().as_str() {
            "quit" => Some(Self::Quit),
            "lookup" => Some(Self::Lookup),
            "add_translation" => Some(Self::AddTranslation),
            "suggestions" => Some(Self::Suggestions),
            "configure" => Some(Self::Configure),
            "focus" => Some(Self::Focus),
            "reload_dictionaries" => Some(Self::ReloadDictionaries),
            "reload_config" => Some(Self::ReloadConfig),
            "reconnect_machine" => Some(Self::ReconnectMachine),
            "set_config" => Some(Self::SetConfig(argument.to_owned())),
            _ => None,
        }
    }
}

/// Field of a lookup or add-translation window that strokes write into, as in Plover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EntryField {
    /// Outline field: strokes write their steno notation joined by `/`, and only undo and entries
    /// with commands or key combinations translate.
    #[default]
    Outline,
    /// Text field: strokes translate as usual into a fresh text.
    Text,
}

/// Translation state that an [`EntryField`] set aside.
struct SetAside {
    /// Translator of the text typed before.
    translator: Translator,
    /// Formatter of the text typed before.
    formatter: Formatter,
    /// Text of the field before that was formatted but not typed.
    typist: Typist,
    /// Dictionaries, if the field filtered them.
    dicts: Option<Dictionaries>,
}

/// Returns whether an [`EntryField::Outline`] translates entries with an [`Output`]: undo, and
/// those with commands or key combinations.
fn outline_field_translates(Output::String(text): &Output) -> bool {
    let escaped = text.replace("\\\\", "").replace("\\{", "");
    text == "=undo" || escaped.contains("{#") || escaped.contains("{PLOVER:")
}

/// Steno engine that turns the chords of a device into [`EngineCommand`]s.
pub struct Engine {
    /// Dictionaries that translate outlines.
    pub dicts: Dictionaries,
    /// System that has the steno keys.
    pub system: Box<dyn StenoSystem>,
    /// Time to wait after each key typed, for [`output::send`].
    pub key_delay: std::time::Duration,
    /// Keyboard layout to type by, for [`Output::set_layout`](output::Output::set_layout).
    pub keyboard_layout: Option<String>,
    /// Turns the key states of the device into chords.
    chords: ChordDetector,
    /// Logs strokes and translations to a file.
    pub log: StrokeLog,
    /// Turns strokes into translations.
    pub(crate) translator: Translator,
    /// Turns translations into text edits.
    pub formatter: Formatter,
    /// Turns the edits into keys if the system has a program.
    typist: Typist,
    /// Translator and formatter of the text typed before output was suspended, or `None` while
    /// output is enabled.
    suspended: Option<(Translator, Formatter)>,
    /// State from before an [`EntryField`] took the focus, or `None` while none has it.
    set_aside: Option<SetAside>,
    /// Device that [`Engine::connect`] connects to.
    machine: MachineConfig,
    /// Steno keys that the keys of the device press.
    device_keys: DeviceKeys,
    /// Device keys of the last chord.
    last_keys: u64,
    /// How the thread that reads a keyboard as the device treats its keys.
    keyboard: Arc<keyboard::Modes>,
    /// Receives the events of the thread that reads the device, or `None` before one is connected.
    #[cfg(not(target_family = "wasm"))]
    rx: Option<input::DeviceLink>,
    /// Whether another device was picked while one was connected, which [`Engine::poll`] has yet
    /// to report.
    #[cfg(not(target_family = "wasm"))]
    dropped: bool,
    /// Time that [`Engine::poll`] measures key changes from.
    #[cfg(not(target_family = "wasm"))]
    epoch: std::time::Instant,
}

impl Engine {
    /// Creates an [`Engine`] for a [`StenoSystem`], with no dictionaries and no device.
    pub fn new(system: Box<dyn StenoSystem>, mode: ChordMode) -> Self {
        let machine = MachineConfig::default();
        let device_keys = DeviceKeys::of(&*system, machine.machine);
        Self {
            dicts: Dictionaries::default(),
            system,
            key_delay: std::time::Duration::ZERO,
            keyboard_layout: None,
            chords: ChordDetector::new(mode),
            log: StrokeLog::default(),
            translator: Translator::new(),
            formatter: Formatter::new(),
            typist: Typist::default(),
            suspended: None,
            set_aside: None,
            machine,
            last_keys: 0,
            keyboard: Arc::new(keyboard::Modes {
                suppress: AtomicBool::new(device_keys.mask() != 0),
                arpeggiate: AtomicBool::new(mode == ChordMode::Arpeggiate),
                steno: AtomicU64::new(device_keys.mask()),
            }),
            device_keys,
            #[cfg(not(target_family = "wasm"))]
            rx: None,
            #[cfg(not(target_family = "wasm"))]
            dropped: false,
            #[cfg(not(target_family = "wasm"))]
            epoch: std::time::Instant::now(),
        }
    }

    /// Types edits with a backend, by the keyboard layout and with the delay of the settings.
    ///
    /// # Errors
    ///
    /// Returns an [`output::PlatformError`] if there is no such layout, or as [`output::send`]
    /// does.
    pub fn send(
        &self,
        backend: &mut dyn output::Output,
        edits: &[OutputCommand],
    ) -> output::Result<()> {
        backend.set_layout(self.keyboard_layout.as_deref())?;
        output::send(backend, edits, self.key_delay)
    }

    /// Returns whether translations are typed.
    pub fn output_enabled(&self) -> bool {
        self.suspended.is_none()
    }

    /// Resumes or suspends typing, as `{PLOVER:resume}` and `{PLOVER:suspend}` do.
    ///
    /// While output is suspended, strokes are translated afresh so that `{PLOVER:resume}` and
    /// `{PLOVER:toggle}` still work, and resuming brings back the translations from before, which
    /// undo can then erase.
    pub fn set_output(&mut self, enabled: bool) {
        if enabled == self.output_enabled() {
            return;
        }
        match self.suspended.take() {
            Some((translator, formatter)) => {
                self.translator = translator;
                self.formatter = formatter;
            }
            None => {
                let translator = self.translator.take();
                self.suspended = Some((translator, self.formatter.clone()));
                self.formatter.clear();
            }
        }
        self.update_suppress();
    }

    /// Tells the thread that reads a keyboard whether its keys are to reach other applications.
    ///
    /// Without a key that presses a steno key, capturing it would only keep the user from typing.
    fn update_suppress(&self) {
        let suppress = self.output_enabled() && self.device_keys.mask() != 0;
        self.keyboard.suppress.store(suppress, Ordering::Relaxed);
    }

    /// Suspends typing if it is enabled, and resumes it otherwise.
    pub fn toggle_output(&mut self) {
        self.set_output(!self.output_enabled());
    }

    /// Returns when chords are reported.
    pub fn chord_mode(&self) -> ChordMode {
        self.chords.mode()
    }

    /// Changes when chords are reported, dropping the chord in progress.
    pub fn set_chord_mode(&mut self, mode: ChordMode) {
        self.chords.set_mode(mode);
        let arpeggiate = mode == ChordMode::Arpeggiate;
        self.keyboard
            .arpeggiate
            .store(arpeggiate, Ordering::Relaxed);
    }

    /// Returns the device that [`Engine::connect`] connects to.
    pub fn machine(&self) -> &MachineConfig {
        &self.machine
    }

    /// Changes the device that [`Engine::connect`] connects to, dropping the connected one if it is
    /// another, which [`Engine::poll`] reports as [`EngineCommand::Disconnected`].
    ///
    /// The keys of another device press what the system maps them to.
    pub fn set_machine(&mut self, machine: MachineConfig) {
        if self.machine == machine {
            return;
        }
        self.machine = machine;
        self.set_device_keys(DeviceKeys::of(&*self.system, self.machine.machine));
        #[cfg(not(target_family = "wasm"))]
        {
            self.dropped |= self.rx.is_some();
            self.disconnect();
        }
    }

    /// Changes what the keys of the device press, unless they are those of another [`Machine`](input::Machine).
    pub fn set_device_keys(&mut self, keys: DeviceKeys) {
        if keys.machine() != self.machine.machine {
            return;
        }
        self.keyboard.steno.store(keys.mask(), Ordering::Relaxed);
        self.device_keys = keys;
        self.update_suppress();
    }

    /// Returns what the keys of the device press.
    pub fn device_keys(&self) -> &DeviceKeys {
        &self.device_keys
    }

    /// Returns the device keys of the last chord, with their bits.
    pub fn last_keys(&self) -> u64 {
        self.last_keys
    }

    /// Turns double-tap repeat on with a [`Repeat`], or off with `None`.
    pub fn set_repeat(&mut self, repeat: Option<Repeat>) {
        self.chords.set_repeat(repeat);
    }

    /// Returns why the strokes or translations could not be logged, once.
    pub fn take_log_error(&mut self) -> Option<String> {
        self.log.take_error()
    }

    /// Changes how many strokes undo can erase at least.
    pub fn set_undo_levels(&mut self, levels: usize) {
        self.translator.undo_levels = levels;
        if let Some((translator, _)) = &mut self.suspended {
            translator.undo_levels = levels;
        }
        if let Some(set_aside) = &mut self.set_aside {
            set_aside.translator.undo_levels = levels;
        }
    }

    /// Applies [`FormatOptions`] to the output from now on, while typing or suspended.
    ///
    /// An [`EntryField`] in focus keeps its own.
    pub fn set_format_options(&mut self, options: FormatOptions) {
        match &mut self.set_aside {
            Some(set_aside) => set_aside.formatter.options = options,
            None => self.formatter.options = options,
        }
        if let Some((_, formatter)) = &mut self.suspended {
            formatter.options = options;
        }
    }

    /// Gives an [`EntryField`] the focus, or takes it back with `None`, as Plover does while its
    /// lookup and add-translation windows are open.
    ///
    /// The field translates strokes afresh, starting attached and uncapitalized, and the text
    /// typed before comes back with its translations when the focus does.
    pub fn focus_entry(&mut self, field: Option<EntryField>) {
        if let Some(set_aside) = self.set_aside.take() {
            self.translator = set_aside.translator;
            self.formatter = set_aside.formatter;
            self.typist = set_aside.typist;
            if let Some(dicts) = set_aside.dicts {
                self.dicts = dicts;
            }
        }
        let Some(field) = field else {
            return;
        };
        let mut formatter = Formatter::new();
        formatter.options.start_attached = true;
        let dicts = match field {
            EntryField::Outline => {
                formatter.space = "/".to_owned();
                let filtered = self.dicts.retain(outline_field_translates);
                Some(std::mem::replace(&mut self.dicts, filtered))
            }
            EntryField::Text => None,
        };
        let translator = self.translator.take();
        self.translator.accepts =
            (field == EntryField::Outline).then_some(outline_field_translates);
        self.set_aside = Some(SetAside {
            translator,
            formatter: std::mem::replace(&mut self.formatter, formatter),
            typist: std::mem::take(&mut self.typist),
            dicts,
        });
    }

    /// Returns the [`Dictionaries`] as loaded, not as an [`EntryField`] filters them.
    pub fn dictionaries(&self) -> &Dictionaries {
        match &self.set_aside {
            Some(SetAside {
                dicts: Some(dicts), ..
            }) => dicts,
            _ => &self.dicts,
        }
    }

    /// Returns what an add-translation window starts with, as in Plover: the last stroke as an
    /// outline if no dictionary translates it, or else the last word as a text.
    pub fn last_entry(&self) -> Option<(EntryField, String)> {
        let translations = self.translator.translations();
        match translations.iter().rev().find(|t| t.has_undo()) {
            Some(t) if t.output.is_none() => Some((EntryField::Outline, t.outline.to_string())),
            _ => Some((EntryField::Text, self.formatter.last_word()?.to_owned())),
        }
    }

    /// Describes what the dictionaries map an outline and a text to, for an add-translation window.
    ///
    /// The description of an invalid outline or a blank text is empty.
    pub fn describe_entry(&self, outline: &str, text: &str) -> (String, String) {
        let dicts = self.dictionaries();
        let outline_info = match self.parse_outline(outline) {
            None => String::new(),
            Some(parsed) => match dicts.get(&parsed).as_deref() {
                Some(Output::String(t)) => format!("{parsed} maps to {t}"),
                None => format!("{parsed} is not mapped in any dictionary"),
            },
        };
        let text = text.trim();
        if text.is_empty() {
            return (outline_info, String::new());
        }
        let mut found = dicts
            .reverse_lookup(&Output::String(text.to_owned()))
            .into_iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        found.sort();
        found.extend(self.program_outlines(text).iter().map(ToString::to_string));
        let text_info = if found.is_empty() {
            format!("{text} is not in the dictionary")
        } else {
            format!("{text} is mapped to: {}", found.join(", "))
        };
        (outline_info, text_info)
    }

    /// Finds the outlines that write a text, or the text that an outline writes, depending on the
    /// field that it was typed into.
    pub fn look_up(&self, field: EntryField, typed: &str) -> Vec<Suggestion> {
        let dicts = self.dictionaries();
        if field == EntryField::Text {
            let mut found = suggestions::find(dicts, typed);
            let outlines = self.program_outlines(typed);
            if !outlines.is_empty() {
                found.push(Suggestion {
                    text: typed.trim().to_owned(),
                    outlines,
                });
            }
            return found;
        }
        let written = self.parse_outline(typed).and_then(|outline| {
            let Output::String(text) = dicts.get(&outline)?.into_owned();
            Some(Suggestion {
                text,
                outlines: vec![outline],
            })
        });
        written.into_iter().collect()
    }

    /// Finds the outlines that write a text with the program of the system, if it has one.
    fn program_outlines(&self, text: &str) -> Vec<Outline> {
        let text = text.trim();
        match self.system.program() {
            Some(program) if !text.is_empty() => program.look_up(text),
            _ => Vec::new(),
        }
    }

    /// Reads an outline typed in an add-translation window, with strokes separated by `/` or
    /// spaces, in the notation of the system.
    ///
    /// Returns `None` if there is no stroke or one does not parse.
    pub fn parse_outline(&self, text: &str) -> Option<Outline> {
        Outline::parse(text, self.system.keyboard())
    }

    /// Maps an [`Outline`] to an [`Output`] in one of the [`Dictionaries`], by its index, so that
    /// strokes translate to it at once.
    ///
    /// Saving it to a file is up to the caller.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at the index.
    pub fn add_entry(&mut self, index: usize, outline: Outline, output: Output) {
        self.dictionaries_mut().stack[index].insert(outline, output);
    }

    /// Returns the [`Dictionaries`] as loaded, not as an [`EntryField`] filters them.
    fn dictionaries_mut(&mut self) -> &mut Dictionaries {
        match &mut self.set_aside {
            Some(SetAside {
                dicts: Some(dicts), ..
            }) => dicts,
            _ => &mut self.dicts,
        }
    }

    /// Writes entries to one of the [`Dictionaries`], by its index, or removes them from it.
    ///
    /// Saving them to its file is up to the caller.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at the index.
    pub fn edit_entries(&mut self, index: usize, changes: Vec<EntryChange>) {
        for (outline, output) in changes {
            match output {
                Some(output) => self.add_entry(index, outline, output),
                None => {
                    self.dictionaries_mut().stack[index].remove(&outline);
                }
            }
        }
    }

    /// Enables or disables one of the [`Dictionaries`], by its index, as checking a dictionary in
    /// Plover's list does.
    ///
    /// Saving it to the configuration is up to the caller.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at the index.
    pub fn set_dictionary_enabled(&mut self, index: usize, enabled: bool) {
        self.dicts.stack[index].enabled = enabled;
        if let Some(SetAside {
            dicts: Some(dicts), ..
        }) = &mut self.set_aside
        {
            dicts.stack[index].enabled = enabled;
        }
    }

    /// Inserts a dictionary at an index of the [`Dictionaries`], moving the ones from there on.
    ///
    /// # Panics
    ///
    /// Panics if the index is past the end.
    pub fn insert_dictionary(&mut self, index: usize, dict: StenoDictionary) {
        if let Some(SetAside {
            dicts: Some(loaded),
            ..
        }) = &mut self.set_aside
        {
            let filtered = dict.retain(outline_field_translates);
            self.dicts.stack.insert(index, filtered);
            loaded.stack.insert(index, dict);
        } else {
            self.dicts.stack.insert(index, dict);
        }
    }

    /// Removes one of the [`Dictionaries`], by its index.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at the index.
    pub fn remove_dictionary(&mut self, index: usize) {
        self.dicts.stack.remove(index);
        if let Some(SetAside {
            dicts: Some(dicts), ..
        }) = &mut self.set_aside
        {
            dicts.stack.remove(index);
        }
    }

    /// Moves one of the [`Dictionaries`] to another index, which decides which one takes
    /// precedence.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at either index.
    pub fn move_dictionary(&mut self, from: usize, to: usize) {
        let dict = self.dicts.stack.remove(from);
        self.dicts.stack.insert(to, dict);
        if let Some(SetAside {
            dicts: Some(dicts), ..
        }) = &mut self.set_aside
        {
            let dict = dicts.stack.remove(from);
            dicts.stack.insert(to, dict);
        }
    }

    /// Replaces the [`Dictionaries`], keeping the translations that undo can erase, as Plover
    /// does when it reloads them.
    pub fn set_dictionaries(&mut self, dicts: Dictionaries) {
        match &mut self.set_aside {
            Some(SetAside {
                dicts: Some(loaded),
                ..
            }) => {
                self.dicts = dicts.retain(outline_field_translates);
                *loaded = dicts;
            }
            _ => self.dicts = dicts,
        }
    }

    /// Drops the device, so that [`Engine::poll`] reports nothing until [`Engine::connect`] runs
    /// again, and the chord in progress.
    #[cfg(not(target_family = "wasm"))]
    pub fn disconnect(&mut self) {
        self.rx = None;
        self.chords.reset();
    }

    /// Switches to a [`StenoSystem`] and its [`Dictionaries`], keeping the device connected.
    ///
    /// The chord in progress and the translations that undo could erase are dropped, as on
    /// [`Engine::connect`], and an [`EntryField`] loses the focus.
    pub fn set_system(&mut self, system: Box<dyn StenoSystem>, dicts: Dictionaries) {
        self.focus_entry(None);
        self.system = system;
        self.set_device_keys(DeviceKeys::of(&*self.system, self.machine.machine));
        self.dicts = dicts;
        self.chords.reset();
        self.forget_text();
        // It means nothing to the program of another system.
        self.translator.mode = Value::Null;
        if let Some((translator, _)) = &mut self.suspended {
            translator.mode = Value::Null;
        }
    }

    /// Connects to the [`machine`](Self::machine), dropping the translations that undo could erase.
    ///
    /// # Errors
    ///
    /// Returns an [`input::ConnectError`] if the device is not found or cannot be used.
    #[cfg(not(target_family = "wasm"))]
    pub fn connect(&mut self, hid: &mut hidapi::HidApi) -> Result<(), input::ConnectError> {
        // Two links to one device would compete for it.
        self.rx = None;
        let link = input::connect(&self.machine, hid, &self.keyboard)?;
        self.attach(link);
        Ok(())
    }

    /// Returns the connected device, if any.
    #[cfg(not(target_family = "wasm"))]
    pub fn device(&self) -> Option<&input::DeviceInfo> {
        self.rx.as_ref().map(input::DeviceLink::device)
    }

    /// Reads the events of a [`input::DeviceLink`] from now on.
    #[cfg(not(target_family = "wasm"))]
    fn attach(&mut self, link: input::DeviceLink) {
        self.chords.reset();
        self.forget_text();
        self.dropped = false;
        self.rx = Some(link);
    }

    /// Forgets the translations and the text typed before, so that undo cannot erase them.
    fn forget_text(&mut self) {
        self.translator.clear();
        self.formatter.clear();
        self.typist = Typist::default();
        if let Some((translator, formatter)) = &mut self.suspended {
            translator.clear();
            formatter.clear();
        }
    }

    /// Translates and formats a [`Stroke`].
    pub fn translate(&mut self, stroke: Stroke) -> (Diff, Vec<OutputCommand>) {
        let diff = self
            .translator
            .translate(stroke, self.system.as_ref(), &self.dicts);
        if diff.undone.is_empty() && diff.done.is_empty() {
            return (diff, Vec::new());
        }
        let translations = self.translator.translations_mut();
        let output = self.formatter.format(
            &diff.undone,
            translations,
            diff.done.len(),
            self.system.spelling(),
        );
        (diff, output)
    }

    /// Translates a [`Stroke`] like [`Engine::translate`], and returns the edits to type.
    ///
    /// The engine runs the commands `resume`, `suspend` and `toggle` of `{PLOVER:…}` itself, after
    /// the edits before them. A stroke made while output is suspended types nothing.
    pub fn stroke(&mut self, stroke: Stroke) -> (Diff, Vec<OutputCommand>) {
        let (diff, translation) = self.translate(stroke);
        (diff, self.run_translation(translation))
    }

    /// Runs the commands of a translation that are for the engine, and returns the edits to type.
    fn run_translation(&mut self, translation: Vec<OutputCommand>) -> Vec<OutputCommand> {
        let was_enabled = self.output_enabled();
        let mut enabled = was_enabled;
        let mut output = Vec::new();
        let mut quit = Vec::new();
        for command in translation {
            if let OutputCommand::Command(c) = &command {
                let name = c.split(':').next().unwrap_or_default().to_lowercase();
                match name.as_str() {
                    "resume" => enabled = true,
                    "toggle" => enabled = !enabled,
                    "suspend" if enabled => enabled = false,
                    "quit" => quit.push(command),
                    _ if enabled => output.push(command),
                    _ => {}
                }
            } else if enabled {
                output.push(command);
            }
        }
        if !was_enabled {
            output.clear();
        } else if let Some(program) = self.system.program()
            && self.translator.accepts.is_none()
        {
            output = self.typist.render(program, &self.translator.mode, output);
        }
        output.extend(quit);
        self.set_output(enabled);
        output
    }

    /// Runs a command sent from outside, such as `lookup` for `{PLOVER:lookup}`, and returns what
    /// it asks of the frontend.
    ///
    /// It runs while output is suspended too, as in Plover. An unknown one is skipped with a
    /// warning.
    pub fn run_command(&mut self, command: &str) -> Option<EngineRequest> {
        match command.to_lowercase().as_str() {
            "resume" => self.set_output(true),
            "suspend" => self.set_output(false),
            "toggle" => self.toggle_output(),
            _ => {
                let request = EngineRequest::of(&OutputCommand::Command(command.to_owned()));
                if request.is_none() {
                    log::warn!("unknown command {command:?}");
                }
                return request;
            }
        }
        None
    }

    /// Finds the outlines of the last words, as Plover's suggestions window lists them after a
    /// stroke that wrote text: of the last ten words together, then the last nine and so on.
    ///
    /// The last word comes without outlines if there are none at all.
    pub fn suggest(&self) -> Vec<Suggestion> {
        let words = self.formatter.last_words(SUGGESTED_WORDS);
        let mut found = Vec::new();
        for i in 0..words.len() {
            found.extend(suggestions::find(self.dictionaries(), &words[i..].concat()));
        }
        if found.is_empty() {
            found.extend(words.last().map(|word| Suggestion {
                text: word.clone(),
                outlines: Vec::new(),
            }));
        }
        found
    }

    /// Takes the keys held on the device at a time, as a duration since any fixed point, and
    /// reports the stroke of a complete chord.
    ///
    /// Returns `None` while a chord is still in progress.
    pub fn update_keys(
        &mut self,
        held: plover_hid::Bitmask,
        now: std::time::Duration,
    ) -> Option<EngineCommand> {
        let bits = self.chords.update(held.0, now)?;
        Some(self.chord(bits))
    }

    /// Reports the held chord again if double-tap repeat makes it due at a time, measured as in
    /// [`Engine::update_keys`].
    pub fn update_repeat(&mut self, now: std::time::Duration) -> Option<EngineCommand> {
        let bits = self.chords.update_repeat(now)?;
        Some(self.chord(bits))
    }

    /// Strokes the keys of a chord.
    fn chord(&mut self, bits: u64) -> EngineCommand {
        self.last_keys = bits;
        let keys = self.device_keys.pressed(bits);
        let kbd = self.system.keyboard();
        let Some(stroke) = kbd.stroke_from_keys(&keys).filter(|s| !s.is_empty()) else {
            return EngineCommand::NotTranslated(format!("no stroke for keys {keys:?}"));
        };
        self.report_stroke(stroke)
    }

    /// Translates a [`Stroke`] like [`Engine::stroke`], and reports it as one made on the device.
    pub fn report_stroke(&mut self, stroke: Stroke) -> EngineCommand {
        let kbd = self.system.keyboard();
        let notation = kbd.canoncial_from_stroke(stroke);
        let paper = kbd.paper_tape(stroke);
        let (diff, translation) = self.translate(stroke);
        let output = self.run_translation(translation.clone());
        self.log.log(self.system.keyboard(), stroke, &diff);
        EngineCommand::Translated {
            stroke: notation,
            paper,
            diff,
            output,
            translation,
        }
    }

    /// Drains the pending events of the device into [`EngineCommand`]s.
    ///
    /// Returns no commands before a device is connected.
    #[cfg(not(target_family = "wasm"))]
    pub fn poll(&mut self) -> Vec<EngineCommand> {
        if std::mem::take(&mut self.dropped) {
            return vec![EngineCommand::Disconnected];
        }
        let events = match &self.rx {
            Some(rx) => rx.try_iter().collect::<Vec<_>>(),
            None => return Vec::new(),
        };

        let mut commands = Vec::new();
        let now = self.epoch.elapsed();

        for event in events {
            match event {
                input::DeviceEvent::Keys(held) => commands.extend(self.update_keys(held, now)),
                input::DeviceEvent::Chord(keys) => commands.push(self.chord(keys.0)),
                input::DeviceEvent::Disconnected => {
                    self.rx = None;
                    commands.push(EngineCommand::Disconnected);
                    return commands;
                }
            }
        }
        commands.extend(self.update_repeat(now));

        commands
    }
}
