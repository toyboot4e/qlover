//! Emits key presses with Quartz event services.
//!
//! Posting events needs the Accessibility permission (System Settings → Privacy & Security →
//! Accessibility). Without it, macOS drops the events silently.
//!
//! Characters are typed as Unicode strings, independent of the keyboard layout. A character held
//! with a modifier is typed as the key of the ANSI layout that has it, so that shortcuts such as
//! Command-C reach the application.

use core_graphics::{
    event::{CGEvent, CGEventFlags, CGEventTapLocation, CGKeyCode, KeyCode},
    event_source::{CGEventSource, CGEventSourceStateID},
};
use thiserror::Error;

use crate::output::{self, Key, Modifiers, Output, PlatformError};

#[cfg(test)]
mod e2e;

/// Virtual keycode that Unicode strings ride on.
///
/// The string replaces what the key would type.
const UNICODE_CARRIER: CGKeyCode = KeyCode::ANSI_A;

/// Error of the macOS backend.
#[derive(Debug, Error)]
pub enum MacError {
    /// Creating an event source or an event failed.
    #[error("failed to create a Quartz event")]
    Event,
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
        Ok(Self { source })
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
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> output::Result<()> {
        for &(key, mods) in strokes {
            let flags = event_flags(mods);
            match key {
                Key::Backspace => self.tap(KeyCode::DELETE, flags, None)?,
                Key::Return => self.tap(KeyCode::RETURN, flags, None)?,
                Key::Tab => self.tap(KeyCode::TAB, flags, None)?,
                Key::Escape => self.tap(KeyCode::ESCAPE, flags, None)?,
                Key::Char(c) => match ansi_keycode(c) {
                    Some((keycode, shift)) if !(mods - Modifiers::SHIFT).is_empty() => {
                        let flags = if shift {
                            flags | CGEventFlags::CGEventFlagShift
                        } else {
                            flags
                        };
                        self.tap(keycode, flags, None)?;
                    }
                    _ => {
                        let mut buf = [0; 4];
                        self.tap(UNICODE_CARRIER, flags, Some(c.encode_utf8(&mut buf)))?;
                    }
                },
            }
        }
        Ok(())
    }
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

/// Looks up the key of the US ANSI layout that types a character, and whether it needs shift.
///
/// Returns `None` for a character that the layout does not have.
fn ansi_keycode(c: char) -> Option<(CGKeyCode, bool)> {
    const UNSHIFTED: &str = "`1234567890-=qwertyuiop[]\\asdfghjkl;'zxcvbnm,./";
    const SHIFTED: &str = "~!@#$%^&*()_+QWERTYUIOP{}|ASDFGHJKL:\"ZXCVBNM<>?";
    const KEYCODES: [CGKeyCode; 47] = [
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
    if c == ' ' {
        return Some((KeyCode::SPACE, false));
    }
    let (i, shift) = match UNSHIFTED.chars().position(|u| u == c) {
        Some(i) => (i, false),
        None => (SHIFTED.chars().position(|s| s == c)?, true),
    };
    Some((KEYCODES[i], shift))
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn ansi_keycode_finds_both_levels() {
        assert_eq!(ansi_keycode('c'), Some((KeyCode::ANSI_C, false)));
        assert_eq!(ansi_keycode('C'), Some((KeyCode::ANSI_C, true)));
        assert_eq!(ansi_keycode('/'), Some((KeyCode::ANSI_SLASH, false)));
        assert_eq!(ansi_keycode('?'), Some((KeyCode::ANSI_SLASH, true)));
        assert_eq!(ansi_keycode('é'), None);
    }

    #[test]
    fn event_flags_maps_each_modifier() {
        assert_eq!(
            event_flags(Modifiers::empty()),
            CGEventFlags::CGEventFlagNull
        );
        assert_eq!(
            event_flags(Modifiers::SUPER | Modifiers::SHIFT),
            CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift
        );
    }
}
