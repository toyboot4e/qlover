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

pub use qlover_core::{
    key::{Key, Modifiers, char_key, press_key},
    key_combo,
};

pub mod layout;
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

use thiserror::Error;

use crate::model::formatting::OutputCommand;

/// Alias for [`std::result::Result`] with [`PlatformError`] as the error type.
pub type Result<T> = std::result::Result<T, PlatformError>;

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
/// Returns the keys that the backend cannot type, as [`Output::send_keys`] does.
///
/// # Errors
///
/// Returns a [`PlatformError`] if the backend fails to send a key.
pub fn send(
    output: &mut dyn Output,
    commands: &[OutputCommand],
    delay: Duration,
) -> Result<Vec<Key>> {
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
        return Ok(Vec::new());
    }
    if delay.is_zero() {
        return output.send_keys(&keys);
    }
    let mut missing = Vec::new();
    for group in keys.chunk_by(|a, b| a.1 == b.1 && !a.1.is_empty()) {
        missing.extend(output.send_keys(group)?);
        thread::sleep(delay);
    }
    Ok(missing)
}

/// Describes the keys that a backend cannot type, or returns `None` if there are none.
pub fn describe_missing(keys: &[Key]) -> Option<String> {
    let names = keys.iter().map(|key| match key {
        Key::Char(c) | Key::Press(c) => c.to_string(),
        key => format!("{key:?}"),
    });
    let names = names.collect::<Vec<_>>().join(" ");
    (!keys.is_empty()).then(|| format!("cannot type {names}: not in the keyboard layout"))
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
    /// Returns the keys that it skipped as the keyboard layout lacks them, in order.
    ///
    /// # Errors
    ///
    /// Returns a [`PlatformError`] if the backend fails to send a key.
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> Result<Vec<Key>>;

    /// Types by the keys of a keyboard layout, such as `de` or `de(neo)`, or `None` for that of the
    /// session.
    ///
    /// Returns whether other characters may have keys now, as the session can change its layout
    /// too. Backends that find the layout by themselves ignore the name.
    ///
    /// # Errors
    ///
    /// Returns a [`PlatformError`] if there is no such layout, and changes nothing.
    fn set_layout(&mut self, _layout: Option<&str>) -> Result<bool> {
        Ok(false)
    }

    /// Sets whether to type characters without a key by their code points, for an input method to
    /// read. Backends that type them otherwise ignore it.
    fn set_unicode_input(&mut self, _on: bool) {}

    /// Returns the characters that the keyboard layout has keys for, or `None` if the backend types
    /// any character.
    fn layout_chars(&self) -> Option<layout::LayoutChars> {
        None
    }
}

/// Keys to hold for a symbol of a key, apart from the [`Modifiers`] of a stroke.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(
    not(any(windows, target_os = "linux")),
    allow(dead_code, reason = "only the Windows and Linux backends tap keys")
)]
pub(crate) struct Level {
    /// Whether to hold shift.
    pub shift: bool,
    /// Whether to hold `AltGr`.
    pub altgr: bool,
}

#[cfg_attr(
    not(any(windows, target_os = "linux")),
    allow(dead_code, reason = "only the Windows and Linux backends tap keys")
)]
impl Level {
    /// Level of a key pressed alone.
    pub(crate) const PLAIN: Self = Self {
        shift: false,
        altgr: false,
    };
    /// Level of a key pressed with shift.
    pub(crate) const SHIFT: Self = Self {
        shift: true,
        altgr: false,
    };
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

    /// Resolves a [`Key`] held with [`Modifiers`] to its code and the [`Level`] of its symbol.
    ///
    /// Returns `None` if the platform has no such key.
    fn key_code(&self, key: Key, modifiers: Modifiers) -> Option<(Self::Code, Level)>;

    /// Makes a key for a [`Key`] that has none, or returns `None` if it cannot.
    fn make_key(
        &mut self,
        _key: Key,
    ) -> std::result::Result<Option<(Self::Code, Level)>, Self::Error> {
        Ok(None)
    }

    /// Returns the code of `AltGr`, which a backend has if any [`Level`] of its keys needs it.
    fn altgr_code(&self) -> Option<Self::Code> {
        None
    }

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
/// Keys that the backend cannot type are skipped and returned. Every modifier is released at the
/// end.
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
) -> std::result::Result<Vec<Key>, K::Error> {
    let mut missing = Vec::new();
    let mut held = Modifiers::empty();
    let mut holds_altgr = false;
    for &(key, mods) in strokes {
        let found = match keys.key_code(key, mods) {
            Some(found) => Some(found),
            None => keys.make_key(key)?,
        };
        let Some((code, level)) = found else {
            missing.push(key);
            continue;
        };
        let mods = if level.shift {
            mods | Modifiers::SHIFT
        } else {
            mods
        };
        change_modifiers(keys, held, mods)?;
        held = mods;
        if level.altgr != holds_altgr
            && let Some(altgr) = keys.altgr_code()
        {
            keys.key_event(altgr, level.altgr)?;
            holds_altgr = level.altgr;
        }
        keys.key_event(code, true)?;
        keys.key_event(code, false)?;
    }
    if holds_altgr && let Some(altgr) = keys.altgr_code() {
        keys.key_event(altgr, false)?;
    }
    change_modifiers(keys, held, Modifiers::empty())?;
    keys.flush()?;
    Ok(missing)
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
) -> std::result::Result<Vec<Key>, K::Error> {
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
