//! Emits key presses to an X11 server with the XTEST extension.
//!
//! A keycode (`u8`) names a physical key on the keyboard, and a keysym (`u32`) names the symbol
//! that the key emits.

use std::collections::HashMap;

use thiserror::Error;
use x11rb::{
    connection::Connection,
    errors::{ConnectError, ConnectionError, ReplyError},
    protocol::{
        xproto::{self, ConnectionExt as _},
        xtest::ConnectionExt as XTestExt,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use crate::output::{self, Key, KeyEvents, Modifiers, Output, PlatformError};

#[cfg(test)]
mod e2e;

/// Alias for [`std::result::Result`] with [`X11Error`] as the error type.
pub type Result<T> = std::result::Result<T, X11Error>;

/// Error of the X11 backend.
#[derive(Debug, Error)]
pub enum X11Error {
    /// Connecting to the X11 server failed.
    #[error("failed to connect to X11 server")]
    Connect(#[from] ConnectError),

    /// The connection to the X11 server broke.
    #[error("X11 connection error")]
    Connection(#[from] ConnectionError),

    /// The X11 server answered a request with an error.
    #[error("X11 reply error")]
    Reply(#[from] ReplyError),
}

impl From<X11Error> for PlatformError {
    fn from(e: X11Error) -> Self {
        PlatformError::backend(e)
    }
}

/// [`Output`] backend that fakes key events with the XTEST extension.
pub struct X11Output {
    /// Connection to the X11 server.
    conn: RustConnection,
    /// Keycode of each character, and whether it needs shift.
    char_to_keycode: HashMap<char, (u8, bool)>,
    /// Keycode of the shift key.
    shift_keycode: u8,
    /// Keycode of the control key.
    ctrl_keycode: u8,
    /// Keycode of the alt key.
    alt_keycode: u8,
    /// Keycode of the super key.
    super_keycode: u8,
    /// Keycode of the backspace key.
    backspace_keycode: u8,
    /// Keycode of the return key.
    return_keycode: u8,
    /// Keycode of the tab key.
    tab_keycode: u8,
    /// Keycode of the escape key.
    escape_keycode: u8,
}

impl X11Output {
    /// Connects to the X11 server named by `DISPLAY` and reads its keyboard mapping.
    ///
    /// # Errors
    ///
    /// Returns an [`X11Error`] if the connection or the mapping request fails.
    pub fn new() -> Result<Self> {
        let (conn, _screen_num) = RustConnection::connect(None)?;

        let setup = conn.setup();
        let min_keycode: u8 = setup.min_keycode;
        let max_keycode: u8 = setup.max_keycode;

        // The X server's key mapping table
        let mapping = conn
            .get_keyboard_mapping(min_keycode, max_keycode - min_keycode + 1)?
            .reply()?;
        let keysyms = &mapping.keysyms;
        let keysyms_per_keycode = mapping.keysyms_per_keycode as usize;

        let char_to_keycode = {
            let mut char_to_keycode = HashMap::new();

            // each keycode has multiple _slots_ with different modifiers:
            for keycode in min_keycode..=max_keycode {
                let keysym_idx = (keycode - min_keycode) as usize * keysyms_per_keycode;

                // slot 0: no modifiers
                if keysym_idx < keysyms.len() {
                    let keysym = keysyms[keysym_idx];
                    if let Some(ch) = keysym_to_char(keysym) {
                        char_to_keycode.entry(ch).or_insert((keycode, false));
                    }
                }

                // slot 1: shift
                if keysym_idx + 1 < keysyms.len() {
                    let keysym = keysyms[keysym_idx + 1];
                    if let Some(ch) = keysym_to_char(keysym) {
                        char_to_keycode.entry(ch).or_insert((keycode, true));
                    }
                }
            }

            char_to_keycode
        };

        // keysym -> keycode
        let find_keycode = |keysym: u32| -> u8 {
            for keycode in min_keycode..=max_keycode {
                let idx = (keycode - min_keycode) as usize * keysyms_per_keycode;
                for offset in 0..keysyms_per_keycode {
                    if idx + offset < keysyms.len() && keysyms[idx + offset] == keysym {
                        return keycode;
                    }
                }
            }
            0
        };

        Ok(X11Output {
            conn,
            char_to_keycode,
            // modifiers:
            shift_keycode: find_keycode(0xFFE1),
            ctrl_keycode: find_keycode(0xFFE3),
            alt_keycode: find_keycode(0xFFE9),
            super_keycode: find_keycode(0xFFEB),
            // special (non-character) keys:
            backspace_keycode: find_keycode(0xFF08),
            return_keycode: find_keycode(0xFF0D),
            tab_keycode: find_keycode(0xFF09),
            escape_keycode: find_keycode(0xFF1B),
        })
    }
}

impl KeyEvents for X11Output {
    type Code = u8;
    type Error = X11Error;

    fn key_code(&self, key: Key, _modifiers: Modifiers) -> Option<(u8, bool)> {
        let keycode = match key {
            Key::Backspace => self.backspace_keycode,
            Key::Return => self.return_keycode,
            Key::Tab => self.tab_keycode,
            Key::Escape => self.escape_keycode,
            Key::Char(c) => return self.char_to_keycode.get(&c).copied(),
        };
        (keycode != 0).then_some((keycode, false))
    }

    fn modifier_code(&self, modifier: Modifiers) -> Option<u8> {
        let keycode = if modifier == Modifiers::CTRL {
            self.ctrl_keycode
        } else if modifier == Modifiers::ALT {
            self.alt_keycode
        } else if modifier == Modifiers::SHIFT {
            self.shift_keycode
        } else if modifier == Modifiers::SUPER {
            self.super_keycode
        } else {
            0
        };
        (keycode != 0).then_some(keycode)
    }

    fn key_event(&mut self, keycode: u8, press: bool) -> Result<()> {
        let event_type = if press {
            xproto::KEY_PRESS_EVENT
        } else {
            xproto::KEY_RELEASE_EVENT
        };
        self.conn
            .xtest_fake_input(event_type, keycode, 0, x11rb::CURRENT_TIME, 0, 0, 0)?;
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        // A round trip, as the server may drop the unread requests of a client that disconnects
        // right after sending them, and it reports the errors of the faked events.
        self.conn.sync()?;
        Ok(())
    }
}

impl Output for X11Output {
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> output::Result<()> {
        Ok(output::tap_keys(self, strokes)?)
    }
}

/// Converts an X11 keysym to a Unicode char.
fn keysym_to_char(keysym: u32) -> Option<char> {
    match keysym {
        0 => None,
        0x20..=0x7E | 0xA0..=0xFF => char::from_u32(keysym),
        _ if keysym > 0x01000000 => char::from_u32(keysym - 0x01000000),
        _ => None,
    }
}
