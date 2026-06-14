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
        stroke::{self, LetterWithSide, StenoSystem},
    },
};

/// Maps physical key name from HID to canonical steno key name.
/// Returns None for keys we drop (X keys, framing/control bits).
pub fn hid_key_to_canonical_english_system(physical: &str) -> Option<LetterWithSide> {
    match physical {
        "S1-" | "S2-" => Some(LetterWithSide::parse("S-").unwrap()),
        "*1" | "*2" | "*3" | "*4" => Some(LetterWithSide::parse("*").unwrap()),
        "#1" | "#2" | "#3" | "#4" | "#5" | "#6" | "#7" | "#8" | "#9" | "#A" | "#B" | "#C" => {
            Some(LetterWithSide::parse("#").unwrap())
        }
        "T-" => Some(LetterWithSide::parse("T-").unwrap()),
        "K-" => Some(LetterWithSide::parse("K-").unwrap()),
        "P-" => Some(LetterWithSide::parse("P-").unwrap()),
        "W-" => Some(LetterWithSide::parse("W-").unwrap()),
        "H-" => Some(LetterWithSide::parse("H-").unwrap()),
        "R-" => Some(LetterWithSide::parse("R-").unwrap()),
        "A-" => Some(LetterWithSide::parse("A-").unwrap()),
        "O-" => Some(LetterWithSide::parse("O-").unwrap()),
        "-E" => Some(LetterWithSide::parse("-E").unwrap()),
        "-U" => Some(LetterWithSide::parse("-U").unwrap()),
        "-F" => Some(LetterWithSide::parse("-F").unwrap()),
        "-R" => Some(LetterWithSide::parse("-R").unwrap()),
        "-P" => Some(LetterWithSide::parse("-P").unwrap()),
        "-B" => Some(LetterWithSide::parse("-B").unwrap()),
        "-L" => Some(LetterWithSide::parse("-L").unwrap()),
        "-G" => Some(LetterWithSide::parse("-G").unwrap()),
        "-T" => Some(LetterWithSide::parse("-T").unwrap()),
        "-S" => Some(LetterWithSide::parse("-S").unwrap()),
        "-D" => Some(LetterWithSide::parse("-D").unwrap()),
        "-Z" => Some(LetterWithSide::parse("-Z").unwrap()),
        _ => None,
    }
}

/// Convert a 64-bit HID key state bitmask into a canonical Stroke.
pub fn hid_to_keys(bits: u64) -> Vec<LetterWithSide> {
    // TODO: use a bit iterator over bits
    (0..64)
        .into_iter()
        .filter_map(|i| {
            if bits & (1u64 << i) == 0 {
                return None;
            }
            // This is the physical key position, indirectly represented with English System key
            // names:
            let physical = plover_hid::STENO_KEY_CHART[i]?;
            // TODO: allow arbitrary system
            let canonical = hid_key_to_canonical_english_system(physical)?;
            Some(canonical)
        })
        .collect::<Vec<_>>()
}

fn english_system_keys() -> Vec<LetterWithSide> {
    let s = r##"
        #
        S- T- K- P- W- H- R-
        A- O-
        *
        -E -U
        -F -R -P -B -L -G -T -S -D -Z
"##;

    stroke::parse_keys(s).unwrap()
}

// TODO: data-driven steno system
fn english_system() -> StenoSystem {
    StenoSystem::new(&english_system_keys(), Some(8..13)).unwrap()
}

#[derive(Debug, Clone)]
pub enum EngineCommand {
    Translated { stroke: String, output: String },
    NotTranslated(String),
}

// TODO: separate Plover HID protocol
pub struct Engine {
    /// Dictionaries
    pub dicts: Dictionaries,
    pub system: StenoSystem,
    /// Configuration for when we trigger translation.
    mode: plover_hid::ChordMode,
    /// Receiver.
    rx: Option<mpsc::Receiver<plover_hid::HidEvent>>,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            dicts: Dictionaries::default(),
            system: english_system(),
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
                    let keys = hid_to_keys(bits.0);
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
