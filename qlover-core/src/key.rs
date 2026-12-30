//! Keys to tap on the computer, with their modifiers.

use bitflags::bitflags;

bitflags! {
    /// Modifier keys held alongside a [`Key`].
    ///
    /// Each modifier applies only to the key it is attached to. [`SHIFT`](Self::SHIFT) adds to the
    /// shift that a [`Key::Char`] needs by itself, as `Char('A')` already implies it.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Modifiers: u8 {
        /// Control key.
        const CTRL  = 1 << 0;
        /// Alt key, or Option on macOS.
        const ALT   = 1 << 1;
        /// Shift key.
        const SHIFT = 1 << 2;
        /// Super key, or Command on macOS.
        const SUPER = 1 << 3;
    }
}

/// Key to tap, other than a modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// Backspace key.
    Backspace,
    /// Return key.
    Return,
    /// Tab key.
    Tab,
    /// Escape key.
    Escape,
    /// Forward delete key.
    Delete,
    /// Insert key.
    Insert,
    /// Home key.
    Home,
    /// End key.
    End,
    /// Page up key.
    PageUp,
    /// Page down key.
    PageDown,
    /// Left arrow key.
    Left,
    /// Right arrow key.
    Right,
    /// Up arrow key.
    Up,
    /// Down arrow key.
    Down,
    /// Function key from F1 to F12, by its number.
    F(u8),
    /// Key that turns the input method on, as `かな` of a Japanese keyboard does.
    ImeOn,
    /// Key that turns the input method off, as `英数` of a Japanese keyboard does.
    ImeOff,
    /// Key that types a character, with the shift it needs.
    ///
    /// Some backends type the character without its key, which input methods do not read.
    Char(char),
    /// Key that types a character, pressed for an input method to read, with the shift it needs.
    ///
    /// A character without a key is typed as [`Char`](Self::Char).
    Press(char),
}

impl Key {
    /// Keys that type no character, in no particular order.
    pub const NAMED: [Key; 28] = [
        Key::Backspace,
        Key::Return,
        Key::Tab,
        Key::Escape,
        Key::Delete,
        Key::Insert,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::F(1),
        Key::F(2),
        Key::F(3),
        Key::F(4),
        Key::F(5),
        Key::F(6),
        Key::F(7),
        Key::F(8),
        Key::F(9),
        Key::F(10),
        Key::F(11),
        Key::F(12),
        Key::ImeOn,
        Key::ImeOff,
    ];

    /// Returns the X11 keysym of a key that types no character, or `None` for [`Key::Char`],
    /// [`Key::Press`] and a function key past F12.
    pub fn keysym(self) -> Option<u32> {
        Some(match self {
            Key::Backspace => 0xFF08,
            Key::Tab => 0xFF09,
            Key::Return => 0xFF0D,
            Key::Escape => 0xFF1B,
            Key::Home => 0xFF50,
            Key::Left => 0xFF51,
            Key::Up => 0xFF52,
            Key::Right => 0xFF53,
            Key::Down => 0xFF54,
            Key::PageUp => 0xFF55,
            Key::PageDown => 0xFF56,
            Key::End => 0xFF57,
            Key::Insert => 0xFF63,
            Key::Delete => 0xFFFF,
            Key::F(n @ 1..=12) => 0xFFBD + u32::from(n),
            // `Hiragana`, and `Zenkaku_Hankaku`, which turns it on and off in turn.
            Key::ImeOn => 0xFF25,
            Key::ImeOff => 0xFF2A,
            Key::F(_) | Key::Char(_) | Key::Press(_) => return None,
        })
    }
}

/// Returns the [`Key`] that types a character, pressing Return for a line break and Tab for a tab.
pub fn char_key(c: char) -> Key {
    match c {
        '\n' | '\r' => Key::Return,
        '\t' => Key::Tab,
        c => Key::Char(c),
    }
}

/// Returns the [`Key`] to press for a character, like [`char_key`].
pub fn press_key(c: char) -> Key {
    match char_key(c) {
        Key::Char(c) => Key::Press(c),
        key => key,
    }
}
