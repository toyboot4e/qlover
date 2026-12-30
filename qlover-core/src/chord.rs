//! Chord detection: turns the keys held on a device into chords.

use core::{mem, time::Duration};

use serde::{Deserialize, Serialize};

/// When a chord is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum ChordMode {
    /// Once all keys are released.
    AllKeysUp,
    /// As soon as any key is released.
    #[default]
    FirstUp,
    /// Once the space bar is pressed after the keys, which need not be held together.
    ///
    /// Only the keyboard has this mode, as `Modes` in `qlover::input::keyboard`. Other devices
    /// report as in [`AllKeysUp`](Self::AllKeysUp).
    #[cfg_attr(
        feature = "schema",
        schemars(
            description = "Once the space bar is pressed after the keys, for the keyboard only."
        )
    )]
    Arpeggiate,
}

impl ChordMode {
    /// Every [`ChordMode`], in the order that a user interface lists them.
    pub const ALL: [Self; 3] = [Self::FirstUp, Self::AllKeysUp, Self::Arpeggiate];

    /// Returns the name of the mode in the configuration file, such as `first-up`.
    pub fn name(self) -> &'static str {
        match self {
            Self::AllKeysUp => "all-keys-up",
            Self::FirstUp => "first-up",
            Self::Arpeggiate => "arpeggiate",
        }
    }
}

/// Double-tap repeat of Plover HID: a chord stroked and then pressed again and held repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Repeat {
    /// How long the chord is held before it repeats, which it must exceed.
    pub delay: Duration,
    /// Time between repeats, and between the last key change and the checks for the delay.
    pub interval: Duration,
}

/// Reports chords from the successive key states of a device, one bit per key.
///
/// Times are durations since any fixed point, such as the start of the program.
#[derive(Debug, Clone, Default)]
pub struct ChordDetector {
    /// When chords are reported.
    mode: ChordMode,
    /// Double-tap repeat, or `None` if off.
    repeat: Option<Repeat>,
    /// Keys held in the last state.
    held: u64,
    /// Every key held since all keys were last up.
    gathered: u64,
    /// Whether a key was pressed since the last chord or repeat, so that a release completes a
    /// chord.
    fresh: bool,
    /// Chord that repeats if it is held again.
    tapped: u64,
    /// Time of the last key state.
    changed_at: Duration,
    /// Number of intervals since [`changed_at`](Self::changed_at) that the last repeat was due.
    repeats: u32,
}

impl ChordDetector {
    /// Creates a [`ChordDetector`] with no keys held and no repeat.
    pub fn new(mode: ChordMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    /// Returns the [`ChordMode`].
    pub fn mode(&self) -> ChordMode {
        self.mode
    }

    /// Changes the [`ChordMode`], forgetting the keys of the chord in progress.
    pub fn set_mode(&mut self, mode: ChordMode) {
        *self = Self {
            repeat: self.repeat,
            ..Self::new(mode)
        };
    }

    /// Returns the double-tap [`Repeat`], or `None` if off.
    pub fn repeat(&self) -> Option<Repeat> {
        self.repeat
    }

    /// Turns double-tap repeat on with a [`Repeat`], or off with `None`.
    pub fn set_repeat(&mut self, repeat: Option<Repeat>) {
        self.repeat = repeat;
    }

    /// Forgets the keys of the chord in progress.
    pub fn reset(&mut self) {
        self.set_mode(self.mode);
    }

    /// Takes the keys held now, and returns the keys of a chord if one is complete.
    pub fn update(&mut self, held: u64, now: Duration) -> Option<u64> {
        self.changed_at = now;
        self.repeats = 0;
        let before = mem::replace(&mut self.held, held);
        if before == 0 {
            self.gathered = 0;
        }
        self.gathered |= held;

        let chord = match self.mode {
            ChordMode::FirstUp => (self.fresh && before & !held != 0).then_some(before),
            ChordMode::AllKeysUp | ChordMode::Arpeggiate => {
                if held == 0 {
                    // As in Plover, even a chord that is not reported ends a double tap.
                    self.tapped = self.gathered;
                }
                (self.fresh && held == 0).then_some(self.gathered)
            }
        };
        if let Some(keys) = chord {
            self.tapped = keys;
            self.fresh = false;
        }
        self.fresh |= held & !before != 0;
        chord
    }

    /// Returns the held keys again if double-tap repeat is on and they are the last chord, held
    /// past the delay, with an interval since the last repeat, as Plover HID repeats them.
    ///
    /// Plover checks at each interval after the last key change, so a repeat falls due at the
    /// first such check past the delay. The chord does not report again on release unless a key
    /// is pressed in between, where Plover reports it again in [`ChordMode::AllKeysUp`].
    pub fn update_repeat(&mut self, now: Duration) -> Option<u64> {
        let repeat = self.repeat?;
        if self.held == 0 || self.held != self.tapped {
            return None;
        }
        let interval = repeat.interval.max(Duration::from_millis(1));
        let first = u32::try_from(repeat.delay.as_nanos() / interval.as_nanos() + 1).ok()?;
        let elapsed = now.saturating_sub(self.changed_at);
        let due = u32::try_from(elapsed.as_nanos() / interval.as_nanos()).ok()?;
        if due < first || due <= self.repeats {
            return None;
        }
        self.repeats = due;
        self.fresh = false;
        Some(self.held)
    }
}
