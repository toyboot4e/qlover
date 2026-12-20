//! Platform output abstraction.

use bitflags::bitflags;
use thiserror::Error;

// TODO: show every platform in `cargo doc`
#[cfg(all(target_os = "linux", feature = "x11"))]
// #[cfg_attr(docsrs, doc(cfg(feature = "x11")))]
pub mod x11;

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

/// Non-modifier keys.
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
    /// Key that types a character, with the shift it needs.
    Char(char),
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

#[cfg(all(target_os = "linux", feature = "x11"))]
#[cfg_attr(docsrs, doc(cfg(feature = "x11")))]
impl From<x11::X11Error> for PlatformError {
    fn from(e: x11::X11Error) -> Self {
        PlatformError::Backend(Box::new(e))
    }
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

/// Creates the [`Output`] backend for the current platform.
///
/// # Errors
///
/// Returns [`PlatformError::Unsupported`] if the build has no backend for the platform, and
/// [`PlatformError::Backend`] if the backend fails to start.
pub fn new() -> Result<Box<dyn Output>> {
    // TODO: auto-detect X11 and Wayland at runtime
    #[cfg(all(target_os = "linux", feature = "x11"))]
    {
        Ok(Box::new(x11::X11Output::new()?))
    }
    #[cfg(not(all(target_os = "linux", feature = "x11")))]
    {
        Err(PlatformError::Unsupported)
    }
}
