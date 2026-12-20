//! Plover HID devices read through [`hidapi`].

use std::sync::mpsc;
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

/// Spawns a thread that reads the key states of a [`hidapi::HidDevice`], and returns the receiver
/// of its [`HidEvent`]s.
///
/// The thread sends [`HidEvent::Disconnected`] when reading fails.
pub fn spawn_hid_thread(device: hidapi::HidDevice) -> mpsc::Receiver<HidEvent> {
    let (tx, rx) = mpsc::channel();

    thread::spawn(move || {
        if let Err(e) = hid_read_loop(&device, &tx) {
            log::error!("HID read loop error: {}", e);
            let _ = tx.send(HidEvent::Disconnected);
        }
    });

    rx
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
/// Returns when the receiver is dropped or reading fails.
fn hid_read_loop(device: &hidapi::HidDevice, tx: &mpsc::Sender<HidEvent>) -> hidapi::HidResult<()> {
    let mut buf = [0u8; 64];
    loop {
        // TODO: is this timeout OK?
        let n = device.read_timeout(&mut buf, 1000)?;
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
