//! Keys of a USB keyboard, by which a keyboard types on a computer with the US layout.

#[cfg(test)]
mod test;

use crate::key::{Key, Modifiers};

/// Key to press and release on a USB keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tap {
    /// Usage of the key in the keyboard page of the USB HID usage tables.
    pub usage: u8,
    /// Modifiers held with it, as in the first byte of a boot keyboard report.
    pub modifiers: u8,
}

/// Bit of the left shift key in [`Tap::modifiers`].
const SHIFT: u8 = 1 << 1;

/// Characters of the keys from usage `0x1E` on, without and with shift.
///
/// The spaces are for keys that type no character, or that [`usage_of`] knows.
const SYMBOLS: [&[u8]; 2] = [
    b"1234567890     -=[]\\ ;'`,./",
    b"!@#$%^&*()     _+{}| :\"~<>?",
];

/// Usage of the first key in [`SYMBOLS`].
const FIRST_SYMBOL: u8 = 0x1E;

/// Returns the usage of a character, and whether it needs shift.
fn usage_of(c: char) -> Option<(u8, bool)> {
    let byte = u8::try_from(c).ok()?;
    match byte {
        b'a'..=b'z' => return Some((0x04 + byte - b'a', false)),
        b'A'..=b'Z' => return Some((0x04 + byte - b'A', true)),
        b' ' => return Some((0x2C, false)),
        _ => {}
    }
    SYMBOLS.iter().zip([false, true]).find_map(|(row, shift)| {
        let i = row.iter().position(|&symbol| symbol == byte)?;
        // The usage after `|` is of a key that US keyboards lack.
        Some((FIRST_SYMBOL + u8::try_from(i).ok()?, shift))
    })
}

impl Tap {
    /// Returns the [`Tap`] of a [`Key`] with [`Modifiers`], or `None` for a character without a
    /// key.
    pub fn of(key: Key, modifiers: Modifiers) -> Option<Self> {
        let (usage, shift) = match key {
            Key::Return => (0x28, false),
            Key::Escape => (0x29, false),
            Key::Backspace => (0x2A, false),
            Key::Tab => (0x2B, false),
            Key::F(n @ 1..=12) => (0x39 + n, false),
            Key::F(n @ 13..=24) => (0x5B + n, false),
            Key::F(_) => return None,
            Key::CapsLock => (0x39, false),
            Key::Print => (0x46, false),
            Key::ScrollLock => (0x47, false),
            Key::Pause => (0x48, false),
            Key::Insert => (0x49, false),
            Key::Home => (0x4A, false),
            Key::PageUp => (0x4B, false),
            Key::Delete => (0x4C, false),
            Key::End => (0x4D, false),
            Key::PageDown => (0x4E, false),
            Key::Right => (0x4F, false),
            Key::Left => (0x50, false),
            Key::Down => (0x51, false),
            Key::Up => (0x52, false),
            Key::NumLock => (0x53, false),
            Key::Keypad(c) => match c {
                '/' => (0x54, false),
                '*' => (0x55, false),
                '-' => (0x56, false),
                '+' => (0x57, false),
                '1'..='9' => (0x59 + c as u8 - b'1', false),
                '0' => (0x62, false),
                '.' => (0x63, false),
                '=' => (0x67, false),
                ',' => (0x85, false),
                _ => return None,
            },
            Key::KeypadEnter => (0x58, false),
            Key::Menu => (0x65, false),
            Key::AudioMute => (0x7F, false),
            Key::AudioRaiseVolume => (0x80, false),
            Key::AudioLowerVolume => (0x81, false),
            // The HID tables name these `International2`, `International4` and `International5`.
            Key::HiraganaKatakana => (0x88, false),
            Key::Henkan => (0x8A, false),
            Key::Muhenkan => (0x8B, false),
            // The HID tables name these `LANG1` to `LANG5`.
            Key::Hangul => (0x90, false),
            Key::HangulHanja => (0x91, false),
            Key::Katakana => (0x92, false),
            Key::Hiragana => (0x93, false),
            Key::ZenkakuHankaku => (0x94, false),
            // These are in the page of consumer controls, which keyboards send apart.
            Key::AudioPlay | Key::AudioStop | Key::AudioPrev | Key::AudioNext => return None,
            Key::Kanji | Key::EisuToggle => return None,
            Key::Char(c) | Key::Press(c) => usage_of(c)?,
        };
        let held = [
            (Modifiers::CTRL, 1 << 0),
            (Modifiers::SHIFT, SHIFT),
            (Modifiers::ALT, 1 << 2),
            (Modifiers::SUPER, 1 << 3),
        ];
        let held = held
            .iter()
            .filter(|(modifier, _)| modifiers.contains(*modifier));
        let held = held.fold(0, |bits, (_, bit)| bits | bit);
        Some(Self {
            usage,
            modifiers: if shift { held | SHIFT } else { held },
        })
    }
}
