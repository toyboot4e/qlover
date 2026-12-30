//! Steno chords read from input devices, called machines as in Plover.
//!
//! Every [`Machine`] reports keys as bits of a Plover HID report, so that one keymap of a system
//! serves them all.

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
