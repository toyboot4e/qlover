//! Protocol of `ProCAT` writers: steno chords sent as packets of four bytes over a serial port.

#[cfg(test)]
mod test;

use crate::input::{plover_hid::Bitmask, steno_keys::KEY_COUNT};

/// Number of bytes of a packet.
pub const PACKET_LEN: usize = 4;

/// Last byte of a packet.
const LAST_BYTE: u8 = 0xFF;

/// Reads the keys of a packet, or returns `None` if it is not valid.
fn parse_packet(packet: [u8; PACKET_LEN]) -> Option<Bitmask> {
    let [a, b, c, last] = packet;
    // The keys are in the order of `KEY_NAMES`, from the second highest bit down.
    let bits = u32::from_be_bytes([0, a, b, c]);
    if bits >> KEY_COUNT != 0 || last != LAST_BYTE {
        return None;
    }
    let held = (0..KEY_COUNT).filter(|i| bits & (1 << (KEY_COUNT - 1 - i)) != 0);
    Some(Bitmask(held.fold(0, |keys, i| keys | 1 << i)))
}

/// Splits the bytes of a serial port into packets.
#[derive(Debug, Clone, Default)]
pub struct PacketReader {
    /// Bytes of the packet so far.
    packet: Vec<u8>,
}

impl PacketReader {
    /// Takes a byte, and returns the keys of the packet that it completes, if it is a valid one.
    pub fn push(&mut self, byte: u8) -> Option<Bitmask> {
        self.packet.push(byte);
        let packet = <[u8; PACKET_LEN]>::try_from(self.packet.as_slice()).ok()?;
        self.packet.clear();
        // Looking for a packet that starts at a later byte would read strokes into the noise of a
        // cable of the wrong polarity.
        parse_packet(packet)
    }

    /// Drops the packet so far, as silence does, so that reading recovers from lost bytes.
    pub fn reset(&mut self) {
        self.packet.clear();
    }
}
