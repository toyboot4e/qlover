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
pub mod passport;
pub mod plover_hid;
pub mod procat;
#[cfg(not(target_family = "wasm"))]
mod serial;
#[cfg(not(target_family = "wasm"))]
mod status;
pub mod steno_keys;
pub mod stentura;
pub mod tx_bolt;

#[cfg(not(target_family = "wasm"))]
pub use link::{ConnectError, DeviceEvent, DeviceLink, devices, open};
#[cfg(not(target_family = "wasm"))]
pub use status::{DeviceRow, DeviceState, DeviceStatus, Health, rows, summary};

use std::{fmt, num::NonZeroU32};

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
    /// Serial device that speaks the TX Bolt protocol, as in [`tx_bolt`].
    #[cfg_attr(
        test,
        schemars(description = "Serial device that speaks the TX Bolt protocol.")
    )]
    TxBolt,
    /// Serial device that speaks the Passport protocol, as in [`passport`].
    #[cfg_attr(
        test,
        schemars(description = "Serial device that speaks the Passport protocol.")
    )]
    Passport,
    /// `ProCAT` writer at a serial port, as in [`procat`].
    #[cfg_attr(test, schemars(description = "ProCAT writer at a serial port."))]
    Procat,
    /// Stentura writer at a serial port, as in [`stentura`].
    #[cfg_attr(test, schemars(description = "Stentura writer at a serial port."))]
    Stentura,
    /// Ordinary keyboards, built in or not, as in [`keyboard`].
    #[cfg_attr(test, schemars(description = "Ordinary keyboards, built in or not."))]
    Keyboard,
}

impl Machine {
    /// Every [`Machine`], in the order that a user interface lists them.
    pub const ALL: [Self; 7] = [
        Self::PloverHid,
        Self::GeminiPr,
        Self::TxBolt,
        Self::Passport,
        Self::Procat,
        Self::Stentura,
        Self::Keyboard,
    ];

    /// Every [`Machine`] at a serial port, in the order of [`ALL`](Self::ALL).
    pub const SERIAL: [Self; 5] = [
        Self::GeminiPr,
        Self::TxBolt,
        Self::Passport,
        Self::Procat,
        Self::Stentura,
    ];

    /// Returns whether the machine is one of [`SERIAL`](Self::SERIAL).
    pub fn is_serial(self) -> bool {
        Self::SERIAL.contains(&self)
    }

    /// Returns the name of the machine in the configuration file, such as `plover-hid`.
    pub fn name(self) -> &'static str {
        match self {
            Self::PloverHid => "plover-hid",
            Self::GeminiPr => "gemini-pr",
            Self::TxBolt => "tx-bolt",
            Self::Passport => "passport",
            Self::Procat => "procat",
            Self::Stentura => "stentura",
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
            Self::TxBolt | Self::Procat => {
                let names = &steno_keys::KEY_NAMES[..steno_keys::KEY_COUNT];
                names.get(bit).map(|&name| name.to_owned())
            }
            Self::Passport => passport::KEYS.get(bit).map(|(name, _)| name.to_string()),
            Self::Stentura => steno_keys::KEY_NAMES.get(bit).map(|&name| name.to_owned()),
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

    /// Returns the bits in a Plover HID report of the keys that a key stands for by default, by its
    /// bit.
    ///
    /// They are several where the device has one key for a few of them, such as `#`.
    pub fn hid_bits(self, bit: usize) -> Vec<usize> {
        let named = |name: Option<&str>| name.and_then(plover_hid::key_bit).into_iter().collect();
        match self {
            Self::PloverHid => (bit < 64).then_some(bit).into_iter().collect(),
            Self::GeminiPr => named(gemini_pr::KEY_NAMES.get(bit).copied()),
            Self::TxBolt | Self::Procat | Self::Stentura => steno_keys::hid_bits(bit),
            Self::Passport => passport::hid_bits(bit),
            Self::Keyboard => named(keyboard::KEYS.get(bit).and_then(|key| key.1)),
        }
    }

    /// Returns the first of the [`hid_bits`](Self::hid_bits) of a key, whose steno key it presses by
    /// default, or `None` for a key without one.
    pub fn hid_bit(self, bit: usize) -> Option<usize> {
        self.hid_bits(bit).first().copied()
    }

    /// Returns what a user interface calls the machine.
    pub fn label(self) -> &'static str {
        match self {
            Self::PloverHid => "Plover HID",
            Self::GeminiPr => "Gemini PR",
            Self::TxBolt => "TX Bolt",
            Self::Passport => "Passport",
            Self::Procat => "ProCAT",
            Self::Stentura => "Stentura",
            Self::Keyboard => "Keyboard",
        }
    }
}

/// Devices to read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Inputs {
    /// Whether to read every device of Plover HID.
    pub plover_hid: bool,
    /// One of [`Machine::SERIAL`] to read every USB serial port and the
    /// [`serial_ports`](Self::serial_ports) as, if any, as nothing else tells which ones speak it.
    ///
    /// It is `None` at first, as opening the port of another device can restart it.
    pub serial: Option<Machine>,
    /// Whether to read every ordinary keyboard.
    pub keyboard: bool,
    /// Serial ports that are not at USB, by their names, which are not found by themselves.
    pub serial_ports: Vec<String>,
    /// Speed to open serial ports at, or `None` for that of the protocol.
    pub baud_rate: Option<NonZeroU32>,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            plover_hid: true,
            serial: None,
            keyboard: false,
            serial_ports: Vec::new(),
            baud_rate: None,
        }
    }
}

impl Inputs {
    /// Returns whether to read devices of a kind.
    pub fn has_machine(&self, machine: Machine) -> bool {
        match machine {
            Machine::PloverHid => self.plover_hid,
            Machine::Keyboard => self.keyboard,
            _ => self.serial == Some(machine),
        }
    }

    /// Returns what a user interface calls the kinds of devices to read.
    pub fn label(&self) -> String {
        let machines = Machine::ALL.into_iter().filter(|m| self.has_machine(*m));
        let labels = machines.map(Machine::label).collect::<Vec<_>>();
        if labels.is_empty() {
            return "no protocol is on".to_owned();
        }
        labels.join(", ")
    }

    /// Returns whether to read a device.
    pub fn has(&self, device: &DeviceInfo) -> bool {
        self.has_machine(device.machine)
    }
}

/// Device plugged in, as a user recognizes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceInfo {
    /// Kind of device.
    ///
    /// Any serial port counts as the one of [`Inputs::serial`], as only strokes tell whether it is
    /// one.
    pub machine: Machine,
    /// Product name, or the port of a serial device without one.
    pub name: String,
    /// What the system calls it, which no other device of the kind shares, such as the serial
    /// port.
    pub path: String,
}

impl DeviceInfo {
    /// Returns the ordinary keyboards, which are read together as one device.
    pub fn keyboard() -> Self {
        Self {
            machine: Machine::Keyboard,
            name: Machine::Keyboard.label().to_owned(),
            path: String::new(),
        }
    }

    /// Returns the device of a serial [`Machine`] at a port, by the name of the port.
    pub fn serial_port(machine: Machine, port: &str) -> Self {
        Self {
            machine,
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
            machine if machine.is_serial() && !name.contains(path) => write!(f, "{name} ({path})"),
            _ => f.write_str(name),
        }
    }
}
