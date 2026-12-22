//! Plover HID devices read through [`hidapi`].

use std::sync::{Arc, Weak, mpsc};
use std::thread;
use std::time::Duration;

use hidapi::HidApi;

use super::{Bitmask, parse_report};

/// Returns whether a [`hidapi::DeviceInfo`] has the usage page and usage of Plover HID.
fn is_plover_hid(dev_info: &hidapi::DeviceInfo) -> bool {
    const USAGE_PAGE: u16 = 0xFF50;
    const USAGE: u16 = 0x4C56;
    dev_info.usage_page() == USAGE_PAGE && dev_info.usage() == USAGE
}

/// Opens the first Plover HID device in the device list of a [`HidApi`].
///
/// Returns `None` if the list has no Plover HID device.
pub fn open_device(api: &HidApi) -> Option<hidapi::HidResult<hidapi::HidDevice>> {
    api.device_list().find_map(|dev_info| {
        if is_plover_hid(dev_info) {
            Some(dev_info.open_device(api))
        } else {
            None
        }
    })
}

/// Receiver of the [`HidEvent`]s of a thread that [`spawn_hid_thread`] started.
///
/// Dropping it stops the thread within [`READ_TIMEOUT_MS`], which closes the device.
#[derive(Debug)]
pub struct HidLink {
    /// Events of the thread.
    events: mpsc::Receiver<HidEvent>,
    /// Kept while the thread should run, which it watches through a [`Weak`].
    _alive: Arc<()>,
}

impl HidLink {
    /// Returns the events received so far, without waiting.
    pub fn try_iter(&self) -> mpsc::TryIter<'_, HidEvent> {
        self.events.try_iter()
    }
}

/// Longest wait for a report before the HID thread checks whether its [`HidLink`] is gone.
pub const READ_TIMEOUT_MS: i32 = 1000;

/// Spawns a thread that reads the key states of a [`hidapi::HidDevice`], and returns the
/// [`HidLink`] of its [`HidEvent`]s.
///
/// The thread sends [`HidEvent::Disconnected`] when reading fails.
pub fn spawn_hid_thread(device: hidapi::HidDevice) -> HidLink {
    let (tx, events) = mpsc::channel();
    let alive = Arc::new(());
    let watch = Arc::downgrade(&alive);

    thread::spawn(move || {
        if let Err(e) = hid_read_loop(&device, &tx, &watch) {
            log::error!("HID read loop error: {}", e);
            let _ = tx.send(HidEvent::Disconnected);
        }
    });

    HidLink {
        events,
        _alive: alive,
    }
}

/// Event that the HID thread sends.
#[derive(Debug)]
pub enum HidEvent {
    /// Keys held now, as one report of the device.
    Keys(Bitmask),
    /// Reading from the device failed, and the HID thread stopped.
    Disconnected,
}

/// Sends the key states of a [`hidapi::HidDevice`] as [`HidEvent::Keys`].
///
/// Returns when the [`HidLink`] is dropped or reading fails.
fn hid_read_loop(
    device: &hidapi::HidDevice,
    tx: &mpsc::Sender<HidEvent>,
    alive: &Weak<()>,
) -> hidapi::HidResult<()> {
    let mut buf = [0u8; 64];
    loop {
        let n = device.read_timeout(&mut buf, READ_TIMEOUT_MS)?;
        if alive.strong_count() == 0 {
            return Ok(());
        }
        let Some((&id, data)) = buf[..n].split_first() else {
            continue;
        };
        let Some(keys) = parse_report(id, data) else {
            continue;
        };
        if tx.send(HidEvent::Keys(keys)).is_err() {
            return Ok(());
        }
    }
}

/// Spawns a thread that sends an empty [`HidEvent::Keys`] every second, for testing without a
/// device.
pub fn spawn_mock_hid_thread() -> mpsc::Receiver<HidEvent> {
    let (tx, rx) = mpsc::channel();

    thread::spawn(move || {
        // Just keep the sender alive until main thread drops receiver
        loop {
            thread::sleep(Duration::from_secs(1));
            if tx.send(HidEvent::Keys(Bitmask(0))).is_err() {
                break;
            }
        }
    });

    rx
}
