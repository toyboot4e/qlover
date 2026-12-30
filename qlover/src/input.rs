//! Steno chords read from input devices, called machines as in Plover.
//!
//! Every [`Machine`] reports its own keys as bits, which
//! [`DeviceKeys`](crate::model::keymap::DeviceKeys) maps to steno keys. By default, each key stands
//! for one of Plover HID, so that one keymap of a system serves all machines.

pub mod chord;
pub mod gemini_pr;
pub mod keyboard;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod link;
pub mod plover_hid;
#[cfg(not(target_family = "wasm"))]
mod status;

#[cfg(not(target_family = "wasm"))]
pub use link::{ConnectError, DeviceEvent, DeviceLink, devices, open};
#[cfg(not(target_family = "wasm"))]
pub use status::{DeviceRow, DeviceState, DeviceStatus, Health, rows, summary};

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

    /// Returns what a user interface calls the machine.
    pub fn label(self) -> &'static str {
        match self {
            Self::PloverHid => "Plover HID",
            Self::GeminiPr => "Gemini PR",
            Self::Keyboard => "Keyboard",
        }
    }
}

/// Devices to read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Inputs {
    /// Whether to read every device of Plover HID.
    pub plover_hid: bool,
    /// Whether to read the serial ports.
    pub gemini_pr: bool,
    /// Whether to read the keyboard of the computer.
    pub keyboard: bool,
    /// Serial ports to read as Gemini PR, by their names.
    pub serial_ports: Vec<String>,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            plover_hid: true,
            gemini_pr: true,
            keyboard: false,
            serial_ports: Vec::new(),
        }
    }
}

impl Inputs {
    /// Returns whether to read devices of a kind, of which [`Inputs::serial_ports`] picks some.
    pub fn has_machine(&self, machine: Machine) -> bool {
        match machine {
            Machine::PloverHid => self.plover_hid,
            Machine::GeminiPr => self.gemini_pr,
            Machine::Keyboard => self.keyboard,
        }
    }

    /// Returns whether to read a device.
    pub fn has(&self, device: &DeviceInfo) -> bool {
        let picked =
            device.machine != Machine::GeminiPr || self.serial_ports.contains(&device.path);
        picked && self.has_machine(device.machine)
    }
}

/// Device plugged in, as a user recognizes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceInfo {
    /// Kind of device.
    ///
    /// Any serial port counts as a [`Machine::GeminiPr`], as only strokes tell whether it is one.
    pub machine: Machine,
    /// Product name, or the port of a serial device without one.
    pub name: String,
    /// What the system calls it, which no other device of the kind shares, such as the serial
    /// port.
    pub path: String,
}

impl DeviceInfo {
    /// Returns the keyboard of the computer.
    pub fn keyboard() -> Self {
        Self {
            machine: Machine::Keyboard,
            name: "This computer's keyboard".to_owned(),
            path: String::new(),
        }
    }

    /// Returns the device at a serial port, by the name of the port.
    pub fn serial_port(port: &str) -> Self {
        Self {
            machine: Machine::GeminiPr,
            name: port.to_owned(),
            path: port.to_owned(),
        }
    }

    /// Returns whether both are the same device, whatever its name.
    pub fn is_same(&self, other: &Self) -> bool {
        (self.machine, &self.path) == (other.machine, &other.path)
    }
}

impl fmt::Display for DeviceInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            machine,
            name,
            path,
        } = self;
        match machine {
            Machine::PloverHid => write!(f, "{name} ({})", machine.label()),
            // Windows has the port in the name.
            Machine::GeminiPr if !name.contains(path) => write!(f, "{name} ({path})"),
            Machine::GeminiPr | Machine::Keyboard => f.write_str(name),
        }
    }
}
