//! Passport protocol: steno chords sent as text over a serial port, such as
//! `<123/S0T8K0/checksum>`.
//!
//! Each key has a hexadecimal digit that tells how deep it was pressed.

#[cfg(test)]
mod test;

use crate::input::plover_hid::{self, Bitmask};

/// Names of the keys, each with the Plover HID keys that it stands for by default.
///
/// `!`, `^` and `+` are not on a Plover HID device.
#[rustfmt::skip]
pub const KEYS: [(char, &[&str]); 28] = [
    ('#', &["#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8", "#9", "#A", "#B", "#C"]),
    ('S', &["S1-"]), ('T', &["T-"]), ('P', &["P-"]), ('H', &["H-"]), ('~', &["*1", "*3"]),
    ('F', &["-F"]), ('N', &["-P"]), ('L', &["-L"]), ('Y', &["-T"]), ('D', &["-D"]),
    ('C', &["S2-"]), ('K', &["K-"]), ('W', &["W-"]), ('R', &["R-"]), ('*', &["*2", "*4"]),
    ('Q', &["-R"]), ('B', &["-B"]), ('G', &["-G"]), ('X', &["-S"]), ('Z', &["-Z"]),
    ('A', &["A-"]), ('O', &["O-"]), ('E', &["-E"]), ('U', &["-U"]),
    ('!', &[]), ('^', &[]), ('+', &[]),
];

/// Least digit of a key that counts as pressed.
const PRESSED: u32 = 8;

/// Longest packet, far above that of every key.
const MAX_LEN: usize = 256;

/// Returns the bits in a Plover HID report of the keys that a key stands for, by its bit.
pub fn hid_bits(bit: usize) -> Vec<usize> {
    let names = KEYS.get(bit).map_or(&[][..], |key| key.1);
    names
        .iter()
        .filter_map(|n| plover_hid::key_bit(n))
        .collect()
}

/// Reads the keys of a packet without its angle brackets, or returns `None` if it is not valid.
///
/// The checksum is not checked, as in Plover.
fn parse_packet(packet: &[u8]) -> Option<Bitmask> {
    let keys = packet.split(|&b| b == b'/').nth(1)?;
    let mut held = 0;
    for pair in keys.chunks(2) {
        let &[name, depth] = pair else {
            return None;
        };
        let is_pressed = char::from(depth).to_digit(16)? >= PRESSED;
        let bit = KEYS.iter().position(|key| key.0 == char::from(name));
        if let Some(bit) = bit.filter(|_| is_pressed) {
            held |= 1 << bit;
        }
    }
    Some(Bitmask(held))
}

/// Splits the bytes of a serial port into packets.
#[derive(Debug, Clone, Default)]
pub struct PacketReader {
    /// Bytes of the packet so far after its first one, or `None` before that.
    packet: Option<Vec<u8>>,
}

impl PacketReader {
    /// Takes a byte, and returns the keys of the packet that it completes, if it is a valid one.
    pub fn push(&mut self, byte: u8) -> Option<Bitmask> {
        match byte {
            b'<' => self.packet = Some(Vec::new()),
            b'>' => return parse_packet(&self.packet.take()?),
            _ => {
                let packet = self.packet.as_mut()?;
                packet.push(byte);
                if packet.len() > MAX_LEN {
                    self.packet = None;
                }
            }
        }
        None
    }
}
