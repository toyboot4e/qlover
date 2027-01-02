//! TX Bolt protocol: steno chords sent as one to four bytes over a serial port, one for each set of
//! keys that has any pressed.
//!
//! Nothing marks the end of a chord but its last set, a byte of the same or an earlier set, or
//! silence.

#[cfg(test)]
mod test;

use crate::input::{plover_hid::Bitmask, steno_keys::KEY_COUNT};

/// Number of keys in each set but the last one, below the two bits that number the set.
const KEYS_PER_SET: usize = 6;

/// Set that always ends a chord, of five keys.
const LAST_SET: u8 = 3;

/// Gathers the bytes of a serial port into chords.
#[derive(Debug, Clone, Default)]
pub struct PacketReader {
    /// Keys of the chord so far.
    keys: u64,
    /// Set of the last byte of the chord so far.
    last_set: u8,
}

impl PacketReader {
    /// Takes a byte, and returns the keys of the chord that it completes, if any.
    pub fn push(&mut self, byte: u8) -> Option<Bitmask> {
        let set = byte >> KEYS_PER_SET;
        let before = (set <= self.last_set).then(|| self.finish()).flatten();
        self.last_set = set;
        let first = usize::from(set) * KEYS_PER_SET;
        for i in (0..KEYS_PER_SET).filter(|i| byte & (1 << i) != 0) {
            // `#` is the last key here, but the first one of `KEY_NAMES`.
            if first + i < KEY_COUNT {
                self.keys |= 1 << ((first + i + 1) % KEY_COUNT);
            }
        }
        // No chord ends twice, as the last set always follows an earlier one.
        if set == LAST_SET {
            self.finish()
        } else {
            before
        }
    }

    /// Ends the chord so far, as silence does, and returns its keys unless there are none.
    ///
    /// An idle device sends a byte without keys now and then.
    pub fn finish(&mut self) -> Option<Bitmask> {
        let keys = std::mem::take(self).keys;
        (keys != 0).then_some(Bitmask(keys))
    }
}
