//! Plover HID protocol: steno chords sent as 64-bit key bitmasks over USB HID.

#[cfg(not(target_family = "wasm"))]
mod device;
#[cfg(test)]
mod test;

#[cfg(not(target_family = "wasm"))]
pub use device::{READ_TIMEOUT_MS, describe, device_list, spawn_hid_thread};
#[cfg(not(target_family = "wasm"))]
pub(crate) use device::{denied, missing};

/// Report ID of the Plover HID key reports.
const REPORT_ID: u8 = 0x50;

/// Keys pressed on a device, one bit per key as in
/// [`Machine::key_name`](crate::input::Machine::key_name).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bitmask(pub u64);

/// English steno key names, such as `"T-"`, of the bits of a Plover HID report from bit 63 down.
///
/// Each system maps these names to its own keys. The bits after them, 25 to 0 (X1 to X26), have no
/// name.
#[rustfmt::skip]
pub const KEY_NAMES: [&str; 38] = [
    "S1-", "T-", "K-", "P-", "W-", "H-", "R-", "A-",
    "O-", "*1", "-E", "-U", "-F", "-R", "-P", "-B",
    "-L", "-G", "-T", "-S", "-D", "-Z", "#1", "S2-",
    "*2", "*3", "*4", "#2", "#3", "#4", "#5", "#6",
    "#7", "#8", "#9", "#A", "#B", "#C",
];

/// Returns the name in [`KEY_NAMES`] of a bit of a Plover HID report.
pub fn key_name(bit: usize) -> Option<&'static str> {
    KEY_NAMES.get(63usize.checked_sub(bit)?).copied()
}

/// Returns the bit of a Plover HID report that a key name, such as `S1-` or `X1`, sets.
pub fn key_bit(name: &str) -> Option<usize> {
    if let Some(n) = name.strip_prefix('X').and_then(|n| n.parse::<usize>().ok()) {
        return (1..=26).contains(&n).then(|| 26 - n);
    }
    KEY_NAMES
        .iter()
        .position(|&key| key == name)
        .map(|i| 63 - i)
}

/// Returns the name of the steno key that a key in [`KEY_NAMES`] is named after, as `S-` of `S1-`.
pub fn steno_name(name: &str) -> String {
    if name.starts_with('#') {
        return "#".to_owned();
    }
    name.replace(|c: char| c.is_ascii_digit(), "")
}

/// Reads the held keys from one input report of a Plover HID device.
///
/// The report data excludes the report ID byte. Returns `None` for a report of another ID or one
/// shorter than 8 bytes.
pub fn parse_report(report_id: u8, data: &[u8]) -> Option<Bitmask> {
    if report_id != REPORT_ID {
        return None;
    }
    let keys = data.first_chunk::<8>()?;
    Some(Bitmask(u64::from_be_bytes(*keys)))
}
