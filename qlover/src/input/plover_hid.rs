//! Plover HID protocol: steno chords sent as 64-bit key bitmasks over USB HID.

#[cfg(not(target_family = "wasm"))]
mod device;
#[cfg(test)]
mod test;

#[cfg(not(target_family = "wasm"))]
pub use device::{
    HidEvent, HidLink, READ_TIMEOUT_MS, open_device, spawn_hid_thread, spawn_mock_hid_thread,
};

/// Report ID of the Plover HID key reports.
const REPORT_ID: u8 = 0x50;

/// Keys pressed on a Plover HID device, one bit per entry of [`STENO_KEY_CHART`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bitmask(pub u64);

/// Maps each bit of a Plover HID report to an English steno key name, such as `"T-"`.
///
/// Each system maps these names to its own keys. Bits 0 to 25 (X1 to X26) have no name.
pub const STENO_KEY_CHART: [Option<&str>; 64] = {
    let mut chart: [Option<&str>; 64] = [None; 64];

    // Bits 63..56
    chart[63] = Some("S1-");
    chart[62] = Some("T-");
    chart[61] = Some("K-");
    chart[60] = Some("P-");
    chart[59] = Some("W-");
    chart[58] = Some("H-");
    chart[57] = Some("R-");
    chart[56] = Some("A-");

    // Bits 55..48
    chart[55] = Some("O-");
    chart[54] = Some("*1");
    chart[53] = Some("-E");
    chart[52] = Some("-U");
    chart[51] = Some("-F");
    chart[50] = Some("-R");
    chart[49] = Some("-P");
    chart[48] = Some("-B");

    // Bits 47..40
    chart[47] = Some("-L");
    chart[46] = Some("-G");
    chart[45] = Some("-T");
    chart[44] = Some("-S");
    chart[43] = Some("-D");
    chart[42] = Some("-Z");
    chart[41] = Some("#1");
    chart[40] = Some("S2-");

    // Bits 39..32
    chart[39] = Some("*2");
    chart[38] = Some("*3");
    chart[37] = Some("*4");
    chart[36] = Some("#2");
    chart[35] = Some("#3");
    chart[34] = Some("#4");
    chart[33] = Some("#5");
    chart[32] = Some("#6");

    // Bits 31..24
    chart[31] = Some("#7");
    chart[30] = Some("#8");
    chart[29] = Some("#9");
    chart[28] = Some("#A");
    chart[27] = Some("#B");
    chart[26] = Some("#C");

    // Bits 25..0: X1-X26 (unused)
    chart
};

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
