//! A stenography engine in Rust.
//!
//! Most of the content was learnt from the [Plover] engine.
//!
//! Throughout this library, we denote time complexity of functions with [big O notation].
//!
//! [big O notation]: https://en.wikipedia.org/wiki/Big_O_notation
//! [Plover]: https://github.com/openstenoproject/plover

#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod input;
pub mod model;
pub mod output;
pub mod util;

pub use hidapi;

use std::sync::mpsc;

use crate::{
    input::plover_hid,
    model::{dictionary::Dictionaries, systems::StenoSystem},
};

/// Event that [`Engine::poll`] reports.
#[derive(Debug, Clone)]
pub enum EngineCommand {
    /// A chord formed a valid stroke.
    Translated {
        /// Stroke in canonical steno notation, such as `KAT`.
        stroke: String,
        /// Keys of the chord, rendered for debugging.
        output: String,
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
    /// When the HID thread reports a chord.
    mode: plover_hid::ChordMode,
    /// Receives the events of the HID thread, or `None` before a device is connected.
    rx: Option<mpsc::Receiver<plover_hid::HidEvent>>,
}

impl Engine {
    /// Creates an [`Engine`] for a [`StenoSystem`], with no dictionaries and no device.
    pub fn new(system: Box<dyn StenoSystem>) -> Self {
        Self {
            dicts: Dictionaries::default(),
            system,
            mode: plover_hid::ChordMode::FirstUp,
            rx: None,
        }
    }

    /// Connects to the first Plover HID device in the device list of a [`hidapi::HidApi`].
    ///
    /// Returns `false` if no device is found or it fails to open. The device list is not refreshed:
    /// call [`hidapi::HidApi::refresh_devices`] first if needed.
    pub fn connect(&mut self, api: &hidapi::HidApi) -> bool {
        if let Some(device) = plover_hid::open_device(api) {
            match device {
                Ok(device) => {
                    self.rx = Some(plover_hid::spawn_hid_thread(device, self.mode));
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
                plover_hid::HidEvent::StrokeBits(bits) => {
                    if bits.0 == 0 {
                        continue;
                    }
                    let keys = self.system.hid_to_keys(bits.0);
                    if let Some(stroke) = self.system.keyboard().canoncial_from_keys(&keys) {
                        commands.push(EngineCommand::Translated {
                            stroke,
                            output: format!(
                                "{:?}",
                                keys.iter().map(|k| k.to_string()).collect::<Vec<_>>()
                            ),
                        });
                    } else {
                        // invalid stroke
                        commands.push(EngineCommand::NotTranslated(
                            "not translated, todo".to_string(),
                        ));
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
