//! Emits key presses to an X11 server with the XTEST extension.
//!
//! A keycode (`u8`) names a physical key on the keyboard, and a keysym (`u32`) names the symbol
//! that the key emits.
//!
//! The server lets a client give a keycode another keysym. So a character that no key has is typed
//! by one that the keyboard does not use.

use std::{
    collections::{HashMap, VecDeque},
    thread,
    time::{Duration, Instant},
};

use thiserror::Error;
use x11rb::{
    connection::Connection,
    errors::{ConnectError, ConnectionError, ReplyError},
    protocol::{
        Event,
        xproto::{self, ConnectionExt as _},
        xtest::ConnectionExt as XTestExt,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use crate::output::{self, Key, KeyEvents, Level, Modifiers, Output, PlatformError};

#[cfg(test)]
mod e2e;
#[cfg(test)]
mod ime;
#[cfg(test)]
mod terminal;
#[cfg(test)]
mod test;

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

/// Time for applications to read the symbol of a spare key before it gets another.
const SPARE_KEY_TIME: Duration = Duration::from_millis(100);

/// [`Output`] backend that fakes key events with the XTEST extension.
pub struct X11Output {
    /// Connection to the X11 server.
    conn: RustConnection,
    /// Keys of the keyboard.
    keys: Keys,
}

/// Keys of a keyboard mapping, by their keycodes.
#[derive(Debug, Default)]
struct Keys {
    /// Key of each character.
    chars: HashMap<char, (u8, Level)>,
    /// Keys of [`Key::NAMED`] that the keyboard has.
    named: HashMap<Key, u8>,
    /// Keys of the modifiers that the keyboard has.
    modifiers: HashMap<Modifiers, u8>,
    /// Keycodes without a symbol, to give keys that the keyboard lacks. The one to use next is
    /// first.
    spares: VecDeque<SpareKey>,
}

/// Keycode that no key of the keyboard has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SpareKey {
    /// Keycode.
    keycode: u8,
    /// Keysym that it has now, if any.
    keysym: Option<u32>,
    /// When it was pressed last.
    used: Option<Instant>,
}

impl Keys {
    /// Reads the keys from their keysyms, which start at a keycode, and keeps the spare keys that
    /// still type what they were given.
    fn new(min_keycode: u8, keysyms_per_keycode: usize, keysyms: &[u32], old: &Self) -> Self {
        let mut keys = Self::default();
        let symbols = || (min_keycode..=u8::MAX).zip(keysyms.chunks(keysyms_per_keycode.max(1)));
        for (keycode, symbols) in symbols() {
            let old = old
                .spares
                .iter()
                .find(|spare| spare.keycode == keycode && spare.keysym.as_ref() == symbols.first());
            if let Some(&spare) = old {
                keys.spares.push_back(spare);
            } else if symbols.iter().all(|&keysym| keysym == 0) {
                keys.spares.push_back(SpareKey {
                    keycode,
                    keysym: None,
                    used: None,
                });
            } else {
                // The first keysym is the one without modifiers, and the second one that with
                // shift.
                for (&keysym, level) in symbols.iter().zip([Level::PLAIN, Level::SHIFT]) {
                    if let Some(c) = keysym_to_char(keysym) {
                        keys.chars.entry(c).or_insert((keycode, level));
                    }
                }
            }
        }
        // The one not pressed for the longest time comes first.
        let spares = keys.spares.make_contiguous();
        spares.sort_by_key(|spare| spare.used);
        let find = |keysym: u32| {
            let mut symbols = symbols();
            symbols.find_map(|(keycode, symbols)| symbols.contains(&keysym).then_some(keycode))
        };
        let named = Key::NAMED.into_iter();
        keys.named = named
            .filter_map(|key| Some((key, find(key.keysym()?)?)))
            .collect();
        // The keysyms are those of the left keys.
        keys.modifiers = [
            (Modifiers::SHIFT, 0xFFE1),
            (Modifiers::CTRL, 0xFFE3),
            (Modifiers::ALT, 0xFFE9),
            (Modifiers::SUPER, 0xFFEB),
        ]
        .into_iter()
        .filter_map(|(modifier, keysym)| Some((modifier, find(keysym)?)))
        .collect();
        keys
    }
}

/// Returns the layouts of the X11 server by their XKB names, such as `us,de(neo)`, as `setxkbmap`
/// leaves them in a property of the root window.
pub(super) fn layout_name() -> Option<String> {
    let (conn, screen) = RustConnection::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let atom = conn.intern_atom(true, b"_XKB_RULES_NAMES").ok()?;
    let atom = atom.reply().ok()?.atom;
    let property = conn.get_property(false, root, atom, xproto::AtomEnum::STRING, 0, 1024);
    layouts_of(&property.ok()?.reply().ok()?.value)
}

/// Returns the layouts in the names of the rules, model, layouts, variants and options of XKB, each
/// of which ends in a null byte.
fn layouts_of(names: &[u8]) -> Option<String> {
    let names = String::from_utf8_lossy(names);
    let mut names = names.split('\0').skip(2);
    let layouts = names.next().filter(|layouts| !layouts.is_empty())?;
    let mut variants = names.next().unwrap_or_default().split(',');
    let layouts = layouts.split(',').map(|layout| {
        let variant = variants.next().filter(|variant| !variant.is_empty());
        variant.map_or_else(|| layout.to_owned(), |v| format!("{layout}({v})"))
    });
    Some(layouts.collect::<Vec<_>>().join(","))
}

impl X11Output {
    /// Connects to the X11 server named by `DISPLAY` and reads its keyboard mapping.
    ///
    /// # Errors
    ///
    /// Returns an [`X11Error`] if the connection or the mapping request fails.
    pub fn new() -> Result<Self> {
        let (conn, _screen_num) = RustConnection::connect(None)?;
        let mut output = Self {
            conn,
            keys: Keys::default(),
        };
        output.read_keys()?;
        Ok(output)
    }

    /// Reads the keyboard mapping.
    fn read_keys(&mut self) -> Result<()> {
        let setup = self.conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let mapping = self
            .conn
            .get_keyboard_mapping(min, max - min + 1)?
            .reply()?;
        let per_keycode = usize::from(mapping.keysyms_per_keycode);
        self.keys = Keys::new(min, per_keycode, &mapping.keysyms, &self.keys);
        Ok(())
    }

    /// Returns whether another client changed the keyboard mapping since the last call.
    fn mapping_changed(&mut self) -> Result<bool> {
        let mut changed = false;
        while let Some(event) = self.conn.poll_for_event()? {
            if let Event::MappingNotify(e) = event {
                let is_spare = |keycode| self.keys.spares.iter().any(|s| s.keycode == keycode);
                let is_own = e.count == 1 && is_spare(e.first_keycode);
                changed |= e.request == xproto::Mapping::KEYBOARD && !is_own;
            }
        }
        Ok(changed)
    }

    /// Waits until applications had the time to read what a spare key typed.
    fn wait_for_readers(&self, used: Option<Instant>) -> Result<()> {
        let left = used.and_then(|used| SPARE_KEY_TIME.checked_sub(used.elapsed()));
        if let Some(left) = left {
            self.conn.sync()?;
            thread::sleep(left);
        }
        Ok(())
    }
}

impl Drop for X11Output {
    fn drop(&mut self) {
        let given = self
            .keys
            .spares
            .iter()
            .filter(|spare| spare.keysym.is_some());
        let given = given.copied().collect::<Vec<_>>();
        // The server may be gone, which nobody is left to tell.
        let _ = self.wait_for_readers(given.iter().filter_map(|spare| spare.used).max());
        for spare in given {
            let _ = self.conn.change_keyboard_mapping(1, spare.keycode, 1, &[0]);
        }
        let _ = self.conn.sync();
    }
}

impl KeyEvents for X11Output {
    type Code = u8;
    type Error = X11Error;

    fn key_code(&self, key: Key, _modifiers: Modifiers) -> Option<(u8, Level)> {
        let found = match key {
            Key::Char(c) | Key::Press(c) => self.keys.chars.get(&c).copied(),
            key => self
                .keys
                .named
                .get(&key)
                .map(|&keycode| (keycode, Level::PLAIN)),
        };
        found.or_else(|| {
            let keysym = spare_keysym(key)?;
            let mut spares = self.keys.spares.iter();
            let spare = spares.find(|spare| spare.keysym == Some(keysym))?;
            Some((spare.keycode, Level::PLAIN))
        })
    }

    fn make_key(&mut self, key: Key) -> Result<Option<(u8, Level)>> {
        let Some(keysym) = spare_keysym(key) else {
            return Ok(None);
        };
        let Some(spare) = self.keys.spares.front().copied() else {
            return Ok(None);
        };
        self.wait_for_readers(spare.used)?;
        // The same with shift and Caps Lock, which would type an uppercase letter otherwise.
        self.conn
            .change_keyboard_mapping(1, spare.keycode, 2, &[keysym; 2])?;
        self.keys.spares[0].keysym = Some(keysym);
        Ok(Some((spare.keycode, Level::PLAIN)))
    }

    fn modifier_code(&self, modifier: Modifiers) -> Option<u8> {
        self.keys.modifiers.get(&modifier).copied()
    }

    fn key_event(&mut self, keycode: u8, press: bool) -> Result<()> {
        let event_type = if press {
            xproto::KEY_PRESS_EVENT
        } else {
            xproto::KEY_RELEASE_EVENT
        };
        self.conn
            .xtest_fake_input(event_type, keycode, 0, x11rb::CURRENT_TIME, 0, 0, 0)?;
        let spares = &mut self.keys.spares;
        if let Some(i) = spares.iter().position(|spare| spare.keycode == keycode)
            && let Some(spare) = spares.remove(i)
        {
            spares.push_back(SpareKey {
                used: Some(Instant::now()),
                ..spare
            });
        }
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
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> output::Result<Vec<Key>> {
        Ok(output::tap_linux_keys(self, strokes)?)
    }

    fn layout_chars(&self) -> Option<output::layout::LayoutChars> {
        let chars = self.keys.chars.keys().copied();
        let has_spares = !self.keys.spares.is_empty();
        (!has_spares).then(|| output::layout::LayoutChars::new(chars))
    }

    fn set_layout(&mut self, _layout: Option<&str>) -> output::Result<bool> {
        let changed = self.mapping_changed()?;
        if changed {
            self.read_keys()?;
        }
        Ok(changed)
    }
}

/// Returns the keysym that a spare key gets for a [`Key`], or `None` if it gets none.
///
/// The keys that switch the input method get none, as [`tap_linux_keys`](output::tap_linux_keys)
/// tells by the keyboard whether one toggles it.
fn spare_keysym(key: Key) -> Option<u32> {
    match key {
        Key::Char(c) | Key::Press(c) => char_to_keysym(c),
        Key::ImeOn | Key::ImeOff => None,
        key => key.keysym(),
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

/// Converts a character to an X11 keysym, or returns `None` for a control character.
fn char_to_keysym(c: char) -> Option<u32> {
    let code = u32::from(c);
    match code {
        0x20..=0x7E | 0xA0..=0xFF => Some(code),
        0x100.. => Some(0x0100_0000 + code),
        _ => None,
    }
}
