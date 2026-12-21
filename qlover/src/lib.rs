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

#[cfg(not(target_family = "wasm"))]
use std::sync::mpsc;

use crate::{
    input::{
        chord::{ChordDetector, ChordMode},
        plover_hid,
    },
    model::{
        dictionary::Dictionaries,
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
    /// Receives the events of the HID thread, or `None` before a device is connected.
    #[cfg(not(target_family = "wasm"))]
    rx: Option<mpsc::Receiver<plover_hid::HidEvent>>,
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
            #[cfg(not(target_family = "wasm"))]
            rx: None,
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

    /// Applies [`FormatOptions`] to the output from now on, while typing or suspended.
    pub fn set_format_options(&mut self, options: FormatOptions) {
        self.formatter.set_options(options);
        if let Some((_, formatter)) = &mut self.suspended {
            formatter.set_options(options);
        }
    }

    /// Switches to a [`StenoSystem`] and its [`Dictionaries`], keeping the device connected.
    ///
    /// The chord in progress and the translations that undo could erase are dropped, as on
    /// [`Engine::connect`].
    pub fn set_system(&mut self, system: Box<dyn StenoSystem>, dicts: Dictionaries) {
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
        for command in formatted {
            if let OutputCommand::Command(c) = &command {
                let name = c.split(':').next().unwrap_or_default().to_lowercase();
                match name.as_str() {
                    "resume" => enabled = true,
                    "toggle" => enabled = !enabled,
                    "suspend" if enabled => enabled = false,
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
        self.set_output(enabled);
        (diff, output)
    }

    /// Feeds the keys held on a Plover HID device, and returns the [`EngineCommand`] of the chord
    /// they complete.
    ///
    /// Returns `None` while a chord is still in progress.
    pub fn update_keys(&mut self, held: plover_hid::Bitmask) -> Option<EngineCommand> {
        let bits = self.chords.update(held.0)?;
        let keys = self.system.hid_to_keys(bits);
        let kbd = self.system.keyboard();
        let Some(stroke) = kbd.stroke_from_keys(&keys).filter(|s| !s.is_empty()) else {
            return Some(EngineCommand::NotTranslated(format!(
                "no stroke for keys {keys:?}"
            )));
        };
        let notation = kbd.canoncial_from_stroke(stroke);
        let paper = kbd.paper_tape(stroke);
        let (diff, output) = self.stroke(stroke);
        Some(EngineCommand::Translated {
            stroke: notation,
            paper,
            diff,
            output,
        })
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

        for event in events {
            match event {
                plover_hid::HidEvent::Keys(held) => commands.extend(self.update_keys(held)),
                plover_hid::HidEvent::Disconnected => {
                    self.rx = None;
                    commands.push(EngineCommand::Disconnected);
                }
            }
        }

        commands
    }
}
