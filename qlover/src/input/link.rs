//! Threads that read a device, and connecting to one.

use std::{
    sync::{
        Arc, Weak,
        mpsc::{self, TryIter},
    },
    thread,
};

use hidapi::HidApi;
use thiserror::Error;

use crate::{
    input::{
        DeviceInfo, Machine, MachineConfig, gemini_pr, keyboard, plover_hid, plover_hid::Bitmask,
    },
    permission::Permission,
};

/// Event that the thread of a device sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceEvent {
    /// Keys held now.
    Keys(Bitmask),
    /// Keys of a chord that the device completed by itself.
    Chord(Bitmask),
    /// Reading from the device failed, and its thread stopped.
    Disconnected,
}

/// Error of [`connect`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConnectError {
    /// The device is not plugged in.
    #[error("no {} found", .0.device())]
    NotFound(Machine),
    /// The device is there but cannot be used, with the reason.
    #[error("{0}")]
    Failed(String),
    /// The system does not let qlover use the device.
    #[error("{0}")]
    Denied(Permission),
}

impl ConnectError {
    /// Returns whether the device is there but cannot be used.
    pub fn is_failure(&self) -> bool {
        !matches!(self, Self::NotFound(_))
    }

    /// Returns the [`Permission`] that the device needs, if that is why it cannot be used.
    pub fn permission(&self) -> Option<&Permission> {
        match self {
            Self::Denied(permission) => Some(permission),
            _ => None,
        }
    }

    /// Returns a few words on why no device is connected, without the reason of a failure.
    pub fn status(&self, machine: Machine) -> String {
        match self {
            Self::NotFound(_) => self.to_string(),
            Self::Failed(_) | Self::Denied(_) => format!("cannot use the {}", machine.device()),
        }
    }
}

/// Sending end of a [`DeviceLink`].
#[derive(Debug, Clone)]
pub(crate) struct EventSender {
    /// Sends the events.
    tx: mpsc::Sender<DeviceEvent>,
    /// Tells whether the [`DeviceLink`] is still there.
    alive: Weak<()>,
}

impl EventSender {
    /// Returns whether the [`DeviceLink`] is still there, without which the thread should stop.
    pub(crate) fn is_alive(&self) -> bool {
        self.alive.strong_count() > 0
    }

    /// Sends an event, which is lost once the [`DeviceLink`] is gone.
    pub(crate) fn send(&self, event: DeviceEvent) {
        let _ = self.tx.send(event);
    }
}

/// Receiver of the [`DeviceEvent`]s of a thread that reads a device.
///
/// Dropping it stops the thread within about a second, which closes the device.
#[derive(Debug)]
pub struct DeviceLink {
    /// Device that the thread reads.
    device: DeviceInfo,
    /// Events of the thread.
    events: mpsc::Receiver<DeviceEvent>,
    /// Kept while the thread should run, which it watches through a [`Weak`].
    _alive: Arc<()>,
}

impl DeviceLink {
    /// Creates a [`DeviceLink`] of a device with its sending end.
    pub(crate) fn new(device: DeviceInfo) -> (EventSender, Self) {
        let (tx, events) = mpsc::channel();
        let alive = Arc::new(());
        let sender = EventSender {
            tx,
            alive: Arc::downgrade(&alive),
        };
        let link = Self {
            device,
            events,
            _alive: alive,
        };
        (sender, link)
    }

    /// Runs a function that reads a device on a thread of its own.
    ///
    /// It should return once [`EventSender::is_alive`] is false. An error disconnects the device.
    pub(crate) fn spawn<E: std::fmt::Display>(
        device: DeviceInfo,
        read: impl FnOnce(&EventSender) -> Result<(), E> + Send + 'static,
    ) -> Self {
        let (sender, link) = Self::new(device);
        thread::spawn(move || {
            if let Err(e) = read(&sender) {
                log::error!("device read loop error: {e}");
                sender.send(DeviceEvent::Disconnected);
            }
        });
        link
    }

    /// Returns the device that the thread reads.
    pub fn device(&self) -> &DeviceInfo {
        &self.device
    }

    /// Returns the events received so far, without waiting.
    pub fn try_iter(&self) -> TryIter<'_, DeviceEvent> {
        self.events.try_iter()
    }
}

/// Reads the device list of a [`HidApi`] again, which stays as it is on failure.
fn refresh(hid: &mut HidApi) {
    if let Err(e) = hid.refresh_devices() {
        log::warn!("failed to refresh HID devices: {e}");
    }
}

/// Returns the devices plugged in that [`connect`] can use, other than the keyboard.
///
/// Any USB serial port is among them, as only strokes tell whether it speaks Gemini PR.
pub fn devices(hid: &mut HidApi) -> Vec<DeviceInfo> {
    refresh(hid);
    let ports = gemini_pr::ports().into_iter().map(|name| DeviceInfo {
        machine: Machine::GeminiPr,
        name,
    });
    plover_hid::device_list(hid)
        .map(plover_hid::describe)
        .chain(ports)
        .collect()
}

/// Connects to the device of a [`MachineConfig`].
///
/// A keyboard follows the [`Modes`](keyboard::Modes), and types as usual while they do not suppress
/// it.
///
/// # Errors
///
/// Returns a [`ConnectError`] if the device is not found or cannot be used.
pub fn connect(
    config: &MachineConfig,
    hid: &mut HidApi,
    keyboard: &Arc<keyboard::Modes>,
) -> Result<DeviceLink, ConnectError> {
    let failed = |e: &dyn std::fmt::Display| ConnectError::Failed(e.to_string());
    match config.machine {
        Machine::PloverHid => {
            refresh(hid);
            let Some(info) = plover_hid::device_list(hid).next() else {
                return Err(ConnectError::NotFound(config.machine));
            };
            let device = info
                .open_device(hid)
                .map_err(|e| plover_hid::denied(info).unwrap_or_else(|| failed(&e)))?;
            let info = plover_hid::describe(info);
            Ok(plover_hid::spawn_hid_thread(info, device))
        }
        Machine::GeminiPr => gemini_pr::open(config.serial_port.as_deref()),
        Machine::Keyboard => keyboard::capture(Arc::clone(keyboard)).map_err(|e| match e {
            keyboard::CaptureError::Denied(permission) => ConnectError::Denied(permission),
            e => failed(&e),
        }),
    }
}
