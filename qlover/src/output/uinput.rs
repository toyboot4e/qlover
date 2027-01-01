//! Emits key presses from a virtual keyboard created with Linux uinput.
//!
//! It works under Wayland, X11 and the console alike, as the kernel sees a real keyboard. Writing
//! to `/dev/uinput` needs permission, usually granted to the `input` group by a udev rule.
//!
//! The device sends evdev keycodes, which the session turns into characters by its XKB keymap. So
//! characters are looked up in the keymap that the profile names, or else that of the Wayland
//! compositor, or else that of `XKB_DEFAULT_LAYOUT` and the other `XKB_DEFAULT_*` variables, US by
//! default.

use std::{
    collections::HashMap,
    fs, io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use evdev::{AttributeSet, EventType, InputEvent, KeyCode, uinput::VirtualDevice};
use thiserror::Error;
use xkbcommon::xkb;

use crate::output::{
    self, Key, KeyEvents, Level, Modifiers, Output, PlatformError, layout, uinput::wayland::Keymaps,
};

#[cfg(test)]
mod e2e;
mod wayland;

/// Name of the virtual keyboard.
pub(crate) const DEVICE_NAME: &str = "qlover virtual keyboard";

/// Offset from an XKB keycode to the evdev keycode of the same key.
const XKB_TO_EVDEV: u32 = 8;

/// Last key of the virtual keyboard, as X11 has no higher keycodes.
const LAST_KEY: KeyCode = KeyCode::KEY_MICMUTE;

/// Keycode in XKB of the right Alt key, which is `AltGr` in most layouts that have one.
const RIGHT_ALT: u32 = 108;

/// Characters that type any other by its code point.
const UNICODE_INPUT_CHARS: &str = "0123456789abcdefu ";

/// Time for the session to pick up a new device.
///
/// Events sent earlier are lost.
const DEVICE_SETTLE_TIME: Duration = Duration::from_millis(300);

/// Longest wait for the compositor to tell its keymap.
const KEYMAP_TIME: Duration = Duration::from_millis(500);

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
    /// Keymaps of the Wayland session, or `None` without one.
    session: Option<Keymaps>,
    /// Last keymap of the session.
    session_keymap: Option<String>,
    /// Keys of the keymap in use.
    keys: Keys,
    /// Whether characters without a key are typed by their code points.
    unicode_input: bool,
}

/// Keys of an XKB keymap, by their evdev keycodes.
#[derive(Debug, Default)]
struct Keys {
    /// Key of each character.
    chars: HashMap<char, (u16, Level)>,
    /// Key that is `AltGr`, or `None` if the keymap has none.
    altgr: Option<u16>,
    /// Key of each keysym without modifiers, for the keys that type no character and have no
    /// evdev keycode of their own here.
    keysyms: HashMap<u32, u16>,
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
        let default = Keys::new(&keymap_of(None)?);
        let session = Keymaps::watch();

        let mut keys = AttributeSet::<KeyCode>::new();
        for code in 1..=LAST_KEY.code() {
            keys.insert(KeyCode::new(code));
        }
        let device = VirtualDevice::builder()?
            .name(DEVICE_NAME)
            .with_keys(&keys)?
            .build()?;
        thread::sleep(DEVICE_SETTLE_TIME);

        let mut output = Self {
            device,
            layout: None,
            session,
            session_keymap: None,
            keys: default,
            unicode_input: false,
        };
        output.change_layout(None)?;
        Ok(output)
    }

    /// Reads the keys of a layout, or that of the session, and returns whether they may have
    /// changed.
    fn change_layout(&mut self, layout: Option<&str>) -> Result<bool, UinputError> {
        let latest = self.session.as_ref().and_then(Keymaps::latest);
        let is_new = latest.is_some() && latest != self.session_keymap;
        if is_new {
            self.session_keymap = latest;
        }
        if self.layout.as_deref() == layout && !(is_new && layout.is_none()) {
            return Ok(false);
        }
        let of_session = self.session_keymap.as_deref().filter(|_| layout.is_none());
        let keymap = match of_session.and_then(compile) {
            Some(keymap) => keymap,
            None => keymap_of(layout)?,
        };
        self.keys = Keys::new(&keymap);
        self.layout = layout.map(str::to_owned);
        Ok(true)
    }

    /// Returns whether every character can be typed by its code point.
    fn has_unicode_input(&self) -> bool {
        let has_key = |c| self.keys.chars.contains_key(&c);
        self.unicode_input && UNICODE_INPUT_CHARS.chars().all(has_key)
    }

    /// Spells the characters without a key with [`spell`].
    fn spell_missing(&self, strokes: &[(Key, Modifiers)]) -> Vec<(Key, Modifiers)> {
        let mut spelled = Vec::new();
        for &(key, mods) in strokes {
            match key {
                Key::Char(c) | Key::Press(c)
                    if mods.is_empty() && !self.keys.chars.contains_key(&c) =>
                {
                    spelled.extend(spell(c));
                }
                _ => spelled.push((key, mods)),
            }
        }
        spelled
    }
}

/// Returns the keys that type a character through an input method: `Ctrl+Shift+U`, the code point
/// in hexadecimal and a space, which `IBus` and Fcitx read by default.
pub(super) fn spell(c: char) -> Vec<(Key, Modifiers)> {
    let code = format!("{:x} ", u32::from(c));
    let code = code.chars().map(|c| (Key::Char(c), Modifiers::empty()));
    let start = (Key::Char('u'), Modifiers::CTRL | Modifiers::SHIFT);
    [start].into_iter().chain(code).collect()
}

/// Compiles the text of an XKB keymap.
fn compile(text: &str) -> Option<xkb::Keymap> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let (format, flags) = (xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS);
    xkb::Keymap::new_from_string(&context, text.to_owned(), format, flags)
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

/// Returns the names of the layouts that the Wayland session has, or `None` without one.
pub(super) fn layout_name() -> Option<String> {
    let keymaps = Keymaps::watch()?;
    let deadline = Instant::now() + KEYMAP_TIME;
    let text = loop {
        if let Some(text) = keymaps.latest() {
            break text;
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(5));
    };
    let keymap = compile(&text)?;
    let names = keymap.layouts().collect::<Vec<_>>();
    Some(names.join(", "))
}

/// Reads the list of the layouts that XKB has.
pub(super) fn layout_list() -> Option<String> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    context
        .include_paths()
        .find_map(|dir| fs::read_to_string(Path::new(dir).join("rules/evdev.lst")).ok())
}

/// Returns the evdev keycode of a keycode of XKB, or `None` if the virtual keyboard lacks the key.
fn evdev_code(keycode: u32) -> Option<u16> {
    let code = u16::try_from(keycode.checked_sub(XKB_TO_EVDEV)?).ok()?;
    (1..=LAST_KEY.code()).contains(&code).then_some(code)
}

/// Finds the keycode in XKB of the key that has a keysym without modifiers, by its first one.
fn find_key(keymap: &xkb::Keymap, keysym: u32) -> Option<u32> {
    let keycodes = keymap.min_keycode().raw()..=keymap.max_keycode().raw();
    // Keymaps also have a key for `AltGr` that no keyboard has.
    [RIGHT_ALT].into_iter().chain(keycodes).find(|&raw| {
        let syms = keymap.key_get_syms_by_level(xkb::Keycode::new(raw), 0, 0);
        syms.iter().any(|sym| sym.raw() == keysym)
    })
}

impl Keys {
    /// Reads the keys of the first layout of a keymap.
    fn new(keymap: &xkb::Keymap) -> Self {
        let shift = find_key(keymap, xkb::keysyms::KEY_Shift_L);
        let altgr = find_key(keymap, xkb::keysyms::KEY_ISO_Level3_Shift);
        let mut chars = HashMap::new();
        // Those that need fewer keys come first, as each character takes its first one.
        for (is_shifted, has_altgr) in [(false, false), (true, false), (false, true), (true, true)]
        {
            let mut state = xkb::State::new(keymap);
            let held = [(is_shifted, shift), (has_altgr, altgr)];
            if held.iter().any(|&(holds, key)| holds && key.is_none()) {
                continue;
            }
            for (_, key) in held.into_iter().filter(|&(holds, _)| holds) {
                state.update_key(
                    xkb::Keycode::new(key.unwrap_or_default()),
                    xkb::KeyDirection::Down,
                );
            }
            let level = Level {
                shift: is_shifted,
                altgr: has_altgr,
            };
            for raw in keymap.min_keycode().raw()..=keymap.max_keycode().raw() {
                let sym = state.key_get_one_sym(xkb::Keycode::new(raw));
                // What the keypad types with shift depends on Num Lock.
                let is_keypad =
                    (xkb::keysyms::KEY_KP_Space..=xkb::keysyms::KEY_KP_Equal).contains(&sym.raw());
                let c = char::from_u32(xkb::keysym_to_utf32(sym)).filter(|c| !c.is_control());
                if let Some(c) = c
                    && let Some(code) = evdev_code(raw)
                    && (level == Level::PLAIN || !is_keypad)
                {
                    chars.entry(c).or_insert((code, level));
                }
            }
        }
        // Japanese keymaps have `Zenkaku_Hankaku` at the place of the grave accent, whatever its
        // name in evdev, so keys are found by their keysyms.
        let mut keysyms = HashMap::new();
        for raw in keymap.min_keycode().raw()..=keymap.max_keycode().raw() {
            let syms = keymap.key_get_syms_by_level(xkb::Keycode::new(raw), 0, 0);
            if let Some(code) = evdev_code(raw) {
                for sym in syms {
                    keysyms.entry(sym.raw()).or_insert(code);
                }
            }
        }
        Self {
            chars,
            altgr: altgr.and_then(evdev_code),
            keysyms,
        }
    }
}

impl KeyEvents for UinputOutput {
    type Code = u16;
    type Error = UinputError;

    fn key_code(&self, key: Key, _modifiers: Modifiers) -> Option<(u16, Level)> {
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
            Key::F(n @ 1..=12) => [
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
            ][usize::from(n - 1)],
            // The digits are not in the keymap without Num Lock.
            Key::Keypad(c) => match c {
                '0' => KeyCode::KEY_KP0,
                '1' => KeyCode::KEY_KP1,
                '2' => KeyCode::KEY_KP2,
                '3' => KeyCode::KEY_KP3,
                '4' => KeyCode::KEY_KP4,
                '5' => KeyCode::KEY_KP5,
                '6' => KeyCode::KEY_KP6,
                '7' => KeyCode::KEY_KP7,
                '8' => KeyCode::KEY_KP8,
                '9' => KeyCode::KEY_KP9,
                '+' => KeyCode::KEY_KPPLUS,
                '-' => KeyCode::KEY_KPMINUS,
                '*' => KeyCode::KEY_KPASTERISK,
                '/' => KeyCode::KEY_KPSLASH,
                '.' => KeyCode::KEY_KPDOT,
                ',' => KeyCode::KEY_KPCOMMA,
                '=' => KeyCode::KEY_KPEQUAL,
                _ => return None,
            },
            Key::KeypadEnter => KeyCode::KEY_KPENTER,
            Key::ImeOn => KeyCode::KEY_HIRAGANA,
            Key::Char(c) | Key::Press(c) => return self.keys.chars.get(&c).copied(),
            key => return Some((*self.keys.keysyms.get(&key.keysym()?)?, Level::PLAIN)),
        };
        Some((code.code(), Level::PLAIN))
    }

    fn altgr_code(&self) -> Option<u16> {
        self.keys.altgr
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
        if self.has_unicode_input() {
            let spelled = self.spell_missing(strokes);
            return Ok(output::tap_linux_keys(self, &spelled)?);
        }
        Ok(output::tap_linux_keys(self, strokes)?)
    }

    fn layout_chars(&self) -> Option<layout::LayoutChars> {
        let chars = self.keys.chars.keys().copied();
        (!self.has_unicode_input()).then(|| layout::LayoutChars::new(chars))
    }

    fn set_layout(&mut self, layout: Option<&str>) -> output::Result<bool> {
        Ok(self.change_layout(layout)?)
    }

    fn set_unicode_input(&mut self, on: bool) {
        self.unicode_input = on;
    }
}
