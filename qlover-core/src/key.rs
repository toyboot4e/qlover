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
    /// Function key from F1 to F24, by its number.
    F(u8),
    /// Key of the numeric keypad by what it types, one of `0123456789+-*/.,=`.
    ///
    /// The digits and the decimal point type as Num Lock has them on Linux, as the keys themselves
    /// do.
    Keypad(char),
    /// Enter key of the numeric keypad.
    KeypadEnter,
    /// Menu key, or the application key of Windows.
    Menu,
    /// Print Screen key.
    Print,
    /// Pause key.
    Pause,
    /// Scroll Lock key.
    ScrollLock,
    /// Num Lock key.
    NumLock,
    /// Caps Lock key.
    CapsLock,
    /// Key that mutes the sound.
    AudioMute,
    /// Key that turns the volume down.
    AudioLowerVolume,
    /// Key that turns the volume up.
    AudioRaiseVolume,
    /// Key that plays or pauses.
    AudioPlay,
    /// Key that stops playing.
    AudioStop,
    /// Key that goes to the previous track.
    AudioPrev,
    /// Key that goes to the next track.
    AudioNext,
    /// `変換` of a Japanese keyboard, `Henkan_Mode` in X11.
    Henkan,
    /// `無変換` of a Japanese keyboard.
    Muhenkan,
    /// `漢字` of a Japanese keyboard, which switches the input method on Windows.
    Kanji,
    /// Key that switches the input method to hiragana.
    Hiragana,
    /// Key that switches the input method to katakana.
    Katakana,
    /// `カタカナ/ひらがな` of a Japanese keyboard.
    HiraganaKatakana,
    /// `半角/全角` of a Japanese keyboard.
    ZenkakuHankaku,
    /// `英数` of a Japanese keyboard.
    EisuToggle,
    /// `한/영` of a Korean keyboard.
    Hangul,
    /// `한자` of a Korean keyboard.
    HangulHanja,
    /// Key that turns the Japanese input method on, as `かな` of a Japanese keyboard does.
    ///
    /// It is a guess at the key of the platform, which an input method may read otherwise.
    ImeOn,
    /// Key that turns the Japanese input method off, as `英数` of a Japanese keyboard does.
    ///
    /// It is a guess at the key of the platform, which an input method may read otherwise.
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
    pub const NAMED: [Key; 81] = [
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
        Key::F(13),
        Key::F(14),
        Key::F(15),
        Key::F(16),
        Key::F(17),
        Key::F(18),
        Key::F(19),
        Key::F(20),
        Key::F(21),
        Key::F(22),
        Key::F(23),
        Key::F(24),
        Key::Keypad('0'),
        Key::Keypad('1'),
        Key::Keypad('2'),
        Key::Keypad('3'),
        Key::Keypad('4'),
        Key::Keypad('5'),
        Key::Keypad('6'),
        Key::Keypad('7'),
        Key::Keypad('8'),
        Key::Keypad('9'),
        Key::Keypad('+'),
        Key::Keypad('-'),
        Key::Keypad('*'),
        Key::Keypad('/'),
        Key::Keypad('.'),
        Key::Keypad(','),
        Key::Keypad('='),
        Key::KeypadEnter,
        Key::Menu,
        Key::Print,
        Key::Pause,
        Key::ScrollLock,
        Key::NumLock,
        Key::CapsLock,
        Key::AudioMute,
        Key::AudioLowerVolume,
        Key::AudioRaiseVolume,
        Key::AudioPlay,
        Key::AudioStop,
        Key::AudioPrev,
        Key::AudioNext,
        Key::Henkan,
        Key::Muhenkan,
        Key::Kanji,
        Key::Hiragana,
        Key::Katakana,
        Key::HiraganaKatakana,
        Key::ZenkakuHankaku,
        Key::EisuToggle,
        Key::Hangul,
        Key::HangulHanja,
        Key::ImeOn,
        Key::ImeOff,
    ];

    /// Returns the X11 keysym of a key that types no character, or `None` for [`Key::Char`],
    /// [`Key::Press`], a function key past F24 and a key of the keypad that types no such
    /// character.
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
            Key::F(n @ 1..=24) => 0xFFBD + u32::from(n),
            Key::KeypadEnter => 0xFF8D,
            Key::Keypad(c) => match c {
                '0'..='9' => 0xFFB0 + u32::from(c) - u32::from('0'),
                '*' => 0xFFAA,
                '+' => 0xFFAB,
                ',' => 0xFFAC,
                '-' => 0xFFAD,
                '.' => 0xFFAE,
                '/' => 0xFFAF,
                '=' => 0xFFBD,
                _ => return None,
            },
            Key::Menu => 0xFF67,
            Key::Print => 0xFF61,
            Key::Pause => 0xFF13,
            Key::ScrollLock => 0xFF14,
            Key::NumLock => 0xFF7F,
            Key::CapsLock => 0xFFE5,
            Key::AudioLowerVolume => 0x1008_FF11,
            Key::AudioMute => 0x1008_FF12,
            Key::AudioRaiseVolume => 0x1008_FF13,
            Key::AudioPlay => 0x1008_FF14,
            Key::AudioStop => 0x1008_FF15,
            Key::AudioPrev => 0x1008_FF16,
            Key::AudioNext => 0x1008_FF17,
            Key::Kanji => 0xFF21,
            Key::Muhenkan => 0xFF22,
            Key::Henkan => 0xFF23,
            // It is also that of `Key::ImeOn`, and `Zenkaku_Hankaku` that of `Key::ImeOff`, which
            // turns it on and off in turn.
            Key::Hiragana | Key::ImeOn => 0xFF25,
            Key::Katakana => 0xFF26,
            Key::HiraganaKatakana => 0xFF27,
            Key::ZenkakuHankaku | Key::ImeOff => 0xFF2A,
            Key::EisuToggle => 0xFF30,
            Key::Hangul => 0xFF31,
            Key::HangulHanja => 0xFF34,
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
