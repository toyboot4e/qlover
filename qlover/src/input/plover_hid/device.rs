//! Plover HID devices read through [`hidapi`].

use hidapi::HidApi;

use super::parse_report;
use crate::input::{ConnectError, DeviceEvent, DeviceInfo, DeviceLink, Machine, link::EventSender};
#[cfg(target_os = "linux")]
use crate::permission;
use crate::permission::Permission;

/// Returns whether a [`hidapi::DeviceInfo`] has the usage page and usage of Plover HID.
fn is_plover_hid(dev_info: &hidapi::DeviceInfo) -> bool {
    const USAGE_PAGE: u16 = 0xFF50;
    const USAGE: u16 = 0x4C56;
    dev_info.usage_page() == USAGE_PAGE && dev_info.usage() == USAGE
}

/// Returns the Plover HID devices in the device list of a [`HidApi`].
pub fn device_list(api: &HidApi) -> impl Iterator<Item = &hidapi::DeviceInfo> {
    api.device_list().filter(|info| is_plover_hid(info))
}

/// Returns a Plover HID device as a user recognizes it, by its USB identifiers if it has no name.
pub fn describe(info: &hidapi::DeviceInfo) -> DeviceInfo {
    let name = info.product_string().map(str::trim);
    DeviceInfo {
        machine: Machine::PloverHid,
        name: name.filter(|n| !n.is_empty()).map_or_else(
            || format!("{:04x}:{:04x}", info.vendor_id(), info.product_id()),
            str::to_owned,
        ),
        path: info.path().to_string_lossy().into_owned(),
    }
}

/// Returns the error of a device that the system does not let qlover open, or `None` if opening it
/// failed for another reason.
pub(crate) fn denied(info: &hidapi::DeviceInfo) -> Option<ConnectError> {
    // `hidapi` only tells the reason as text.
    #[cfg(target_os = "linux")]
    if let Ok(path) = info.path().to_str()
        && permission::is_denied(path, true, true)
    {
        return Some(ConnectError::Denied(Permission::Hidraw {
            vendor: info.vendor_id(),
            product: info.product_id(),
        }));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = info;
    None
}

/// Returns the permissions that reading the devices plugged in lacks.
pub(crate) fn missing(hid: &hidapi::HidApi) -> Vec<Permission> {
    let denied = device_list(hid).filter_map(denied);
    let missing = denied.filter_map(|e| match e {
        ConnectError::Denied(permission) => Some(permission),
        _ => None,
    });
    missing.collect()
}

/// Longest wait for a report before the thread checks whether its [`DeviceLink`] is gone.
pub const READ_TIMEOUT_MS: i32 = 1000;

/// Spawns a thread that reads the key states of a [`hidapi::HidDevice`].
pub fn spawn_hid_thread(info: DeviceInfo, device: hidapi::HidDevice) -> DeviceLink {
    DeviceLink::spawn(info, move |events| hid_read_loop(&device, events))
}

/// Sends the key states of a [`hidapi::HidDevice`] as [`DeviceEvent::Keys`].
///
/// Returns when the [`DeviceLink`] is dropped or reading fails.
fn hid_read_loop(device: &hidapi::HidDevice, events: &EventSender) -> hidapi::HidResult<()> {
    let mut buf = [0u8; 64];
    loop {
        let n = device.read_timeout(&mut buf, READ_TIMEOUT_MS)?;
        if !events.is_alive() {
            return Ok(());
        }
        let Some((&id, data)) = buf[..n].split_first() else {
            continue;
        };
        if let Some(keys) = parse_report(id, data) {
            events.send(DeviceEvent::Keys(keys));
        }
    }
}
