//! Keyboard of the computer as a steno machine, by default with the keys of Plover's keymap.
//!
//! While strokes are typed, the keys of [`KEYS`] do not reach other applications. Held with a
//! modifier, they do as usual, so that shortcuts work.
//!
//! | Platform | Capture | Needs |
//! |----------|---------|-------|
//! | macOS | Quartz event tap | Accessibility permission |
//! | Windows | low-level keyboard hook | |
//! | Linux | evdev grab, passing other keys on with uinput | read access to `/dev/input`, write access to `/dev/uinput` |

#[cfg(all(target_os = "linux", feature = "uinput"))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(test)]
mod test;
#[cfg(windows)]
mod windows;

use std::sync::atomic::{AtomicBool, AtomicU64};
#[cfg(not(target_family = "wasm"))]
use std::sync::{Arc, atomic::Ordering};

#[cfg(not(target_family = "wasm"))]
use crate::input::DeviceEvent;
use crate::input::plover_hid::Bitmask;

/// Keys that the capture takes, by what they type on a US keyboard, with the Plover HID key that
/// each one stands for by default.
///
/// Those without one do nothing unless a keymap uses them, as they sit next to steno keys. Each key
/// has the place of its Plover HID key, so that a system can tell `a` from `q`.
pub const KEYS: [(char, Option<&str>); 46] = [
    ('1', Some("#1")),
    ('2', Some("#2")),
    ('3', Some("#3")),
    ('4', Some("#4")),
    ('5', Some("#5")),
    ('6', Some("#6")),
    ('7', Some("#7")),
    ('8', Some("#8")),
    ('9', Some("#9")),
    ('0', Some("#A")),
    ('-', Some("#B")),
    ('=', Some("#C")),
    ('q', Some("S1-")),
    ('w', Some("T-")),
    ('e', Some("P-")),
    ('r', Some("H-")),
    ('t', Some("*1")),
    ('y', Some("*3")),
    ('u', Some("-F")),
    ('i', Some("-P")),
    ('o', Some("-L")),
    ('p', Some("-T")),
    ('[', Some("-D")),
    (']', None),
    ('a', Some("S2-")),
    ('s', Some("K-")),
    ('d', Some("W-")),
    ('f', Some("R-")),
    ('g', Some("*2")),
    ('h', Some("*4")),
    ('j', Some("-R")),
    ('k', Some("-B")),
    ('l', Some("-G")),
    (';', Some("-S")),
    ('\'', Some("-Z")),
    ('\\', None),
    ('z', None),
    ('x', None),
    ('c', Some("A-")),
    ('v', Some("O-")),
    ('b', None),
    ('n', Some("-E")),
    ('m', Some("-U")),
    (',', None),
    ('.', None),
    ('/', None),
];

/// Index of the space bar, which completes a stroke in
/// [`ChordMode::Arpeggiate`](crate::input::chord::ChordMode::Arpeggiate) as in Plover, and types
/// otherwise unless a keymap uses it.
pub const SPACE: usize = KEYS.len();

/// Returns the index in [`KEYS`] of the key that types a character on a US keyboard, or [`SPACE`].
#[cfg_attr(
    not(any(target_os = "macos", test)),
    allow(dead_code, reason = "Windows and Linux tell keys by scan code")
)]
fn index_of_char(c: char) -> Option<usize> {
    if c == ' ' {
        return Some(SPACE);
    }
    KEYS.iter().position(|&(k, _)| k == c)
}

/// Returns the index in [`KEYS`] of a scan code of set 1, which evdev shares for these keys, or
/// [`SPACE`].
#[cfg_attr(
    not(any(windows, target_os = "linux", test)),
    allow(dead_code, reason = "macOS tells keys by virtual keycode")
)]
fn index_of_scan_code(code: u16) -> Option<usize> {
    // First scan code of each run of neighboring keys, and the characters of the run.
    const RUNS: [(u16, &str); 5] = [
        (0x02, "1234567890-="),
        (0x10, "qwertyuiop[]"),
        (0x1E, "asdfghjkl;'"),
        (0x2B, "\\zxcvbnm,./"),
        (0x39, " "),
    ];
    RUNS.iter().find_map(|&(first, keys)| {
        let i = usize::from(code.checked_sub(first)?);
        index_of_char(keys.chars().nth(i)?)
    })
}

/// How the thread that reads the keyboard treats its keys, which the engine changes meanwhile.
#[derive(Debug, Default)]
pub struct Modes {
    /// Whether to keep the steno keys from other applications.
    pub suppress: AtomicBool,
    /// Whether keys pressed one after another make up a stroke, which the space bar completes.
    pub arpeggiate: AtomicBool,
    /// Bits of the keys that press steno keys, by their indices in [`KEYS`], or [`SPACE`].
    pub steno: AtomicU64,
}

/// What [`KeyFilter::key`] makes of a key press or release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Filtered {
    /// Whether the press or release should reach other applications.
    pub pass: bool,
    /// Steno keys held now, if they changed.
    pub held: Option<Bitmask>,
    /// Keys of a stroke that the space bar completed.
    pub chord: Option<Bitmask>,
}

#[cfg(not(target_family = "wasm"))]
#[cfg_attr(
    not(any(target_os = "macos", windows, feature = "uinput")),
    allow(dead_code, reason = "the build has no capture")
)]
impl Filtered {
    /// Returns the event that tells the engine of the change, if any.
    fn event(self) -> Option<DeviceEvent> {
        let held = self.held.map(DeviceEvent::Keys);
        self.chord.map(DeviceEvent::Chord).or(held)
    }
}

/// Tells steno strokes from typing.
#[derive(Debug, Clone, Default)]
pub struct KeyFilter {
    /// Keys held, one bit per entry of [`KEYS`].
    down: u64,
    /// Held keys whose press reached other applications, so that their release must too.
    passed: u64,
    /// Bits of the keys that press steno keys, which can change while they are held.
    steno: u64,
    /// Steno keys held, with their bits.
    held: u64,
    /// Whether the keys are arpeggiated.
    arpeggiate: bool,
    /// Steno keys arpeggiated since the last stroke.
    arpeggiated: u64,
    /// Whether the space bar was pressed since the last stroke.
    completed: bool,
}

impl KeyFilter {
    /// Takes a key as [`key`](Self::key) does, in the current [`Modes`].
    #[cfg(not(target_family = "wasm"))]
    #[cfg_attr(
        not(any(target_os = "macos", windows, feature = "uinput")),
        allow(dead_code, reason = "the build has no capture")
    )]
    fn key_in(&mut self, modes: &Modes, index: usize, press: bool, modified: bool) -> Filtered {
        self.set_arpeggiate(modes.arpeggiate.load(Ordering::Relaxed));
        self.steno = modes.steno.load(Ordering::Relaxed);
        self.key(
            index,
            press,
            modified,
            modes.suppress.load(Ordering::Relaxed),
        )
    }

    /// Turns arpeggiating on or off, forgetting the stroke in progress if that changes it.
    pub fn set_arpeggiate(&mut self, on: bool) {
        if self.arpeggiate != on {
            self.arpeggiate = on;
            self.arpeggiated = 0;
            self.completed = false;
        }
    }

    /// Takes a press or a release of a key, by its index in [`KEYS`], or [`SPACE`].
    ///
    /// A key pressed with a modifier held is not a steno key. Others reach other applications
    /// unless they are to be suppressed, even those that press no steno key. A held key that
    /// repeats goes the way of its first press, and so does its release. The space bar is a key as
    /// any other unless it completes strokes or presses a steno key.
    ///
    /// # Panics
    ///
    /// Panics if the index is past [`SPACE`].
    pub fn key(&mut self, index: usize, press: bool, modified: bool, suppress: bool) -> Filtered {
        let key = 1 << index;
        assert!(index <= SPACE, "no such key");
        let is_space = index == SPACE;
        let completes = is_space && self.arpeggiate;
        let steno = if completes { 0 } else { key & self.steno };
        let was_down = self.down & key != 0;
        let before = self.held;
        // The release of a key held since before the capture belongs to its press.
        let mut pass = !was_down || self.passed & key != 0;
        if press && !was_down {
            self.down |= key;
            pass = modified || !suppress || (is_space && !completes && steno == 0);
            if pass {
                self.passed |= key;
            }
            if !modified {
                self.held |= steno;
                if self.arpeggiate {
                    self.arpeggiated |= steno;
                    self.completed |= is_space;
                }
            }
        } else if !press {
            self.down &= !key;
            self.passed &= !key;
            self.held &= !key;
        }
        if self.arpeggiate {
            let done = self.completed && self.held == 0 && self.down & (1 << SPACE) == 0;
            let keys = if done {
                std::mem::take(&mut self.arpeggiated)
            } else {
                0
            };
            self.completed &= !done;
            return Filtered {
                pass,
                held: None,
                chord: (keys != 0).then_some(Bitmask(keys)),
            };
        }
        Filtered {
            pass,
            held: (self.held != before).then_some(Bitmask(self.held)),
            chord: None,
        }
    }
}

/// Error of [`capture`].
#[cfg(not(target_family = "wasm"))]
#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    /// The platform refused the capture, with what it needs.
    #[error("cannot capture the keyboard: {0}")]
    Refused(String),
    /// The platform does not let qlover capture the keyboard.
    #[error("cannot capture the keyboard: {0}")]
    Denied(crate::permission::Permission),
    /// The build has no capture for the platform.
    #[error("cannot capture the keyboard on this platform")]
    Unsupported,
}

/// Starts to read the keyboard on a thread of its own, which follows the [`Modes`].
///
/// # Errors
///
/// Returns a [`CaptureError`] if the platform refuses or lacks it.
#[cfg(not(target_family = "wasm"))]
pub fn capture(modes: Arc<Modes>) -> Result<crate::input::DeviceLink, CaptureError> {
    #[cfg(target_os = "macos")]
    {
        macos::capture(modes)
    }
    #[cfg(windows)]
    {
        windows::capture(modes)
    }
    #[cfg(all(target_os = "linux", feature = "uinput"))]
    {
        linux::capture(modes)
    }
    #[cfg(not(any(
        target_os = "macos",
        windows,
        all(target_os = "linux", feature = "uinput")
    )))]
    {
        drop(modes);
        Err(CaptureError::Unsupported)
    }
}
