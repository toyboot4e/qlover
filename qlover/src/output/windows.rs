//! Emits key presses with the Win32 `SendInput` function.
//!
//! Characters are typed as Unicode input, independent of the keyboard layout. A character held
//! with a modifier other than shift is typed as the virtual key that the layout of the focused
//! window maps it to, so that shortcuts such as Ctrl-C reach the application.
//!
//! Windows refuses input to windows of higher integrity, such as those run as administrator.

#![expect(unsafe_code, reason = "sending input needs the Win32 API")]

use std::{io, ptr};

use thiserror::Error;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutNameW, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, ToUnicodeEx, VIRTUAL_KEY,
    VK_ADD, VK_APPS, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_CONVERT, VK_DECIMAL, VK_DELETE, VK_DIVIDE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HANGUL, VK_HANJA, VK_HOME, VK_IME_OFF, VK_IME_ON,
    VK_INSERT, VK_KANJI, VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
    VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP, VK_MENU, VK_MULTIPLY, VK_NEXT, VK_NONCONVERT, VK_NUMLOCK,
    VK_NUMPAD0, VK_PAUSE, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SCROLL, VK_SEPARATOR, VK_SHIFT,
    VK_SNAPSHOT, VK_SUBTRACT, VK_TAB, VK_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
    VkKeyScanExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::output::{self, Key, KeyEvents, Level, Modifiers, Output, PlatformError};

#[cfg(test)]
mod e2e;

/// Error of the Windows backend.
#[derive(Debug, Error)]
pub enum WindowsError {
    /// `SendInput` inserted fewer events than given, as another thread blocked input or the target
    /// window has a higher integrity level.
    #[error("SendInput inserted {sent} of {total} events")]
    Blocked {
        /// Number of events inserted.
        sent: u32,
        /// Number of events given.
        total: usize,
        /// Error that Windows reported.
        #[source]
        source: io::Error,
    },
}

/// Returns the identifier of the keyboard layout in use, such as `00000407` for German.
pub(super) fn layout_name() -> Option<String> {
    let mut name = [0; 9];
    // SAFETY: the function writes a name of eight digits and a null character.
    let is_read = unsafe { GetKeyboardLayoutNameW(name.as_mut_ptr()) } != 0;
    is_read.then(|| {
        String::from_utf16_lossy(&name)
            .trim_end_matches('\0')
            .to_owned()
    })
}

impl From<WindowsError> for PlatformError {
    fn from(e: WindowsError) -> Self {
        PlatformError::backend(e)
    }
}

/// Key that [`KeyEvents`] presses on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WinKey {
    /// Virtual key of the current layout.
    Virtual(VIRTUAL_KEY),
    /// Character sent as UTF-16 code units, regardless of the layout.
    Unicode(char),
}

/// [`Output`] backend that sends input with `SendInput`.
#[derive(Default)]
pub struct WindowsOutput {
    /// Events queued until [`KeyEvents::flush`], sent at once so that user input cannot
    /// interleave.
    queue: Vec<INPUT>,
}

impl WindowsOutput {
    /// Creates a [`WindowsOutput`] with no queued events.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Creates a keyboard [`INPUT`].
fn keyboard_input(vk: VIRTUAL_KEY, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

impl KeyEvents for WindowsOutput {
    type Code = WinKey;
    type Error = WindowsError;

    fn key_code(&self, key: Key, modifiers: Modifiers) -> Option<(WinKey, Level)> {
        let vk = match key {
            Key::Backspace => VK_BACK,
            Key::Return => VK_RETURN,
            Key::Tab => VK_TAB,
            Key::Escape => VK_ESCAPE,
            Key::Delete => VK_DELETE,
            Key::Insert => VK_INSERT,
            Key::Home => VK_HOME,
            Key::End => VK_END,
            Key::PageUp => VK_PRIOR,
            Key::PageDown => VK_NEXT,
            Key::Left => VK_LEFT,
            Key::Right => VK_RIGHT,
            Key::Up => VK_UP,
            Key::Down => VK_DOWN,
            Key::F(n @ 1..=24) => VK_F1 + VIRTUAL_KEY::from(n - 1),
            Key::F(_) => return None,
            Key::Keypad(c) => match c {
                '0'..='9' => VK_NUMPAD0 + VIRTUAL_KEY::try_from(c.to_digit(10)?).ok()?,
                '*' => VK_MULTIPLY,
                '+' => VK_ADD,
                ',' => VK_SEPARATOR,
                '-' => VK_SUBTRACT,
                '.' => VK_DECIMAL,
                '/' => VK_DIVIDE,
                _ => return None,
            },
            // Windows tells the two apart only by their scan codes.
            Key::KeypadEnter => VK_RETURN,
            Key::Menu => VK_APPS,
            Key::Print => VK_SNAPSHOT,
            Key::Pause => VK_PAUSE,
            Key::ScrollLock => VK_SCROLL,
            Key::NumLock => VK_NUMLOCK,
            Key::CapsLock => VK_CAPITAL,
            Key::AudioMute => VK_VOLUME_MUTE,
            Key::AudioLowerVolume => VK_VOLUME_DOWN,
            Key::AudioRaiseVolume => VK_VOLUME_UP,
            Key::AudioPlay => VK_MEDIA_PLAY_PAUSE,
            Key::AudioStop => VK_MEDIA_STOP,
            Key::AudioPrev => VK_MEDIA_PREV_TRACK,
            Key::AudioNext => VK_MEDIA_NEXT_TRACK,
            Key::Henkan => VK_CONVERT,
            Key::Muhenkan => VK_NONCONVERT,
            Key::Kanji => VK_KANJI,
            Key::Hangul => VK_HANGUL,
            Key::HangulHanja => VK_HANJA,
            Key::ImeOn => VK_IME_ON,
            Key::ImeOff => VK_IME_OFF,
            // The keys of Japanese keyboards send virtual keys of their makers, which input
            // methods read as they like.
            Key::Hiragana
            | Key::Katakana
            | Key::HiraganaKatakana
            | Key::ZenkakuHankaku
            | Key::EisuToggle => return None,
            Key::Char(c) | Key::Press(c) => {
                let found = if !(modifiers - Modifiers::SHIFT).is_empty() {
                    virtual_key(c, focused_layout()).or_else(|| letter_key(c))
                } else if matches!(key, Key::Press(_)) {
                    typing_key(c, focused_layout())
                } else {
                    None
                };
                return found.or(Some((WinKey::Unicode(c), Level::PLAIN)));
            }
        };
        Some((WinKey::Virtual(vk), Level::PLAIN))
    }

    fn modifier_code(&self, modifier: Modifiers) -> Option<WinKey> {
        let vk = if modifier == Modifiers::CTRL {
            VK_CONTROL
        } else if modifier == Modifiers::ALT {
            VK_MENU
        } else if modifier == Modifiers::SHIFT {
            VK_SHIFT
        } else if modifier == Modifiers::SUPER {
            VK_LWIN
        } else {
            return None;
        };
        Some(WinKey::Virtual(vk))
    }

    fn key_event(&mut self, key: WinKey, press: bool) -> Result<(), WindowsError> {
        let up = if press { 0 } else { KEYEVENTF_KEYUP };
        match key {
            WinKey::Virtual(vk) => {
                // Without the flag, Windows reads these as the keys of the numeric keypad.
                let extended = if EXTENDED_KEYS.contains(&vk) {
                    KEYEVENTF_EXTENDEDKEY
                } else {
                    0
                };
                self.queue.push(keyboard_input(vk, 0, extended | up));
            }
            WinKey::Unicode(c) => {
                let mut buf = [0; 2];
                for &unit in c.encode_utf16(&mut buf).iter() {
                    self.queue
                        .push(keyboard_input(0, unit, KEYEVENTF_UNICODE | up));
                }
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), WindowsError> {
        let total = self.queue.len();
        if total == 0 {
            return Ok(());
        }
        let size = i32::try_from(size_of::<INPUT>()).expect("INPUT fits in i32");
        let count = u32::try_from(total).unwrap_or(u32::MAX);
        // SAFETY: the pointer and count describe the initialized queue.
        let sent = unsafe { SendInput(count, self.queue.as_ptr(), size) };
        let source = io::Error::last_os_error();
        self.queue.clear();
        if sent as usize == total {
            Ok(())
        } else {
            Err(WindowsError::Blocked {
                sent,
                total,
                source,
            })
        }
    }
}

/// Virtual keys that share their scan codes with the numeric keypad.
const EXTENDED_KEYS: [VIRTUAL_KEY; 10] = [
    VK_DELETE, VK_INSERT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN,
];

/// Returns the keyboard layout of the focused window.
fn focused_layout() -> HKL {
    // SAFETY: the function takes no arguments.
    layout_of(unsafe { GetForegroundWindow() })
}

/// Returns the keyboard layout of a window, or that of this thread if there is none.
fn layout_of(window: HWND) -> HKL {
    // SAFETY: the process ID is optional. The result is 0 without a window, which also stands for
    // this thread below.
    let thread = unsafe { GetWindowThreadProcessId(window, ptr::null_mut()) };
    // SAFETY: the function only reads its argument.
    unsafe { GetKeyboardLayout(thread) }
}

/// Looks up the virtual key that a keyboard layout maps a character to, with its [`Level`].
///
/// Returns `None` for a character outside the layout or one that needs Ctrl or Alt, such as one
/// typed with the right Alt key.
fn virtual_key(c: char, layout: HKL) -> Option<(WinKey, Level)> {
    let mut buf = [0; 2];
    let [unit] = c.encode_utf16(&mut buf) else {
        return None;
    };
    // SAFETY: the function only reads its arguments.
    let scan = unsafe { VkKeyScanExW(*unit, layout) };
    if scan == -1 {
        return None;
    }
    let [vk, shift_state] = scan.to_le_bytes();
    match shift_state {
        0 => Some((WinKey::Virtual(VIRTUAL_KEY::from(vk)), Level::PLAIN)),
        1 => Some((WinKey::Virtual(VIRTUAL_KEY::from(vk)), Level::SHIFT)),
        _ => None,
    }
}

/// Returns the virtual key of a Latin letter, which layouts of other scripts have for shortcuts.
fn letter_key(c: char) -> Option<(WinKey, Level)> {
    let level = match c {
        'a'..='z' => Level::PLAIN,
        'A'..='Z' => Level::SHIFT,
        _ => return None,
    };
    let vk = VIRTUAL_KEY::try_from(u32::from(c.to_ascii_uppercase())).ok()?;
    Some((WinKey::Virtual(vk), level))
}

/// Looks up a key as [`virtual_key`] does, but only one that types the character by itself.
///
/// Dead keys wait for another character, and some layouts have capitals only with Caps Lock.
fn typing_key(c: char, layout: HKL) -> Option<(WinKey, Level)> {
    /// Flag that keeps a dead key from changing the next character.
    const KEEP_STATE: u32 = 1 << 2;
    let found = virtual_key(c, layout)?;
    let (WinKey::Virtual(vk), level) = found else {
        return None;
    };
    let mut keys = [0; 256];
    if level == Level::SHIFT {
        // The highest bit tells that the key is down.
        keys[usize::from(VK_SHIFT)] = 0x80;
    }
    let mut typed = [0; 8];
    // SAFETY: the state has the 256 keys that the function reads, and it writes at most 8 units.
    let n = unsafe {
        ToUnicodeEx(
            u32::from(vk),
            0,
            keys.as_ptr(),
            typed.as_mut_ptr(),
            8,
            KEEP_STATE,
            layout,
        )
    };
    let typed = typed.get(..usize::try_from(n).ok()?)?;
    typed
        .iter()
        .copied()
        .eq(c.encode_utf16(&mut [0; 2]).iter().copied())
        .then_some(found)
}

impl Output for WindowsOutput {
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> output::Result<Vec<Key>> {
        Ok(output::tap_keys(self, strokes)?)
    }
}
