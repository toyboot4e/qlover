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
pub mod util;

#[cfg(test)]
mod test;

#[cfg(not(target_family = "wasm"))]
pub use hidapi;

use crate::{
    input::{
        chord::{ChordDetector, ChordMode, Repeat},
        plover_hid,
    },
    model::{
        dictionary::{Dictionaries, Outline, Output, PLOVER_ENGLISH_DIGITS},
        formatting::{FormatOptions, Formatter, OutputCommand},
        keys::Stroke,
        systems::StenoSystem,
        translation::{Diff, Translator},
    },
};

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
        /// Edits that the stroke makes to the text, empty while output is suspended.
        output: Vec<OutputCommand>,
    },
    /// A chord did not form a valid stroke, with a message.
    NotTranslated(String),
    /// The device disconnected, and [`Engine::connect`] must run again.
    #[cfg(not(target_family = "wasm"))]
    Disconnected,
}

/// Request of a `{PLOVER:…}` command for the frontend, as Plover's engine hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineRequest {
    /// `{PLOVER:quit}`: quit, which works while output is suspended too.
    Quit,
    /// `{PLOVER:lookup}`: open a window to look up the outlines of a text.
    Lookup,
    /// `{PLOVER:add_translation}`: open a window to add an entry to a dictionary.
    AddTranslation,
    /// `{PLOVER:reload_dictionaries}`: read the dictionaries of the profile again, keeping the
    /// translations that undo can erase.
    ReloadDictionaries,
    /// `{PLOVER:reload_config}`: read the configuration file again and apply the profile, keeping
    /// the current one if it fails.
    ReloadConfig,
    /// `{PLOVER:reconnect_machine}`: reconnect to the device and read the dictionaries again.
    ReconnectMachine,
}

impl EngineRequest {
    /// Reads the request of an [`OutputCommand::Command`], if it is one, ignoring case and any
    /// argument as Plover does.
    pub fn of(command: &OutputCommand) -> Option<Self> {
        let OutputCommand::Command(command) = command else {
            return None;
        };
        let name = command.split(':').next().unwrap_or_default();
        match name.to_lowercase().as_str() {
            "quit" => Some(Self::Quit),
            "lookup" => Some(Self::Lookup),
            "add_translation" => Some(Self::AddTranslation),
            "reload_dictionaries" => Some(Self::ReloadDictionaries),
            "reload_config" => Some(Self::ReloadConfig),
            "reconnect_machine" => Some(Self::ReconnectMachine),
            _ => None,
        }
    }
}

/// Field of a lookup or add-translation window that strokes write into, as in Plover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryField {
    /// Outline field: strokes write their steno notation joined by `/`, and only undo and entries
    /// with commands or key combinations translate.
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
    /// Dictionaries, if the field filtered them.
    dicts: Option<Dictionaries>,
}

/// Returns the dictionaries with only the entries that an [`EntryField::Outline`] translates:
/// undo, and those with commands or key combinations.
fn outline_field_dictionaries(dicts: &Dictionaries) -> Dictionaries {
    dicts.retain(|Output::String(text)| {
        let escaped = text.replace("\\\\", "").replace("\\{", "");
        text == "=undo" || escaped.contains("{#") || escaped.contains("{PLOVER:")
    })
}

/// Steno engine that turns the chords of a Plover HID device into [`EngineCommand`]s.
// TODO: separate Plover HID protocol
pub struct Engine {
    /// Dictionaries that translate outlines.
    pub dicts: Dictionaries,
    /// System that maps the device keys to steno keys.
    pub system: Box<dyn StenoSystem>,
    /// Turns the key states of the device into chords.
    chords: ChordDetector,
    /// Turns strokes into translations.
    pub(crate) translator: Translator,
    /// Turns translations into text edits.
    pub formatter: Formatter,
    /// Translator and formatter of the text typed before output was suspended, or `None` while
    /// output is enabled.
    suspended: Option<(Translator, Formatter)>,
    /// State from before an [`EntryField`] took the focus, or `None` while none has it.
    set_aside: Option<SetAside>,
    /// Receives the events of the HID thread, or `None` before a device is connected.
    #[cfg(not(target_family = "wasm"))]
    rx: Option<plover_hid::HidLink>,
    /// Time that [`Engine::poll`] measures key changes from.
    #[cfg(not(target_family = "wasm"))]
    epoch: std::time::Instant,
}

impl Engine {
    /// Creates an [`Engine`] for a [`StenoSystem`], with no dictionaries and no device.
    pub fn new(system: Box<dyn StenoSystem>, mode: ChordMode) -> Self {
        let mut formatter = Formatter::new();
        formatter.orthography = system.orthography().clone();
        Self {
            dicts: Dictionaries::default(),
            system,
            chords: ChordDetector::new(mode),
            translator: Translator::new(),
            formatter,
            suspended: None,
            set_aside: None,
            #[cfg(not(target_family = "wasm"))]
            rx: None,
            #[cfg(not(target_family = "wasm"))]
            epoch: std::time::Instant::now(),
        }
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
                let translator = std::mem::take(&mut self.translator);
                self.suspended = Some((translator, self.formatter.clone()));
            }
        }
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
    }

    /// Turns double-tap repeat on with a [`Repeat`], or off with `None`.
    pub fn set_repeat(&mut self, repeat: Option<Repeat>) {
        self.chords.set_repeat(repeat);
    }

    /// Applies [`FormatOptions`] to the output from now on, while typing or suspended.
    pub fn set_format_options(&mut self, options: FormatOptions) {
        self.formatter.set_options(options);
        if let Some((_, formatter)) = &mut self.suspended {
            formatter.set_options(options);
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
            if let Some(dicts) = set_aside.dicts {
                self.dicts = dicts;
            }
        }
        let Some(field) = field else {
            return;
        };
        let mut formatter = Formatter::new();
        formatter.orthography = self.formatter.orthography.clone();
        formatter.start_attached = true;
        let dicts = match field {
            EntryField::Outline => {
                formatter.space_char = "/".to_owned();
                let filtered = outline_field_dictionaries(&self.dicts);
                Some(std::mem::replace(&mut self.dicts, filtered))
            }
            EntryField::Text => None,
        };
        self.set_aside = Some(SetAside {
            translator: std::mem::take(&mut self.translator),
            formatter: std::mem::replace(&mut self.formatter, formatter),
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

    /// Reads an outline typed in an add-translation window, with strokes separated by `/` or
    /// spaces, in the notation of the system.
    ///
    /// Returns `None` if there is no stroke or one does not parse.
    pub fn parse_outline(&self, text: &str) -> Option<Outline> {
        let strokes = text
            .split(|c: char| c == '/' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if strokes.is_empty() {
            return None;
        }
        Outline(strokes).normalize(self.system.keyboard(), Some(&PLOVER_ENGLISH_DIGITS))
    }

    /// Maps an [`Outline`] to an [`Output`] in one of the [`Dictionaries`], by its index, so that
    /// strokes translate to it at once. Saving it to a file is up to the caller.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at the index.
    pub fn add_entry(&mut self, index: usize, outline: Outline, output: Output) {
        let dicts = match &mut self.set_aside {
            Some(SetAside {
                dicts: Some(dicts), ..
            }) => dicts,
            _ => &mut self.dicts,
        };
        dicts.stack[index].insert(outline, output);
    }

    /// Enables or disables one of the [`Dictionaries`], by its index, as checking a dictionary in
    /// Plover's list does. Saving it to the configuration is up to the caller.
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

    /// Replaces the [`Dictionaries`], keeping the translations that undo can erase, as Plover
    /// does when it reloads them.
    pub fn set_dictionaries(&mut self, dicts: Dictionaries) {
        match &mut self.set_aside {
            Some(SetAside {
                dicts: Some(loaded),
                ..
            }) => {
                self.dicts = outline_field_dictionaries(&dicts);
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
        self.formatter.orthography = system.orthography().clone();
        if let Some((_, formatter)) = &mut self.suspended {
            formatter.orthography = system.orthography().clone();
        }
        self.system = system;
        self.dicts = dicts;
        self.chords.reset();
        self.translator.clear();
        if let Some((translator, _)) = &mut self.suspended {
            translator.clear();
        }
    }

    /// Connects to the first Plover HID device in the device list of a [`hidapi::HidApi`].
    ///
    /// Returns `false` if no device is found or it fails to open. The device list is not refreshed:
    /// call [`hidapi::HidApi::refresh_devices`] first if needed.
    #[cfg(not(target_family = "wasm"))]
    pub fn connect(&mut self, api: &hidapi::HidApi) -> bool {
        if let Some(device) = plover_hid::open_device(api) {
            match device {
                Ok(device) => {
                    self.chords.reset();
                    self.translator.clear();
                    if let Some((translator, _)) = &mut self.suspended {
                        translator.clear();
                    }
                    self.rx = Some(plover_hid::spawn_hid_thread(device));
                    true
                }
                Err(err) => {
                    log::info!("failed to open device: {err}");
                    false
                }
            }
        } else {
            false
        }
    }

    /// Connects to a Plover HID device, refreshing the device list every second until one opens.
    #[cfg(not(target_family = "wasm"))]
    pub fn connect_loop(&mut self, api: &mut hidapi::HidApi) {
        loop {
            if let Err(e) = api.refresh_devices() {
                log::warn!("failed to refresh HID devices: {e}");
            }
            if self.connect(api) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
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
        let (prev, done) = self.translator.split_for_format(diff.done.len());
        let output = self.formatter.format(&diff.undone, done, prev);
        (diff, output)
    }

    /// Translates a [`Stroke`] like [`Engine::translate`], and returns the edits to type.
    ///
    /// The engine runs the commands `resume`, `suspend` and `toggle` of `{PLOVER:…}` itself, after
    /// the edits before them. A stroke made while output is suspended types nothing.
    pub fn stroke(&mut self, stroke: Stroke) -> (Diff, Vec<OutputCommand>) {
        let was_enabled = self.output_enabled();
        let (diff, formatted) = self.translate(stroke);
        let mut enabled = was_enabled;
        let mut output = Vec::new();
        let mut quit = Vec::new();
        for command in formatted {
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
        }
        output.extend(quit);
        self.set_output(enabled);
        (diff, output)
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
        let keys = self.system.hid_to_keys(bits);
        let kbd = self.system.keyboard();
        let Some(stroke) = kbd.stroke_from_keys(&keys).filter(|s| !s.is_empty()) else {
            return EngineCommand::NotTranslated(format!("no stroke for keys {keys:?}"));
        };
        let notation = kbd.canoncial_from_stroke(stroke);
        let paper = kbd.paper_tape(stroke);
        let (diff, output) = self.stroke(stroke);
        EngineCommand::Translated {
            stroke: notation,
            paper,
            diff,
            output,
        }
    }

    /// Drains the pending HID events into [`EngineCommand`]s.
    ///
    /// Returns no commands before a device is connected.
    // TODO: better to treat it as an iterator?
    #[cfg(not(target_family = "wasm"))]
    pub fn poll(&mut self) -> Vec<EngineCommand> {
        // TODO: flat_map?
        let events = match &self.rx {
            Some(rx) => rx.try_iter().collect::<Vec<_>>(),
            None => return Vec::new(),
        };

        let mut commands = Vec::new();
        let now = self.epoch.elapsed();

        for event in events {
            match event {
                plover_hid::HidEvent::Keys(held) => commands.extend(self.update_keys(held, now)),
                plover_hid::HidEvent::Disconnected => {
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
