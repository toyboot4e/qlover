//! Emits key presses from a virtual keyboard created with Linux uinput.
//!
//! It works under Wayland, X11 and the console alike, as the kernel sees a real keyboard. Writing
//! to `/dev/uinput` needs permission, usually granted to the `input` group by a udev rule.
//!
//! The device sends evdev keycodes, so characters are looked up in the XKB keymap that
//! the profile names, or else `XKB_DEFAULT_LAYOUT` and the other `XKB_DEFAULT_*` variables, US by
//! default. It must match the layout of the session.

use std::{collections::HashMap, fs, io, path::Path, thread, time::Duration};

use evdev::{AttributeSet, EventType, InputEvent, KeyCode, uinput::VirtualDevice};
use thiserror::Error;
use xkbcommon::xkb;

use crate::output::{self, Key, KeyEvents, Modifiers, Output, PlatformError, layout};

#[cfg(test)]
mod e2e;

/// Name of the virtual keyboard.
pub(crate) const DEVICE_NAME: &str = "qlover virtual keyboard";

/// Offset from an XKB keycode to the evdev keycode of the same key.
const XKB_TO_EVDEV: u32 = 8;

/// Time for the session to pick up a new device.
///
/// Events sent earlier are lost.
const DEVICE_SETTLE_TIME: Duration = Duration::from_millis(300);

/// Error of the uinput backend.
#[derive(Debug, Error)]
pub enum UinputError {
    /// Creating or writing to the virtual device failed.
    #[error("uinput device error")]
    Device(#[from] io::Error),

    /// XKB has no keymap for the layout of the profile, or that of the environment if `None`.
    #[error("no keyboard layout {}", .0.as_deref().unwrap_or("as XKB_DEFAULT_LAYOUT names"))]
    Layout(Option<String>),
}

impl From<UinputError> for PlatformError {
    fn from(e: UinputError) -> Self {
        PlatformError::backend(e)
    }
}

/// [`Output`] backend that types with a uinput virtual keyboard.
pub struct UinputOutput {
    /// Virtual keyboard.
    device: VirtualDevice,
    /// Layout that the profile names, if any.
    layout: Option<String>,
    /// Evdev keycode of each character, and whether it needs shift.
    char_to_keycode: HashMap<char, (u16, bool)>,
    /// Evdev keycode of [`Key::ImeOff`], or `None` if the keymap has none, as most but Japanese
    /// ones.
    ime_off: Option<u16>,
}

impl UinputOutput {
    /// Creates the virtual keyboard and reads the XKB keymap.
    ///
    /// Blocks for a moment so that the session picks up the device.
    ///
    /// # Errors
    ///
    /// Returns a [`UinputError`] if the device cannot be created or the keymap does not compile.
    pub fn new() -> Result<Self, UinputError> {
        let keymap = keymap_of(None)?;

        let mut keys = AttributeSet::<KeyCode>::new();
        for code in 1..=KeyCode::KEY_MICMUTE.code() {
            keys.insert(KeyCode::new(code));
        }
        let device = VirtualDevice::builder()?
            .name(DEVICE_NAME)
            .with_keys(&keys)?
            .build()?;
        thread::sleep(DEVICE_SETTLE_TIME);

        Ok(Self {
            device,
            layout: None,
            char_to_keycode: char_to_keycode(&keymap),
            ime_off: ime_off(&keymap),
        })
    }
}

/// Compiles the XKB keymap of a layout as [`layout::split`] reads it, or the default one.
fn keymap_of(name: Option<&str>) -> Result<xkb::Keymap, UinputError> {
    let unknown = || UinputError::Layout(name.map(str::to_owned));
    // Empty names are read as the `XKB_DEFAULT_*` variables or the built-in defaults. A layout
    // without a variant does not take that of the variables.
    let (layout, variant) = match name {
        Some(name) => layout::split(name).ok_or_else(unknown)?,
        None => ("", ""),
    };
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let flags = xkb::KEYMAP_COMPILE_NO_FLAGS;
    xkb::Keymap::new_from_names(&context, "", "", layout, variant, None, flags).ok_or_else(unknown)
}

/// Reads the list of the layouts that XKB has.
pub(super) fn layout_list() -> Option<String> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    context
        .include_paths()
        .find_map(|dir| fs::read_to_string(Path::new(dir).join("rules/evdev.lst")).ok())
}

/// Finds the evdev keycode of the key of [`Key::ImeOff`] in a keymap.
///
/// Japanese keymaps have it at the place of the grave accent, whatever its name in evdev.
fn ime_off(keymap: &xkb::Keymap) -> Option<u16> {
    (keymap.min_keycode().raw()..=keymap.max_keycode().raw())
        .find(|&raw| {
            let syms = keymap.key_get_syms_by_level(xkb::Keycode::new(raw), 0, 0);
            syms.iter()
                .any(|sym| Some(sym.raw()) == Key::ImeOff.keysym())
        })
        .and_then(|raw| u16::try_from(raw.checked_sub(XKB_TO_EVDEV)?).ok())
}

/// Maps each character of an XKB keymap to its evdev keycode and whether it needs shift.
///
/// Only the first two levels of the first layout are read, as they are the unshifted and the
/// shifted symbol of a key.
fn char_to_keycode(keymap: &xkb::Keymap) -> HashMap<char, (u16, bool)> {
    let mut map = HashMap::new();
    for raw in keymap.min_keycode().raw()..=keymap.max_keycode().raw() {
        let Some(evdev) = raw
            .checked_sub(XKB_TO_EVDEV)
            .and_then(|c| u16::try_from(c).ok())
        else {
            continue;
        };
        let keycode = xkb::Keycode::new(raw);
        let levels = keymap.num_levels_for_key(keycode, 0).min(2);
        for level in 0..levels {
            for &sym in keymap.key_get_syms_by_level(keycode, 0, level) {
                if let Some(c) = char::from_u32(xkb::keysym_to_utf32(sym)).filter(|&c| c != '\0') {
                    map.entry(c).or_insert((evdev, level == 1));
                }
            }
        }
    }
    map
}

impl KeyEvents for UinputOutput {
    type Code = u16;
    type Error = UinputError;

    fn key_code(&self, key: Key, _modifiers: Modifiers) -> Option<(u16, bool)> {
        let code = match key {
            Key::Backspace => KeyCode::KEY_BACKSPACE,
            Key::Return => KeyCode::KEY_ENTER,
            Key::Tab => KeyCode::KEY_TAB,
            Key::Escape => KeyCode::KEY_ESC,
            Key::Delete => KeyCode::KEY_DELETE,
            Key::Insert => KeyCode::KEY_INSERT,
            Key::Home => KeyCode::KEY_HOME,
            Key::End => KeyCode::KEY_END,
            Key::PageUp => KeyCode::KEY_PAGEUP,
            Key::PageDown => KeyCode::KEY_PAGEDOWN,
            Key::Left => KeyCode::KEY_LEFT,
            Key::Right => KeyCode::KEY_RIGHT,
            Key::Up => KeyCode::KEY_UP,
            Key::Down => KeyCode::KEY_DOWN,
            Key::F(n) => *[
                KeyCode::KEY_F1,
                KeyCode::KEY_F2,
                KeyCode::KEY_F3,
                KeyCode::KEY_F4,
                KeyCode::KEY_F5,
                KeyCode::KEY_F6,
                KeyCode::KEY_F7,
                KeyCode::KEY_F8,
                KeyCode::KEY_F9,
                KeyCode::KEY_F10,
                KeyCode::KEY_F11,
                KeyCode::KEY_F12,
            ]
            .get(usize::from(n).checked_sub(1)?)?,
            Key::ImeOn => KeyCode::KEY_HIRAGANA,
            Key::ImeOff => return Some((self.ime_off?, false)),
            Key::Char(c) | Key::Press(c) => return self.char_to_keycode.get(&c).copied(),
        };
        Some((code.code(), false))
    }

    fn modifier_code(&self, modifier: Modifiers) -> Option<u16> {
        let code = if modifier == Modifiers::CTRL {
            KeyCode::KEY_LEFTCTRL
        } else if modifier == Modifiers::ALT {
            KeyCode::KEY_LEFTALT
        } else if modifier == Modifiers::SHIFT {
            KeyCode::KEY_LEFTSHIFT
        } else if modifier == Modifiers::SUPER {
            KeyCode::KEY_LEFTMETA
        } else {
            return None;
        };
        Some(code.code())
    }

    fn key_event(&mut self, code: u16, press: bool) -> Result<(), UinputError> {
        // `emit` follows the event with the `SYN_REPORT` that commits it.
        self.device
            .emit(&[InputEvent::new(EventType::KEY.0, code, i32::from(press))])?;
        Ok(())
    }
}

impl Output for UinputOutput {
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> output::Result<Vec<Key>> {
        Ok(output::tap_linux_keys(self, strokes)?)
    }

    fn layout_chars(&self) -> Option<output::layout::LayoutChars> {
        let chars = self.char_to_keycode.keys().copied();
        Some(output::layout::LayoutChars::new(chars))
    }

    fn set_layout(&mut self, layout: Option<&str>) -> output::Result<()> {
        if self.layout.as_deref() == layout {
            return Ok(());
        }
        let keymap = keymap_of(layout)?;
        self.char_to_keycode = char_to_keycode(&keymap);
        self.ime_off = ime_off(&keymap);
        self.layout = layout.map(str::to_owned);
        Ok(())
    }
}
