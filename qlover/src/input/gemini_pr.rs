//! Gemini PR protocol: steno chords sent as packets of six bytes over a serial port.
//!
//! The device tells when a chord is complete, so each packet is a chord whatever the
//! [`ChordMode`](crate::input::chord::ChordMode).

#[cfg(not(target_family = "wasm"))]
mod device;
#[cfg(test)]
mod test;

#[cfg(not(target_family = "wasm"))]
pub use device::{open, port_choices, ports};

use crate::input::plover_hid::{self, Bitmask};

/// Number of bytes of a packet.
pub const PACKET_LEN: usize = 6;

/// Bit that only the first byte of a packet has.
const FIRST_BYTE: u8 = 0x80;

/// Name of each key bit of a packet, as in Plover: seven for each byte, from the bit below the
/// highest one.
///
/// Those that Plover HID lacks have no name.
pub const STENO_KEY_CHART: [[Option<&str>; 7]; PACKET_LEN] = [
    [
        None,
        Some("#1"),
        Some("#2"),
        Some("#3"),
        Some("#4"),
        Some("#5"),
        Some("#6"),
    ],
    [
        Some("S1-"),
        Some("S2-"),
        Some("T-"),
        Some("K-"),
        Some("P-"),
        Some("W-"),
        Some("H-"),
    ],
    [
        Some("R-"),
        Some("A-"),
        Some("O-"),
        Some("*1"),
        Some("*2"),
        None,
        None,
    ],
    [
        None,
        Some("*3"),
        Some("*4"),
        Some("-E"),
        Some("-U"),
        Some("-F"),
        Some("-R"),
    ],
    [
        Some("-P"),
        Some("-B"),
        Some("-L"),
        Some("-G"),
        Some("-T"),
        Some("-S"),
        Some("-D"),
    ],
    [
        Some("#7"),
        Some("#8"),
        Some("#9"),
        Some("#A"),
        Some("#B"),
        Some("#C"),
        Some("-Z"),
    ],
];

/// Reads the keys of a packet, whose first byte alone should have the [`FIRST_BYTE`] bit.
fn parse_packet(packet: [u8; PACKET_LEN]) -> Bitmask {
    let mut bits = 0;
    for (byte, names) in packet.into_iter().zip(STENO_KEY_CHART) {
        for (i, name) in names.into_iter().enumerate() {
            if byte & (FIRST_BYTE >> (i + 1)) != 0
                && let Some(bit) = name.and_then(plover_hid::key_bit)
            {
                bits |= 1 << bit;
            }
        }
    }
    Bitmask(bits)
}

/// Splits the bytes of a serial port into packets.
#[derive(Debug, Clone, Default)]
pub struct PacketReader {
    /// Bytes of the packet so far, starting with a first byte.
    packet: Vec<u8>,
}

impl PacketReader {
    /// Takes a byte, and returns the keys of the packet that it completes, if any.
    ///
    /// Bytes that do not follow a first byte are dropped, and a first byte always starts a new
    /// packet, so that reading recovers from lost bytes.
    pub fn push(&mut self, byte: u8) -> Option<Bitmask> {
        if byte & FIRST_BYTE != 0 {
            self.packet.clear();
        } else if self.packet.is_empty() {
            return None;
        }
        self.packet.push(byte);
        let packet = <[u8; PACKET_LEN]>::try_from(self.packet.as_slice()).ok()?;
        self.packet.clear();
        Some(parse_packet(packet))
    }
}
