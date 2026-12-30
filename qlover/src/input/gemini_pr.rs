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

use crate::input::plover_hid::Bitmask;

/// Number of bytes of a packet.
pub const PACKET_LEN: usize = 6;

/// Bit that only the first byte of a packet has.
const FIRST_BYTE: u8 = 0x80;

/// Number of key bits in each byte of a packet, below the highest bit.
const KEYS_PER_BYTE: usize = 7;

/// Name of each key of a packet, as in Plover, from the bit below the highest one of each byte.
///
/// `Fn`, `pwr`, `res1` and `res2` are not on a Plover HID device.
#[rustfmt::skip]
pub const KEY_NAMES: [&str; PACKET_LEN * KEYS_PER_BYTE] = [
    "Fn", "#1", "#2", "#3", "#4", "#5", "#6",
    "S1-", "S2-", "T-", "K-", "P-", "W-", "H-",
    "R-", "A-", "O-", "*1", "*2", "res1", "res2",
    "pwr", "*3", "*4", "-E", "-U", "-F", "-R",
    "-P", "-B", "-L", "-G", "-T", "-S", "-D",
    "#7", "#8", "#9", "#A", "#B", "#C", "-Z",
];

/// Reads the keys of a packet, whose first byte alone should have the [`FIRST_BYTE`] bit.
fn parse_packet(packet: [u8; PACKET_LEN]) -> Bitmask {
    let held = (0..KEY_NAMES.len()).filter(|bit| {
        let byte = packet[bit / KEYS_PER_BYTE];
        byte & (FIRST_BYTE >> (bit % KEYS_PER_BYTE + 1)) != 0
    });
    Bitmask(held.fold(0, |bits, bit| bits | 1 << bit))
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
