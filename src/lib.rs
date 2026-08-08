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

use std::sync::mpsc;

use crate::{
    input::plover_hid,
    model::{
        dictionary::Dictionaries,
        stroke::{self, LetterWithSide, StenoKeyboardLayout},
        systems::en,
    },
};

#[derive(Debug, Clone)]
pub enum EngineCommand {
    Translated { stroke: String, output: String },
    NotTranslated(String),
}

// TODO: separate Plover HID protocol
pub struct Engine {
    /// Dictionaries
    pub dicts: Dictionaries,
    pub system: StenoKeyboardLayout,
    /// Configuration for when we trigger translation.
    mode: plover_hid::ChordMode,
    /// Receiver.
    rx: Option<mpsc::Receiver<plover_hid::HidEvent>>,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            dicts: Dictionaries::default(),
            system: en::english_system(),
            mode: plover_hid::ChordMode::FirstUp,
            rx: None,
        }
    }

    /// Try to open and attach to a Plover HID device. Note that it does not refresh the device
    /// list of the HID API. Be sure to refresh it if needed.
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

    /// Try to open and attach to a Plover HID device, until it succeeds.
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

    /// Process input events.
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
                    // TODO: allow arbitrary system
                    let keys = en::hid_to_keys(bits.0);
                    // TODO: report raw bits only?
                    // TODO: show in the canoncial steno notation
                    if let Some(stroke) = self.system.canoncial_from_keys(&keys) {
                        commands.push(EngineCommand::Translated {
                            stroke,
                            output: format!(
                                "{:?}",
                                keys.iter().map(|k| k.to_string()).collect::<Vec<_>>()
                            ),
                        });
                    } else {
                        // invalid stroke
                        commands.push(EngineCommand::NotTranslated(format!(
                            "not translated, todo"
                        )));
                    }
                }
                plover_hid::HidEvent::Disconnected => {
                    // TODO: handle disconnected
                }
            }
        }

        commands
    }
}
