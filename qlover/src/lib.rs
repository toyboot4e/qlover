//! A stenography engine in Rust.
//!
//! Most of the content was learnt from the [Plover] engine.
//!
//! Throughout this library, we denote time complexity of functions with [big O notation].
//!
//! [big O notation]: https://en.wikipedia.org/wiki/Big_O_notation
//! [Plover]: https://github.com/openstenoproject/plover

#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod action;
pub mod cli;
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
        Inputs, Machine,
        chord::{ChordDetector, ChordMode, Repeat},
        keyboard, plover_hid,
    },
    model::{
        dictionary::{Dictionaries, EntryChange, Outline, Output, StenoDictionary, Untypable},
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
    /// A device disconnected, which [`Engine::connect`] connects to once it is there again.
    #[cfg(not(target_family = "wasm"))]
    Disconnected(input::DeviceInfo),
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

/// Device that an [`Engine`] reads.
#[cfg(not(target_family = "wasm"))]
struct Connection {
    /// Receives the events of the thread that reads the device.
    link: input::DeviceLink,
    /// Turns the key states of the device into chords.
    chords: ChordDetector,
    /// Whether a stroke came.
    heard: bool,
}

#[cfg(not(target_family = "wasm"))]
impl Connection {
    /// Returns what is known of the device.
    fn state(&self) -> input::DeviceState {
        if self.link.device().machine.is_serial() && !self.heard {
            input::DeviceState::Silent
        } else {
            input::DeviceState::Connected
        }
    }
}

/// What [`Engine::send`] could not do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Missing {
    /// Keys that the keyboard layout lacks.
    pub keys: Vec<output::Key>,
    /// Actions that are not defined on this platform.
    pub actions: Vec<String>,
}

impl Missing {
    /// Describes what could not be done, or returns `None` if nothing.
    pub fn describe(&self) -> Option<String> {
        let actions = (!self.actions.is_empty()).then(|| {
            let names = self.actions.iter().map(|name| format!("{{@{name}}}"));
            format!(
                "cannot do {}: no such action here",
                names.collect::<Vec<_>>().join(" ")
            )
        });
        let parts = [output::describe_missing(&self.keys), actions];
        let parts = parts.into_iter().flatten().collect::<Vec<_>>();
        (!parts.is_empty()).then(|| parts.join("; "))
    }
}

/// Steno engine that turns the chords of devices into [`EngineCommand`]s.
pub struct Engine {
    /// Dictionaries that translate outlines.
    pub dicts: Dictionaries,
    /// System that has the steno keys.
    pub system: Box<dyn StenoSystem>,
    /// Time to wait after each key typed, for [`output::send`].
    pub key_delay: std::time::Duration,
    /// Keyboard layout to type by, for [`Output::set_layout`](output::Output::set_layout).
    pub keyboard_layout: Option<String>,
    /// Whether to type characters without a key by their code points, for
    /// [`Output::set_unicode_input`](output::Output::set_unicode_input).
    pub unicode_input: bool,
    /// What `{@name}` does, by the names of the actions.
    actions: action::Actions,
    /// Keys that [`Engine::send`] told as missing since the keyboard layout changed.
    missing_keys: Vec<output::Key>,
    /// Actions that [`Engine::send`] told as missing since the actions changed.
    missing_actions: Vec<String>,
    /// Whether [`Engine::count_untypable`] has yet to count for the dictionaries, the layout and
    /// the actions.
    pub(crate) untypable_is_stale: bool,
    /// Turns the key states of [`Engine::update_keys`] into chords.
    ///
    /// Each device read by the engine has its own, with the same settings.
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
    /// Devices that [`Engine::connect`] connects to.
    inputs: Inputs,
    /// Steno keys that the keys of each kind of device press.
    device_keys: [DeviceKeys; Machine::ALL.len()],
    /// Device keys of the last chord.
    last_keys: Option<(Machine, u64)>,
    /// How the thread that reads the keyboard treats its keys.
    keyboard: Arc<keyboard::Modes>,
    /// Devices that are read.
    #[cfg(not(target_family = "wasm"))]
    connections: Vec<Connection>,
    /// Devices found by the last [`Engine::connect`], with what became of them since.
    #[cfg(not(target_family = "wasm"))]
    devices: Vec<input::DeviceStatus>,
    /// Devices that the engine dropped, which [`Engine::poll`] has yet to report.
    #[cfg(not(target_family = "wasm"))]
    dropped: Vec<input::DeviceInfo>,
    /// Time that [`Engine::poll`] measures key changes from.
    #[cfg(not(target_family = "wasm"))]
    epoch: std::time::Instant,
}

impl Engine {
    /// Creates an [`Engine`] for a [`StenoSystem`], with no dictionaries and no device.
    pub fn new(system: Box<dyn StenoSystem>, mode: ChordMode) -> Self {
        let device_keys = Machine::ALL.map(|machine| DeviceKeys::of(&*system, machine));
        let steno = device_keys[Machine::Keyboard as usize].mask();
        Self {
            dicts: Dictionaries::default(),
            system,
            key_delay: std::time::Duration::ZERO,
            keyboard_layout: None,
            unicode_input: false,
            actions: action::Actions::new(),
            missing_keys: Vec::new(),
            missing_actions: Vec::new(),
            untypable_is_stale: true,
            chords: ChordDetector::new(mode),
            log: StrokeLog::default(),
            translator: Translator::new(),
            formatter: Formatter::new(),
            typist: Typist::default(),
            suspended: None,
            set_aside: None,
            inputs: Inputs::default(),
            last_keys: None,
            keyboard: Arc::new(keyboard::Modes {
                suppress: AtomicBool::new(steno != 0),
                arpeggiate: AtomicBool::new(mode == ChordMode::Arpeggiate),
                steno: AtomicU64::new(steno),
            }),
            device_keys,
            #[cfg(not(target_family = "wasm"))]
            connections: Vec::new(),
            #[cfg(not(target_family = "wasm"))]
            devices: Vec::new(),
            #[cfg(not(target_family = "wasm"))]
            dropped: Vec::new(),
            #[cfg(not(target_family = "wasm"))]
            epoch: std::time::Instant::now(),
        }
    }

    /// Types edits with a backend, by the keyboard layout and with the delay of the settings, and
    /// does their actions in turn.
    ///
    /// Returns the keys that the layout lacks, but each only once until the layout changes, and the
    /// actions that are not defined on this platform, each once until the actions change.
    /// [`Key::Press`](output::Key::Press) is returned as [`Key::Char`](output::Key::Char). A program
    /// of an action that does not start is skipped with a warning.
    ///
    /// # Errors
    ///
    /// Returns an [`output::PlatformError`] if there is no such layout, or as [`output::send`]
    /// does.
    pub fn send(
        &mut self,
        backend: &mut dyn output::Output,
        edits: &[OutputCommand],
    ) -> output::Result<Missing> {
        self.configure(backend)?;
        let mut missing = Vec::new();
        let mut actions = Vec::new();
        let is_action = |edit: &OutputCommand| matches!(edit, OutputCommand::Action(_));
        for part in edits.split_inclusive(is_action) {
            missing.extend(output::send(backend, part, self.key_delay)?);
            if let Some(OutputCommand::Action(name)) = part.last() {
                match self.act(backend, name)? {
                    Some(keys) => missing.extend(keys),
                    None if !self.missing_actions.contains(name) => {
                        self.missing_actions.push(name.clone());
                        actions.push(name.clone());
                    }
                    None => {}
                }
            }
        }
        let told = &mut self.missing_keys;
        let first = told.len();
        for key in missing {
            let key = match key {
                output::Key::Press(c) => output::Key::Char(c),
                key => key,
            };
            if !told.contains(&key) {
                told.push(key);
            }
        }
        Ok(Missing {
            keys: told[first..].to_vec(),
            actions,
        })
    }

    /// Does an action by its name, and returns the keys that the backend cannot type, or `None` if
    /// there is no such action.
    fn act(
        &self,
        backend: &mut dyn output::Output,
        name: &str,
    ) -> output::Result<Option<Vec<output::Key>>> {
        match self.actions.get(name) {
            Some(action::Action::Keys(keys)) => {
                output::tap(backend, keys, self.key_delay).map(Some)
            }
            #[cfg(not(target_family = "wasm"))]
            Some(action::Action::Run(command)) => {
                if let [program, args @ ..] = command.as_slice()
                    && let Err(e) = action::run(program, args)
                {
                    log::warn!("skipping action {name:?}: cannot run {program}: {e}");
                }
                Ok(Some(Vec::new()))
            }
            #[cfg(target_family = "wasm")]
            Some(action::Action::Run(_)) => Ok(Some(Vec::new())),
            None => Ok(None),
        }
    }

    /// Sets what `{@name}` does.
    ///
    /// If that changes, [`Engine::count_untypable`] counts again, and [`Engine::send`] tells again
    /// of the actions that are not defined.
    pub fn set_actions(&mut self, actions: action::Actions) {
        if self.actions != actions {
            self.actions = actions;
            self.missing_actions.clear();
            self.untypable_is_stale = true;
        }
    }

    /// Sets how a backend types, by the settings.
    fn configure(&mut self, backend: &mut dyn output::Output) -> output::Result<()> {
        backend.set_unicode_input(self.unicode_input);
        if backend.set_layout(self.keyboard_layout.as_deref())? {
            self.missing_keys.clear();
            self.untypable_is_stale = true;
        }
        Ok(())
    }

    /// Counts the entries of each dictionary that a backend lacks keys for, by the keyboard layout
    /// of the settings, or that do actions not defined on this platform.
    ///
    /// Returns `None` if nothing changed since the last time. Characters count for nothing if the
    /// backend types any character, or if there is no such layout.
    pub fn count_untypable(
        &mut self,
        backend: &mut dyn output::Output,
    ) -> Option<Vec<Option<Untypable>>> {
        if !self.untypable_is_stale {
            return None;
        }
        let configured = self.configure(backend);
        self.untypable_is_stale = false;
        let chars = configured.ok().and_then(|()| backend.layout_chars());
        let has_key = |c| chars.as_ref().is_none_or(|chars| chars.contains(c));
        let has_action = |name: &str| self.actions.contains_key(name);
        let dicts = self.dictionaries().stack.iter();
        Some(dicts.map(|d| d.untypable(has_key, has_action)).collect())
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
        let suppress = self.output_enabled() && self.device_keys(Machine::Keyboard).mask() != 0;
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
        #[cfg(not(target_family = "wasm"))]
        for connection in &mut self.connections {
            connection.chords.set_mode(mode);
        }
        let arpeggiate = mode == ChordMode::Arpeggiate;
        self.keyboard
            .arpeggiate
            .store(arpeggiate, Ordering::Relaxed);
    }

    /// Returns the devices that [`Engine::connect`] connects to.
    pub fn inputs(&self) -> &Inputs {
        &self.inputs
    }

    /// Changes the devices that [`Engine::connect`] connects to, dropping those that are not among
    /// them anymore, which [`Engine::poll`] reports as [`EngineCommand::Disconnected`].
    ///
    /// Those at serial ports are dropped too if the speed changes, to be opened again.
    pub fn set_inputs(&mut self, inputs: Inputs) {
        #[cfg(not(target_family = "wasm"))]
        let same_speed = self.inputs.baud_rate == inputs.baud_rate;
        self.inputs = inputs;
        #[cfg(not(target_family = "wasm"))]
        {
            let inputs = &self.inputs;
            self.connections.retain(|connection| {
                let device = connection.link.device();
                let keep = inputs.has(device) && (same_speed || !device.machine.is_serial());
                if !keep {
                    self.dropped.push(device.clone());
                }
                keep
            });
            for status in &mut self.devices {
                if !inputs.has(&status.device) {
                    status.state = input::DeviceState::Off;
                }
            }
        }
    }

    /// Changes what the keys of a kind of device press.
    pub fn set_device_keys(&mut self, keys: DeviceKeys) {
        if keys.machine() == Machine::Keyboard {
            self.keyboard.steno.store(keys.mask(), Ordering::Relaxed);
        }
        let machine = keys.machine();
        self.device_keys[machine as usize] = keys;
        self.update_suppress();
    }

    /// Returns what the keys of a kind of device press.
    pub fn device_keys(&self, machine: Machine) -> &DeviceKeys {
        &self.device_keys[machine as usize]
    }

    /// Returns the device keys of the last chord, with their bits.
    pub fn last_keys(&self) -> Option<(Machine, u64)> {
        self.last_keys
    }

    /// Turns double-tap repeat on with a [`Repeat`], or off with `None`.
    pub fn set_repeat(&mut self, repeat: Option<Repeat>) {
        self.chords.set_repeat(repeat);
        #[cfg(not(target_family = "wasm"))]
        for connection in &mut self.connections {
            connection.chords.set_repeat(repeat);
        }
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

    /// Drops the devices and the chords in progress, which [`Engine::poll`] reports as
    /// [`EngineCommand::Disconnected`].
    ///
    /// [`Engine::connect`] connects to them again.
    #[cfg(not(target_family = "wasm"))]
    pub fn disconnect(&mut self) {
        self.chords.reset();
        let dropped = self.connections.drain(..);
        self.dropped
            .extend(dropped.map(|connection| connection.link.device().clone()));
        self.devices.clear();
    }

    /// Forgets the chords in progress.
    fn reset_chords(&mut self) {
        self.chords.reset();
        #[cfg(not(target_family = "wasm"))]
        for connection in &mut self.connections {
            connection.chords.reset();
        }
    }

    /// Switches to a [`StenoSystem`] and its [`Dictionaries`], keeping the devices connected.
    ///
    /// The chord in progress and the translations that undo could erase are dropped, and an
    /// [`EntryField`] loses the focus.
    pub fn set_system(&mut self, system: Box<dyn StenoSystem>, dicts: Dictionaries) {
        self.focus_entry(None);
        self.system = system;
        for machine in Machine::ALL {
            self.set_device_keys(DeviceKeys::of(&*self.system, machine));
        }
        self.dicts = dicts;
        self.reset_chords();
        self.forget_text();
        // The mode means nothing to the program of another system.
        self.translator.mode = Value::Null;
        if let Some((translator, _)) = &mut self.suspended {
            translator.mode = Value::Null;
        }
    }

    /// Connects to the devices of [`inputs`](Self::inputs) that are plugged in and not connected yet.
    ///
    /// Returns those that connected, and why others cannot be used, once for each reason. The
    /// translations and the devices already connected stay, so that it can run every now and then.
    #[cfg(not(target_family = "wasm"))]
    pub fn connect(
        &mut self,
        hid: &mut hidapi::HidApi,
    ) -> Vec<Result<input::DeviceInfo, input::ConnectError>> {
        let plugged = input::devices(hid, self.inputs.serial);
        let keyboard = Arc::clone(&self.keyboard);
        let baud_rate = self.inputs.baud_rate;
        self.connect_among(plugged, |device| {
            input::open(device, hid, &keyboard, baud_rate)
        })
    }

    /// Connects to devices as [`Engine::connect`] does, given those plugged in and how to open one.
    #[cfg(not(target_family = "wasm"))]
    fn connect_among(
        &mut self,
        mut found: Vec<input::DeviceInfo>,
        mut open: impl FnMut(&input::DeviceInfo) -> Result<input::DeviceLink, input::ConnectError>,
    ) -> Vec<Result<input::DeviceInfo, input::ConnectError>> {
        use input::{ConnectError, DeviceInfo, DeviceState, DeviceStatus};

        // Ports of other buses than USB are not among those found, and neither is a device that
        // was unplugged before its thread noticed.
        let others = [DeviceInfo::keyboard()]
            .into_iter()
            .chain(self.connections.iter().map(|c| c.link.device().clone()))
            .chain(self.inputs.serial.into_iter().flat_map(|machine| {
                let ports = self.inputs.serial_ports.iter();
                ports.map(move |port| DeviceInfo::serial_port(machine, port))
            }));
        for device in others {
            if !found.iter().any(|d| d.is_same(&device)) {
                found.push(device);
            }
        }
        found.sort_by_key(|device| match device.machine {
            Machine::PloverHid => 0,
            Machine::Keyboard => 1,
            _ => 2,
        });

        let mut news = Vec::new();
        let mut devices = Vec::<DeviceStatus>::new();
        for device in found {
            if devices.iter().any(|d| d.device.is_same(&device)) {
                continue;
            }
            let state = if let Some(connection) = self.connection(&device) {
                connection.state()
            } else if !self.inputs.has(&device) {
                DeviceState::Off
            } else {
                match open(&device) {
                    Ok(link) => {
                        news.push(Ok(device.clone()));
                        self.attach(link)
                    }
                    Err(ConnectError::NotFound) => DeviceState::Missing,
                    Err(e) => {
                        let last = self.devices.iter().find(|d| d.device.is_same(&device));
                        if last.and_then(DeviceStatus::error) != Some(&e) {
                            news.push(Err(e.clone()));
                        }
                        DeviceState::Failed(e)
                    }
                }
            };
            devices.push(DeviceStatus { device, state });
        }
        self.devices = devices;
        news
    }

    /// Returns the connection to a device, if there is one.
    #[cfg(not(target_family = "wasm"))]
    fn connection(&self, device: &input::DeviceInfo) -> Option<&Connection> {
        self.connections
            .iter()
            .find(|connection| connection.link.device().is_same(device))
    }

    /// Returns the devices that are plugged in or to be read, as of the last [`Engine::connect`],
    /// with what [`Engine::poll`] learnt since.
    #[cfg(not(target_family = "wasm"))]
    pub fn devices(&self) -> &[input::DeviceStatus] {
        &self.devices
    }

    /// Reads the events of a [`input::DeviceLink`] from now on, and returns the state of the
    /// device.
    #[cfg(not(target_family = "wasm"))]
    fn attach(&mut self, link: input::DeviceLink) -> input::DeviceState {
        let mut chords = ChordDetector::new(self.chords.mode());
        chords.set_repeat(self.chords.repeat());
        let connection = Connection {
            link,
            chords,
            heard: false,
        };
        let state = connection.state();
        self.connections.push(connection);
        state
    }

    /// Records what became of a device.
    #[cfg(not(target_family = "wasm"))]
    fn set_state(&mut self, device: &input::DeviceInfo, state: input::DeviceState) {
        if let Some(status) = self.devices.iter_mut().find(|d| d.device.is_same(device)) {
            status.state = state;
        }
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

    /// Takes the keys held on a Plover HID device at a time, as a duration since any fixed point,
    /// and reports the stroke of a complete chord.
    ///
    /// It is for a caller that reads the device itself, besides those of [`Engine::connect`].
    /// Returns `None` while a chord is still in progress.
    pub fn update_keys(
        &mut self,
        held: plover_hid::Bitmask,
        now: std::time::Duration,
    ) -> Option<EngineCommand> {
        let bits = self.chords.update(held.0, now)?;
        Some(self.chord(Machine::PloverHid, bits))
    }

    /// Reports the held chord again if double-tap repeat makes it due at a time, measured as in
    /// [`Engine::update_keys`].
    pub fn update_repeat(&mut self, now: std::time::Duration) -> Option<EngineCommand> {
        let bits = self.chords.update_repeat(now)?;
        Some(self.chord(Machine::PloverHid, bits))
    }

    /// Strokes the keys of a chord on a kind of device.
    fn chord(&mut self, machine: Machine, bits: u64) -> EngineCommand {
        self.last_keys = Some((machine, bits));
        let keys = self.device_keys(machine).pressed(bits);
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

    /// Drains the pending events of the devices into [`EngineCommand`]s.
    ///
    /// Returns no commands before a device is connected.
    #[cfg(not(target_family = "wasm"))]
    pub fn poll(&mut self) -> Vec<EngineCommand> {
        use input::{DeviceEvent, DeviceState};

        let dropped = std::mem::take(&mut self.dropped).into_iter();
        let mut commands = dropped.map(EngineCommand::Disconnected).collect::<Vec<_>>();
        let now = self.epoch.elapsed();
        let mut i = 0;
        while let Some(connection) = self.connections.get_mut(i) {
            let device = connection.link.device().clone();
            let mut connected = true;
            let mut chords = Vec::new();
            for event in connection.link.try_iter() {
                match event {
                    DeviceEvent::Keys(held) => chords.extend(connection.chords.update(held.0, now)),
                    DeviceEvent::Chord(keys) => chords.push(keys.0),
                    DeviceEvent::Disconnected => {
                        connected = false;
                        break;
                    }
                }
            }
            if connected {
                chords.extend(connection.chords.update_repeat(now));
            }
            if !chords.is_empty() && !connection.heard {
                connection.heard = true;
                let state = connection.state();
                self.set_state(&device, state);
            }
            commands.extend(
                chords
                    .into_iter()
                    .map(|bits| self.chord(device.machine, bits)),
            );
            if connected {
                i += 1;
            } else {
                self.connections.remove(i);
                self.set_state(&device, DeviceState::Missing);
                commands.push(EngineCommand::Disconnected(device));
            }
        }
        commands
    }
}
