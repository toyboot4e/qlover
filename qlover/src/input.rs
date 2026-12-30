//! Steno chords read from input devices, called machines as in Plover.
//!
//! Every [`Machine`] reports its own keys as bits, which
//! [`DeviceKeys`](crate::model::keymap::DeviceKeys) maps to steno keys. By default, each key stands
//! for one of Plover HID, so that one keymap of a system serves all machines.

pub mod chord;
pub mod gemini_pr;
pub mod keyboard;
#[cfg(not(target_family = "wasm"))]
mod link;
pub mod plover_hid;

#[cfg(not(target_family = "wasm"))]
pub use link::{ConnectError, DeviceEvent, DeviceLink, connect, devices};

use std::fmt;

use serde::{Deserialize, Serialize};

/// Kind of device that strokes come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Machine {
    /// USB device that speaks the Plover HID protocol, as in [`plover_hid`].
    #[default]
    #[cfg_attr(
        test,
        schemars(description = "USB device that speaks the Plover HID protocol.")
    )]
    PloverHid,
    /// Serial device that speaks the Gemini PR protocol, as in [`gemini_pr`].
    #[cfg_attr(
        test,
        schemars(description = "Serial device that speaks the Gemini PR protocol.")
    )]
    GeminiPr,
    /// Keyboard of the computer, as in [`keyboard`].
    #[cfg_attr(test, schemars(description = "Keyboard of the computer."))]
    Keyboard,
}

impl Machine {
    /// Every [`Machine`], in the order that a user interface lists them.
    pub const ALL: [Self; 3] = [Self::PloverHid, Self::GeminiPr, Self::Keyboard];

    /// Returns the name of the machine in the configuration file, such as `plover-hid`.
    pub fn name(self) -> &'static str {
        match self {
            Self::PloverHid => "plover-hid",
            Self::GeminiPr => "gemini-pr",
            Self::Keyboard => "keyboard",
        }
    }

    /// Returns the name in a keymap of a key, by its bit, or `None` if the device has no such key.
    pub fn key_name(self, bit: usize) -> Option<String> {
        match self {
            Self::PloverHid => match plover_hid::key_name(bit) {
                Some(name) => Some(name.to_owned()),
                None => (bit < 26).then(|| format!("X{}", 26 - bit)),
            },
            Self::GeminiPr => gemini_pr::KEY_NAMES.get(bit).map(|&name| name.to_owned()),
            Self::Keyboard => match keyboard::KEYS.get(bit) {
                Some((c, _)) => Some(c.to_string()),
                None => (bit == keyboard::SPACE).then(|| "space".to_owned()),
            },
        }
    }

    /// Returns the bit of a key, by its name in a keymap.
    pub fn key_bit(self, name: &str) -> Option<usize> {
        (0..64).find(|&bit| self.key_name(bit).as_deref() == Some(name))
    }

    /// Returns the bit in a Plover HID report of the key that a key stands for by default, by its
    /// bit, or `None` for a key without one.
    pub fn hid_bit(self, bit: usize) -> Option<usize> {
        match self {
            Self::PloverHid => (bit < 64).then_some(bit),
            Self::GeminiPr => plover_hid::key_bit(gemini_pr::KEY_NAMES.get(bit)?),
            Self::Keyboard => plover_hid::key_bit(keyboard::KEYS.get(bit)?.1?),
        }
    }

    /// Returns what messages call a device of the machine.
    pub fn device(self) -> &'static str {
        match self {
            Self::PloverHid => "Plover HID device",
            Self::GeminiPr => "Gemini PR device",
            Self::Keyboard => "keyboard",
        }
    }

    /// Returns what a user interface calls the machine.
    pub fn label(self) -> &'static str {
        match self {
            Self::PloverHid => "Plover HID",
            Self::GeminiPr => "Gemini PR",
            Self::Keyboard => "Keyboard",
        }
    }
}

/// [`Machine`] with how to reach it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct MachineConfig {
    /// Kind of device.
    pub machine: Machine,
    /// Serial port of a [`Machine::GeminiPr`], or `None` for the only USB one.
    pub serial_port: Option<String>,
}

/// Device plugged in, as a user recognizes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceInfo {
    /// Kind of device.
    pub machine: Machine,
    /// Product name, or the port of a serial device.
    pub name: String,
}

impl DeviceInfo {
    /// Returns the keyboard of the computer.
    pub fn keyboard() -> Self {
        Self {
            machine: Machine::Keyboard,
            name: Machine::Keyboard.label().to_owned(),
        }
    }
}

impl fmt::Display for DeviceInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = self.machine.label();
        if self.name == label {
            f.write_str(label)
        } else {
            write!(f, "{} ({label})", self.name)
        }
    }
}
