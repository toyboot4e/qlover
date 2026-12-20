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

pub use hidapi;

use std::sync::mpsc;

use crate::{
    input::{
        chord::{ChordDetector, ChordMode},
        plover_hid,
    },
    model::{
        dictionary::Dictionaries,
        formatting::{Formatter, OutputCommand},
        keys::Stroke,
        systems::StenoSystem,
        translation::{Diff, Translator},
    },
};

/// Event that [`Engine::poll`] reports.
#[derive(Debug, Clone)]
pub enum EngineCommand {
    /// A chord formed a valid stroke.
    Translated {
        /// Stroke in canonical steno notation, such as `KAT`.
        stroke: String,
        /// Change of the translations by the stroke.
        diff: Diff,
        /// Edits that the stroke makes to the text.
        output: Vec<OutputCommand>,
    },
    /// A chord did not form a valid stroke, with a message.
    NotTranslated(String),
    /// The device disconnected, and [`Engine::connect`] must run again.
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
    /// Receives the events of the HID thread, or `None` before a device is connected.
    rx: Option<mpsc::Receiver<plover_hid::HidEvent>>,
}

impl Engine {
    /// Creates an [`Engine`] for a [`StenoSystem`], with no dictionaries and no device.
    pub fn new(system: Box<dyn StenoSystem>, mode: ChordMode) -> Self {
        Self {
            dicts: Dictionaries::default(),
            system,
            chords: ChordDetector::new(mode),
            translator: Translator::new(),
            formatter: Formatter::new(),
            rx: None,
        }
    }

    /// Returns when chords are reported.
    pub fn chord_mode(&self) -> ChordMode {
        self.chords.mode()
    }

    /// Changes when chords are reported, dropping the chord in progress.
    pub fn set_chord_mode(&mut self, mode: ChordMode) {
        self.chords.set_mode(mode);
    }

    /// Connects to the first Plover HID device in the device list of a [`hidapi::HidApi`].
    ///
    /// Returns `false` if no device is found or it fails to open. The device list is not refreshed:
    /// call [`hidapi::HidApi::refresh_devices`] first if needed.
    pub fn connect(&mut self, api: &hidapi::HidApi) -> bool {
        if let Some(device) = plover_hid::open_device(api) {
            match device {
                Ok(device) => {
                    self.chords.reset();
                    self.translator.clear();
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

    /// Drains the pending HID events into [`EngineCommand`]s.
    ///
    /// Returns no commands before a device is connected.
    // TODO: better to treat it as an iterator?
    pub fn poll(&mut self) -> Vec<EngineCommand> {
        // TODO: flat_map?
        let events = match &self.rx {
            Some(rx) => rx.try_iter().collect::<Vec<_>>(),
            None => return Vec::new(),
        };

        let mut commands = Vec::new();

        for event in events {
            match event {
                plover_hid::HidEvent::Keys(held) => {
                    let Some(bits) = self.chords.update(held.0) else {
                        continue;
                    };
                    let keys = self.system.hid_to_keys(bits);
                    let kbd = self.system.keyboard();
                    match kbd.stroke_from_keys(&keys).filter(|s| !s.is_empty()) {
                        Some(stroke) => {
                            let stroke_notation = kbd.canoncial_from_stroke(stroke);
                            let (diff, output) = self.translate(stroke);
                            commands.push(EngineCommand::Translated {
                                stroke: stroke_notation,
                                diff,
                                output,
                            });
                        }
                        None => {
                            commands.push(EngineCommand::NotTranslated(format!(
                                "no stroke for keys {keys:?}"
                            )));
                        }
                    }
                }
                plover_hid::HidEvent::Disconnected => {
                    self.rx = None;
                    commands.push(EngineCommand::Disconnected);
                }
            }
        }

        commands
    }
}
