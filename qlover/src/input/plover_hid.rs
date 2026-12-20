//! Plover HID protocol: steno chords sent as 64-bit key bitmasks over USB HID.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hidapi::HidApi;

/// Report ID of the Plover HID key reports.
const REPORT_ID: u8 = 0x50;

/// Returns whether a [`hidapi::DeviceInfo`] has the usage page and usage of Plover HID.
fn is_plover_hid(dev_info: &hidapi::DeviceInfo) -> bool {
    const USAGE_PAGE: u16 = 0xFF50;
    const USAGE: u16 = 0x4C56;
    dev_info.usage_page() == USAGE_PAGE && dev_info.usage() == USAGE
}

/// Keys pressed on a Plover HID device, one bit per entry of [`STENO_KEY_CHART`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bitmask(pub u64);

/// Chord detection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChordMode {
    /// Emit chord when all keys are released.
    AllKeysUp,

    /// Emit chord as soon as any key is released.
    FirstUp,
}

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

/// Spawns a thread that reads chords from a [`hidapi::HidDevice`], and returns the receiver of its
/// [`HidEvent`]s.
///
/// The thread sends [`HidEvent::Disconnected`] when reading fails.
pub fn spawn_hid_thread(device: hidapi::HidDevice, mode: ChordMode) -> mpsc::Receiver<HidEvent> {
    let (tx, rx) = mpsc::channel();

    thread::spawn(move || {
        if let Err(e) = hid_read_loop(&device, &tx, mode) {
            log::error!("HID read loop error: {}", e);
            let _ = tx.send(HidEvent::Disconnected);
        }
    });

    rx
}

/// Events from the HID thread.
#[derive(Debug)]
pub enum HidEvent {
    /// Keys of a chord, not yet validated against a
    /// [`StenoKeyboardLayout`](crate::model::keys::StenoKeyboardLayout).
    StrokeBits(Bitmask),
    /// Reading from the device failed, and the HID thread stopped.
    Disconnected,
}

/// Sends the chords of a [`hidapi::HidDevice`] as [`HidEvent`]s, detected by a [`ChordMode`].
///
/// Returns when the receiver is dropped or reading fails.
fn hid_read_loop(
    device: &hidapi::HidDevice,
    tx: &mpsc::Sender<HidEvent>,
    mode: ChordMode,
) -> hidapi::HidResult<()> {
    let mut buf = [0u8; 64];
    let mut acc: u64 = 0;
    let mut sent_first_up = false;

    loop {
        // TODO: is this timeout OK?
        let n = device.read_timeout(&mut buf, 1000)?;

        if n < 9 || buf[0] != REPORT_ID {
            continue;
        }

        let current_stroke = u64::from_be_bytes([
            buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7], buf[8],
        ]);

        match mode {
            ChordMode::AllKeysUp => {
                // Accumulate pressed keys
                acc |= current_stroke;
                if current_stroke == 0 && acc != 0 {
                    // Released
                    let bits = Bitmask(acc);
                    acc = 0;
                    if tx.send(HidEvent::StrokeBits(bits)).is_err() {
                        // nobody is listening
                        return Ok(());
                    }
                }
            }
            ChordMode::FirstUp => {
                if !sent_first_up {
                    // Handle release
                    if acc & !current_stroke != 0 {
                        let bits = Bitmask(acc);
                        sent_first_up = true;
                        if tx.send(HidEvent::StrokeBits(bits)).is_err() {
                            return Ok(());
                        }
                    }
                }
                if current_stroke & !acc != 0u64 {
                    sent_first_up = false;
                }
                // Snapshot current state
                acc = current_stroke;
            }
        }
    }
}

/// Spawns a thread that sends an empty [`HidEvent::StrokeBits`] every second, for testing without a
/// device.
pub fn spawn_mock_hid_thread() -> mpsc::Receiver<HidEvent> {
    let (tx, rx) = mpsc::channel();

    thread::spawn(move || {
        // Just keep the sender alive until main thread drops receiver
        loop {
            thread::sleep(Duration::from_secs(1));
            if tx.send(HidEvent::StrokeBits(Bitmask(0))).is_err() {
                break;
            }
        }
    });

    rx
}
