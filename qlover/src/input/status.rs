//! What a user interface tells about the devices.

#[cfg(test)]
mod test;

use super::{ConnectError, DeviceInfo, Machine};

/// Whether a device is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceState {
    /// It is plugged in, but [`Inputs`](super::Inputs) leave it out.
    Off,
    /// It is to be read, but not plugged in.
    Missing,
    /// It is read.
    Connected,
    /// Its serial port is open, but no stroke came that tells that it speaks Gemini PR.
    Silent,
    /// It is to be read, but cannot be used.
    Failed(ConnectError),
}

/// Device with whether it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStatus {
    /// Device.
    pub device: DeviceInfo,
    /// Whether it is read.
    pub state: DeviceState,
}

impl DeviceStatus {
    /// Returns whether the user turns the device on and off, unlike those of Plover HID.
    pub fn is_optional(&self) -> bool {
        self.device.machine != Machine::PloverHid
    }

    /// Returns the error of a device that cannot be used.
    pub fn error(&self) -> Option<&ConnectError> {
        match &self.state {
            DeviceState::Failed(e) => Some(e),
            _ => None,
        }
    }

    /// Returns a few words on the state, or `None` if there is nothing to tell.
    pub fn note(&self) -> Option<&'static str> {
        match self.state {
            DeviceState::Off if self.device.machine == Machine::GeminiPr => {
                Some("for Gemini PR keyboards")
            }
            DeviceState::Off | DeviceState::Connected => None,
            DeviceState::Missing => Some("not plugged in"),
            DeviceState::Silent => Some("no strokes yet"),
            DeviceState::Failed(_) => Some("cannot be used"),
        }
    }
}

/// How well the devices work together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// At least one can stroke.
    Connected,
    /// None can stroke yet.
    Waiting,
    /// None can stroke, as one cannot be used.
    Failed,
}

/// Returns a few words on the devices that can stroke, or on why none can.
pub fn summary(devices: &[DeviceStatus]) -> (String, Health) {
    let connected = devices
        .iter()
        .filter(|d| d.state == DeviceState::Connected)
        .map(|d| d.device.to_string())
        .collect::<Vec<_>>();
    if !connected.is_empty() {
        return (connected.join(", "), Health::Connected);
    }
    if let Some(failed) = devices.iter().find(|d| d.error().is_some()) {
        return (format!("cannot use {}", failed.device), Health::Failed);
    }
    let silent = devices.iter().find(|d| d.state == DeviceState::Silent);
    let text = match silent {
        Some(silent) => format!("no strokes yet from {}", silent.device),
        None => "no steno keyboard".to_owned(),
    };
    (text, Health::Waiting)
}
