//! Emits key presses with Quartz event services.
//!
//! Posting events needs the Accessibility permission (System Settings → Privacy & Security →
//! Accessibility). Without it, macOS drops the events silently.
//!
//! Characters are typed as Unicode strings, independent of the keyboard layout. A character held
//! with a modifier is typed as the key that has it in the current layout, or else in the ANSI one,
//! so that shortcuts such as Command-C reach the application. So is a character for an input
//! method, which reads only keys.

use core_graphics::{
    event::{CGEvent, CGEventFlags, CGEventTapLocation, CGKeyCode, KeyCode},
    event_source::{CGEventSource, CGEventSourceStateID},
};
use thiserror::Error;

use crate::output::{self, Key, Modifiers, Output, PlatformError, macos::layout::LayoutReader};

#[cfg(test)]
mod e2e;
mod layout;
#[cfg(test)]
mod test;

/// Virtual keycode that Unicode strings ride on.
///
/// The string replaces what the key would type.
const UNICODE_CARRIER: CGKeyCode = KeyCode::ANSI_A;

/// Virtual keycode of the key `かな` of Japanese keyboards, `kVK_JIS_Kana` in Carbon.
const JIS_KANA: CGKeyCode = 0x68;

/// Virtual keycode of the key `英数` of Japanese keyboards, `kVK_JIS_Eisu` in Carbon.
const JIS_EISU: CGKeyCode = 0x66;

/// Error of the macOS backend.
#[derive(Debug, Error)]
pub enum MacError {
    /// Creating an event source or an event failed.
    #[error("failed to create a Quartz event")]
    Event,
}

/// Returns the name of the keyboard layout in use, or `None` on a thread other than the main one.
pub(super) fn layout_name() -> Option<String> {
    layout::name()
}

impl From<MacError> for PlatformError {
    fn from(e: MacError) -> Self {
        PlatformError::backend(e)
    }
}

/// [`Output`] backend that posts Quartz keyboard events.
pub struct MacOutput {
    /// Source that the events are posted from.
    source: CGEventSource,
    /// Keyboard layout in use.
    layout: LayoutReader,
}

impl MacOutput {
    /// Creates a [`MacOutput`] with a new event source.
    ///
    /// # Errors
    ///
    /// Returns [`MacError::Event`] if the event source cannot be created.
    pub fn new() -> Result<Self, MacError> {
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
            .map_err(|()| MacError::Event)?;
        Ok(Self {
            source,
            layout: LayoutReader::default(),
        })
    }

    /// Posts a key down and a key up of a keycode with [`CGEventFlags`], typing a string instead if
    /// one is given.
    fn tap(
        &self,
        keycode: CGKeyCode,
        flags: CGEventFlags,
        text: Option<&str>,
    ) -> Result<(), MacError> {
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(self.source.clone(), keycode, down)
                .map_err(|()| MacError::Event)?;
            // Explicit flags, so that modifiers the user holds do not leak in.
            event.set_flags(flags);
            if let Some(text) = text {
                event.set_string(text);
            }
            event.post(CGEventTapLocation::HID);
        }
        Ok(())
    }
}

impl Output for MacOutput {
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> output::Result<Vec<Key>> {
        let is_pressed = |key, mods: Modifiers| {
            matches!(key, Key::Press(_))
                || matches!(key, Key::Char(_)) && !(mods - Modifiers::SHIFT).is_empty()
        };
        let needs_layout = strokes.iter().any(|&(key, mods)| is_pressed(key, mods));
        let layout = needs_layout.then(|| self.layout.keys().clone());
        let mut missing = Vec::new();
        for &(key, mods) in strokes {
            let flags = event_flags(mods);
            let keycode_of = |c| {
                let layout = layout.as_ref().filter(|_| is_pressed(key, mods))?;
                let found = layout.get(c, mods.contains(Modifiers::SUPER));
                found.or_else(|| ansi_keycode(c))
            };
            match key {
                Key::Char(c) | Key::Press(c) => match keycode_of(c) {
                    Some((keycode, shift)) => {
                        let flags = if shift {
                            flags | CGEventFlags::CGEventFlagShift
                        } else {
                            flags
                        };
                        self.tap(keycode, flags, None)?;
                    }
                    None => {
                        let mut buf = [0; 4];
                        self.tap(UNICODE_CARRIER, flags, Some(c.encode_utf8(&mut buf)))?;
                    }
                },
                key => match named_keycode(key) {
                    Some(keycode) => self.tap(keycode, flags, None)?,
                    None => missing.push(key),
                },
            }
        }
        Ok(missing)
    }
}

/// Looks up the keycode of a key that types no character, or `None` for one that Macs lack.
///
/// The keycodes are the `kVK_` constants of Carbon.
fn named_keycode(key: Key) -> Option<CGKeyCode> {
    const FUNCTION_KEYCODES: [CGKeyCode; 20] = [
        KeyCode::F1,
        KeyCode::F2,
        KeyCode::F3,
        KeyCode::F4,
        KeyCode::F5,
        KeyCode::F6,
        KeyCode::F7,
        KeyCode::F8,
        KeyCode::F9,
        KeyCode::F10,
        KeyCode::F11,
        KeyCode::F12,
        0x69,
        0x6B,
        0x71,
        0x6A,
        0x40,
        0x4F,
        0x50,
        0x5A,
    ];
    Some(match key {
        Key::Backspace => KeyCode::DELETE,
        Key::Return => KeyCode::RETURN,
        Key::Tab => KeyCode::TAB,
        Key::Escape => KeyCode::ESCAPE,
        Key::Delete => KeyCode::FORWARD_DELETE,
        Key::Insert => KeyCode::HELP,
        Key::Home => KeyCode::HOME,
        Key::End => KeyCode::END,
        Key::PageUp => KeyCode::PAGE_UP,
        Key::PageDown => KeyCode::PAGE_DOWN,
        Key::Left => KeyCode::LEFT_ARROW,
        Key::Right => KeyCode::RIGHT_ARROW,
        Key::Up => KeyCode::UP_ARROW,
        Key::Down => KeyCode::DOWN_ARROW,
        Key::F(n) => *FUNCTION_KEYCODES.get(usize::from(n).checked_sub(1)?)?,
        Key::Keypad(c) => match c {
            '0' => 0x52,
            '1' => 0x53,
            '2' => 0x54,
            '3' => 0x55,
            '4' => 0x56,
            '5' => 0x57,
            '6' => 0x58,
            '7' => 0x59,
            '8' => 0x5B,
            '9' => 0x5C,
            '.' => 0x41,
            '*' => 0x43,
            '+' => 0x45,
            '/' => 0x4B,
            '-' => 0x4E,
            '=' => 0x51,
            // `kVK_JIS_KeypadComma`.
            ',' => 0x5F,
            _ => return None,
        },
        Key::KeypadEnter => 0x4C,
        Key::Hiragana | Key::ImeOn => JIS_KANA,
        Key::EisuToggle | Key::ImeOff => JIS_EISU,
        // Media keys are events of their own, and the rest are keys of PCs.
        Key::AudioMute
        | Key::AudioLowerVolume
        | Key::AudioRaiseVolume
        | Key::AudioPlay
        | Key::AudioStop
        | Key::AudioPrev
        | Key::AudioNext
        | Key::Menu
        | Key::Print
        | Key::Pause
        | Key::ScrollLock
        | Key::NumLock
        | Key::CapsLock
        | Key::Henkan
        | Key::Muhenkan
        | Key::Kanji
        | Key::Katakana
        | Key::HiraganaKatakana
        | Key::ZenkakuHankaku
        | Key::Hangul
        | Key::HangulHanja
        | Key::Char(_)
        | Key::Press(_) => return None,
    })
}

/// Converts [`Modifiers`] to [`CGEventFlags`].
fn event_flags(mods: Modifiers) -> CGEventFlags {
    [
        (Modifiers::CTRL, CGEventFlags::CGEventFlagControl),
        (Modifiers::ALT, CGEventFlags::CGEventFlagAlternate),
        (Modifiers::SHIFT, CGEventFlags::CGEventFlagShift),
        (Modifiers::SUPER, CGEventFlags::CGEventFlagCommand),
    ]
    .into_iter()
    .filter(|(m, _)| mods.contains(*m))
    .fold(CGEventFlags::CGEventFlagNull, |acc, (_, f)| acc | f)
}

/// Characters of the US ANSI layout, in the order of [`ANSI_KEYCODES`].
const UNSHIFTED: &str = "`1234567890-=qwertyuiop[]\\asdfghjkl;'zxcvbnm,./";
/// Characters of the US ANSI layout with shift, in the order of [`ANSI_KEYCODES`].
const SHIFTED: &str = "~!@#$%^&*()_+QWERTYUIOP{}|ASDFGHJKL:\"ZXCVBNM<>?";
/// Keys of the US ANSI layout that type characters.
const ANSI_KEYCODES: [CGKeyCode; 47] = [
    KeyCode::ANSI_GRAVE,
    KeyCode::ANSI_1,
    KeyCode::ANSI_2,
    KeyCode::ANSI_3,
    KeyCode::ANSI_4,
    KeyCode::ANSI_5,
    KeyCode::ANSI_6,
    KeyCode::ANSI_7,
    KeyCode::ANSI_8,
    KeyCode::ANSI_9,
    KeyCode::ANSI_0,
    KeyCode::ANSI_MINUS,
    KeyCode::ANSI_EQUAL,
    KeyCode::ANSI_Q,
    KeyCode::ANSI_W,
    KeyCode::ANSI_E,
    KeyCode::ANSI_R,
    KeyCode::ANSI_T,
    KeyCode::ANSI_Y,
    KeyCode::ANSI_U,
    KeyCode::ANSI_I,
    KeyCode::ANSI_O,
    KeyCode::ANSI_P,
    KeyCode::ANSI_LEFT_BRACKET,
    KeyCode::ANSI_RIGHT_BRACKET,
    KeyCode::ANSI_BACKSLASH,
    KeyCode::ANSI_A,
    KeyCode::ANSI_S,
    KeyCode::ANSI_D,
    KeyCode::ANSI_F,
    KeyCode::ANSI_G,
    KeyCode::ANSI_H,
    KeyCode::ANSI_J,
    KeyCode::ANSI_K,
    KeyCode::ANSI_L,
    KeyCode::ANSI_SEMICOLON,
    KeyCode::ANSI_QUOTE,
    KeyCode::ANSI_Z,
    KeyCode::ANSI_X,
    KeyCode::ANSI_C,
    KeyCode::ANSI_V,
    KeyCode::ANSI_B,
    KeyCode::ANSI_N,
    KeyCode::ANSI_M,
    KeyCode::ANSI_COMMA,
    KeyCode::ANSI_PERIOD,
    KeyCode::ANSI_SLASH,
];

/// Returns what a key types on the US ANSI layout without shift.
pub(crate) fn ansi_char(keycode: CGKeyCode) -> Option<char> {
    if keycode == KeyCode::SPACE {
        return Some(' ');
    }
    let i = ANSI_KEYCODES.iter().position(|&k| k == keycode)?;
    UNSHIFTED.chars().nth(i)
}

/// Looks up the key of the US ANSI layout that types a character, and whether it needs shift.
///
/// Returns `None` for a character that the layout does not have.
fn ansi_keycode(c: char) -> Option<(CGKeyCode, bool)> {
    if c == ' ' {
        return Some((KeyCode::SPACE, false));
    }
    let (i, shift) = match UNSHIFTED.chars().position(|u| u == c) {
        Some(i) => (i, false),
        None => (SHIFTED.chars().position(|s| s == c)?, true),
    };
    Some((ANSI_KEYCODES[i], shift))
}
