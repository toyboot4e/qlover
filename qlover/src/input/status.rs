//! What a user interface tells about the devices.

#[cfg(test)]
mod test;

use super::{ConnectError, DeviceInfo, Inputs, Machine};

/// Whether a device is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceState {
    /// It is plugged in, but [`Inputs`] leave it out.
    Off,
    /// It is to be read, but not plugged in.
    Missing,
    /// It is read.
    Connected,
    /// Its serial port is open, but no stroke came that tells that it speaks the protocol.
    Silent,
    /// It is to be read, but cannot be used.
    Failed(ConnectError),
}

/// Device with whether it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStatus {
    /// Device that the state is of.
    pub device: DeviceInfo,
    /// Whether it is read.
    pub state: DeviceState,
}

impl DeviceStatus {
    /// Returns the error of a device that cannot be used.
    pub fn error(&self) -> Option<&ConnectError> {
        match &self.state {
            DeviceState::Failed(e) => Some(e),
            _ => None,
        }
    }

    /// Returns how well the device works, or `None` if it is not to be read.
    pub fn health(&self) -> Option<Health> {
        match self.state {
            DeviceState::Off => None,
            DeviceState::Missing => Some(Health::Waiting),
            DeviceState::Connected | DeviceState::Silent => Some(Health::Connected),
            DeviceState::Failed(_) => Some(Health::Failed),
        }
    }

    /// Returns a few words on the state, or `None` if there is nothing to tell.
    pub fn note(&self) -> Option<&'static str> {
        match self.state {
            DeviceState::Connected if self.device.machine != Machine::Keyboard => Some("connected"),
            DeviceState::Off | DeviceState::Connected => None,
            DeviceState::Missing => Some("not plugged in"),
            DeviceState::Silent => Some("no strokes yet"),
            DeviceState::Failed(_) => Some("cannot be used"),
        }
    }
}

/// Row of the list of devices in a user interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceRow<'a> {
    /// Kind of device, which the user turns on and off, with the state of the ordinary
    /// keyboards if it is those.
    Machine(Machine, Option<&'a DeviceStatus>),
    /// Device of the kind above it.
    Device(&'a DeviceStatus),
}

impl DeviceRow<'_> {
    /// Returns what the row is called.
    pub fn label(&self) -> String {
        match self {
            Self::Machine(machine, _) => machine.label().to_owned(),
            // The row above already names the kind.
            Self::Device(status) if status.device.machine == Machine::PloverHid => {
                status.device.name.clone()
            }
            Self::Device(status) => status.device.to_string(),
        }
    }

    /// Returns a few words on the state of the device, or `None` if there is nothing to tell.
    pub fn note(&self) -> Option<&'static str> {
        match self {
            Self::Machine(_, status) => status.and_then(DeviceStatus::note),
            Self::Device(status) => status.note(),
        }
    }
}

/// Lists every kind of device, each with its devices below while [`Inputs`] have it on.
///
/// The list is empty before the engine looked for devices.
pub fn rows<'a>(devices: &'a [DeviceStatus], inputs: &Inputs) -> Vec<DeviceRow<'a>> {
    if devices.is_empty() {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for machine in Machine::ALL {
        let mut found = devices.iter().filter(|d| d.device.machine == machine);
        if machine == Machine::Keyboard {
            rows.push(DeviceRow::Machine(machine, found.next()));
            continue;
        }
        rows.push(DeviceRow::Machine(machine, None));
        if inputs.has_machine(machine) {
            rows.extend(found.map(DeviceRow::Device));
        }
    }
    rows
}

/// How well the devices work together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// At least one is read, even if no stroke came that tells that it speaks the protocol.
    Connected,
    /// None is there.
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
    match devices.iter().find(|d| d.state == DeviceState::Silent) {
        Some(silent) => (
            format!("no strokes yet from {}", silent.device),
            Health::Connected,
        ),
        None => ("no steno keyboard".to_owned(), Health::Waiting),
    }
}
