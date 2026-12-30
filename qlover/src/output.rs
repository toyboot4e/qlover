//! Typing of text and key combinations, through one backend per platform.
//!
//! [`new`] picks the backend for the running platform:
//!
//! | Platform | Backend |
//! |----------|---------|
//! | macOS | Quartz event services, in `macos` |
//! | Windows | `SendInput`, in `windows` |
//! | Linux, X11 session | XTEST in `x11`, falling back to uinput |
//! | Linux, Wayland or console | uinput, in `uinput` |

#[cfg(test)]
mod test;

pub mod key_combo;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(all(target_os = "linux", feature = "uinput"))]
#[cfg_attr(docsrs, doc(cfg(feature = "uinput")))]
pub mod uinput;
#[cfg(windows)]
pub mod windows;
#[cfg(all(target_os = "linux", feature = "x11"))]
#[cfg_attr(docsrs, doc(cfg(feature = "x11")))]
pub mod x11;

use std::{thread, time::Duration};

use bitflags::bitflags;
use thiserror::Error;

use crate::model::formatting::OutputCommand;

/// Alias for [`std::result::Result`] with [`PlatformError`] as the error type.
pub type Result<T> = std::result::Result<T, PlatformError>;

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

/// Error produced by the platform output backend.
#[derive(Debug, Error)]
pub enum PlatformError {
    /// A type-erased error from the active backend.
    #[error("backend error: {0}")]
    Backend(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),

    /// No backend is available for this build (platform or feature mismatch).
    #[error("unsupported platform")]
    Unsupported,
}

impl PlatformError {
    /// Wraps an error of the backend in [`PlatformError::Backend`].
    #[allow(dead_code, reason = "unused on platforms without a backend")]
    fn backend(e: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(e))
    }
}

/// Types [`OutputCommand`]s with an [`Output`] backend.
///
/// A key combination that does not parse, and a command that is no
/// [`EngineRequest`](crate::EngineRequest), are skipped with a warning. The requests are left to
/// the frontend.
///
/// With a delay, it waits after each key, for applications that miss keys typed too fast. Keys that
/// share held modifiers go together, so that the modifiers stay down between them.
///
/// # Errors
///
/// Returns a [`PlatformError`] if the backend fails to send a key.
pub fn send(output: &mut dyn Output, commands: &[OutputCommand], delay: Duration) -> Result<()> {
    let mut keys = Vec::new();
    for command in commands {
        match command {
            OutputCommand::Backspace(n) => {
                keys.extend(std::iter::repeat_n(
                    (Key::Backspace, Modifiers::empty()),
                    *n,
                ));
            }
            OutputCommand::Text(text) => {
                keys.extend(text.chars().map(|c| (char_key(c), Modifiers::empty())));
            }
            OutputCommand::Type(text) => {
                keys.extend(text.chars().map(|c| (press_key(c), Modifiers::empty())));
            }
            OutputCommand::KeyCombo(combo) => match key_combo::parse(combo) {
                Ok(combo_keys) => keys.extend(combo_keys.into_iter().map(|tap| match tap {
                    // The backends would type the character as it is, without the shift.
                    (Key::Char(c), Modifiers::SHIFT) => (Key::Press(c), Modifiers::SHIFT),
                    tap => tap,
                })),
                Err(e) => log::warn!("skipping key combination {combo:?}: {e}"),
            },
            OutputCommand::Command(name) => {
                if crate::EngineRequest::of(command).is_none() {
                    log::warn!("skipping command {name:?}: not supported");
                }
            }
        }
    }
    if keys.is_empty() {
        return Ok(());
    }
    if delay.is_zero() {
        return output.send_keys(&keys);
    }
    for group in keys.chunk_by(|a, b| a.1 == b.1 && !a.1.is_empty()) {
        output.send_keys(group)?;
        thread::sleep(delay);
    }
    Ok(())
}

/// Returns the [`Key`] that types a character, pressing Return for a line break and Tab for a tab.
fn char_key(c: char) -> Key {
    match c {
        '\n' | '\r' => Key::Return,
        '\t' => Key::Tab,
        c => Key::Char(c),
    }
}

/// Returns the [`Key`] to press for a character, like [`char_key`].
fn press_key(c: char) -> Key {
    match char_key(c) {
        Key::Char(c) => Key::Press(c),
        key => key,
    }
}

/// Renders [`OutputCommand`]s for display, as in `⌫3 "cats"`.
pub fn summary(commands: &[OutputCommand]) -> String {
    commands
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Backend that emits key presses on the platform.
pub trait Output {
    /// Taps each [`Key`] with its [`Modifiers`], toggling only the modifiers that change between
    /// keys.
    ///
    /// # Errors
    ///
    /// Returns a [`PlatformError`] if the backend fails to send a key.
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> Result<()>;
}

/// Backend that presses and releases keys by their platform codes, driven by [`tap_keys`].
#[cfg_attr(
    not(any(windows, target_os = "linux")),
    allow(dead_code, reason = "only the Windows and Linux backends tap keys")
)]
pub(crate) trait KeyEvents {
    /// Platform code of a physical key.
    type Code: Copy;
    /// Error of the backend.
    type Error;

    /// Resolves a [`Key`] held with [`Modifiers`] to its code and whether it needs shift.
    ///
    /// Returns `None` if the platform cannot type the key.
    fn key_code(&self, key: Key, modifiers: Modifiers) -> Option<(Self::Code, bool)>;

    /// Resolves a single modifier bit of [`Modifiers`] to its code.
    fn modifier_code(&self, modifier: Modifiers) -> Option<Self::Code>;

    /// Presses or releases the key of a [`Code`](Self::Code).
    fn key_event(&mut self, code: Self::Code, press: bool) -> std::result::Result<(), Self::Error>;

    /// Sends the queued events.
    fn flush(&mut self) -> std::result::Result<(), Self::Error> {
        Ok(())
    }
}

/// Taps keys on a [`KeyEvents`] backend, toggling only the modifiers that change between keys.
///
/// Keys that the backend cannot type are skipped. Every modifier is released at the end.
///
/// # Errors
///
/// Returns the first error of the backend.
#[cfg_attr(
    not(any(windows, target_os = "linux")),
    allow(dead_code, reason = "only the Windows and Linux backends tap keys")
)]
pub(crate) fn tap_keys<K: KeyEvents>(
    keys: &mut K,
    strokes: &[(Key, Modifiers)],
) -> std::result::Result<(), K::Error> {
    let mut held = Modifiers::empty();
    for &(key, mods) in strokes {
        let Some((code, shift)) = keys.key_code(key, mods) else {
            log::warn!("cannot type {key:?}");
            continue;
        };
        let mods = if shift { mods | Modifiers::SHIFT } else { mods };
        change_modifiers(keys, held, mods)?;
        held = mods;
        keys.key_event(code, true)?;
        keys.key_event(code, false)?;
    }
    change_modifiers(keys, held, Modifiers::empty())?;
    keys.flush()
}

/// Taps keys as [`tap_keys`] does, on Linux, where the key of [`Key::ImeOff`] is a toggle.
///
/// It turns the input method off only after [`Key::ImeOn`], which is not tapped if the keyboard
/// layout has no key to go off again.
///
/// # Errors
///
/// Returns the first error of the backend.
#[cfg(any(test, target_os = "linux"))]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the Linux backends use it")
)]
fn tap_linux_keys<K: KeyEvents>(
    keys: &mut K,
    strokes: &[(Key, Modifiers)],
) -> std::result::Result<(), K::Error> {
    let has_off = keys.key_code(Key::ImeOff, Modifiers::empty()).is_some();
    let strokes = strokes
        .iter()
        .flat_map(|&stroke| {
            let on = (stroke.0 == Key::ImeOff && has_off).then_some((Key::ImeOn, stroke.1));
            on.into_iter().chain([stroke])
        })
        .collect::<Vec<_>>();
    tap_keys(keys, &strokes)
}

/// Releases the modifiers held only in the first [`Modifiers`] and presses those only in the
/// second.
#[cfg_attr(
    not(any(windows, target_os = "linux")),
    allow(dead_code, reason = "only the Windows and Linux backends tap keys")
)]
fn change_modifiers<K: KeyEvents>(
    keys: &mut K,
    from: Modifiers,
    to: Modifiers,
) -> std::result::Result<(), K::Error> {
    for (bits, press) in [(from - to, false), (to - from, true)] {
        for bit in bits.iter() {
            if let Some(code) = keys.modifier_code(bit) {
                keys.key_event(code, press)?;
            }
        }
    }
    Ok(())
}

/// Creates the [`Output`] backend for the current platform.
///
/// # Errors
///
/// Returns [`PlatformError::Unsupported`] if the build has no backend for the platform, and
/// [`PlatformError::Backend`] if the backend fails to start.
pub fn new() -> Result<Box<dyn Output>> {
    #[cfg(target_os = "macos")]
    {
        Ok(Box::new(macos::MacOutput::new()?))
    }
    #[cfg(windows)]
    {
        Ok(Box::new(windows::WindowsOutput::new()))
    }
    #[cfg(target_os = "linux")]
    {
        new_linux()
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        Err(PlatformError::Unsupported)
    }
}

/// Returns whether the session is one of X11, where XTEST reaches every application.
#[cfg(target_os = "linux")]
pub(crate) fn is_x11_session() -> bool {
    names_x11_session(|var| std::env::var_os(var))
}

/// Returns whether environment variables are those of an X11 session.
#[cfg(any(target_os = "linux", test))]
fn names_x11_session(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    let is_set = |name| var(name).is_some_and(|v| !v.is_empty());
    // XWayland also sets `DISPLAY`, but XTEST there only reaches X11 clients.
    is_set("DISPLAY") && !is_set("WAYLAND_DISPLAY")
}

/// Creates the XTEST backend in an X11 session and the uinput backend otherwise, falling back from
/// one to the other.
#[cfg(target_os = "linux")]
fn new_linux() -> Result<Box<dyn Output>> {
    if is_x11_session() {
        first_available([new_x11, new_uinput])
    } else {
        first_available([new_uinput, new_x11])
    }
}

/// Creates the first backend that is available, or returns the error of the last.
#[cfg(any(target_os = "linux", test))]
fn first_available<T>(backends: [impl FnOnce() -> Result<T>; 2]) -> Result<T> {
    let mut result = Err(PlatformError::Unsupported);
    for new in backends {
        result = new();
        match &result {
            Ok(_) => break,
            Err(PlatformError::Unsupported) => {}
            Err(e) => log::info!("output backend unavailable: {e}"),
        }
    }
    result
}

/// Creates the XTEST backend if the build has it.
#[cfg(target_os = "linux")]
fn new_x11() -> Result<Box<dyn Output>> {
    #[cfg(feature = "x11")]
    {
        Ok(Box::new(x11::X11Output::new()?))
    }
    #[cfg(not(feature = "x11"))]
    {
        Err(PlatformError::Unsupported)
    }
}

/// Creates the uinput backend if the build has it.
#[cfg(target_os = "linux")]
fn new_uinput() -> Result<Box<dyn Output>> {
    #[cfg(feature = "uinput")]
    {
        Ok(Box::new(uinput::UinputOutput::new()?))
    }
    #[cfg(not(feature = "uinput"))]
    {
        Err(PlatformError::Unsupported)
    }
}
