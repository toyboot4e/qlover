//! Keys of a steno machine as older protocols have them, with one key each for `S-`, `*` and `#`.

#[cfg(test)]
pub(super) mod test;

use crate::input::plover_hid;

/// Name of each key, as in Plover.
///
/// Only Stentura has the last one, the stenomark `^`.
#[rustfmt::skip]
pub const KEY_NAMES: [&str; 24] = [
    "#", "S-", "T-", "K-", "P-", "W-", "H-", "R-",
    "A-", "O-", "*", "-E", "-U", "-F", "-R", "-P",
    "-B", "-L", "-G", "-T", "-S", "-D", "-Z", "^",
];

/// Number of the [`KEY_NAMES`] without the stenomark.
pub const KEY_COUNT: usize = KEY_NAMES.len() - 1;

/// Returns the bits in a Plover HID report of the keys that a key stands for, by its bit.
///
/// `S-`, `*` and `#` are several keys there.
pub fn hid_bits(bit: usize) -> Vec<usize> {
    let Some(&name) = KEY_NAMES.get(bit) else {
        return Vec::new();
    };
    plover_hid::KEY_NAMES
        .iter()
        .filter(|hid| plover_hid::steno_name(hid) == name)
        .filter_map(|hid| plover_hid::key_bit(hid))
        .collect()
}
