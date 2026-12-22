//! Chord detection: turns the keys held on a device into chords.

#[cfg(test)]
mod test;

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// When a chord is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChordMode {
    /// Once all keys are released.
    AllKeysUp,
    /// As soon as any key is released.
    #[default]
    FirstUp,
}

impl ChordMode {
    /// Every [`ChordMode`], in the order that a user interface lists them.
    pub const ALL: [Self; 2] = [Self::FirstUp, Self::AllKeysUp];

    /// Returns the name of the mode in the configuration file, such as `first-up`.
    pub fn name(self) -> &'static str {
        match self {
            Self::AllKeysUp => "all-keys-up",
            Self::FirstUp => "first-up",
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
    /// Keys pressed since the last chord in [`ChordMode::AllKeysUp`], or the keys held in the last
    /// state in [`ChordMode::FirstUp`].
    keys: u64,
    /// Whether a chord was reported since a key was last pressed: in [`ChordMode::AllKeysUp`],
    /// only by a repeat.
    reported: bool,
    /// Keys held in the last state.
    held: u64,
    /// Last chord reported on a key change.
    last_chord: u64,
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
        let pressed = held & !self.held != 0;
        self.held = held;
        self.changed_at = now;
        self.repeats = 0;
        match self.mode {
            ChordMode::AllKeysUp => {
                if pressed {
                    self.reported = false;
                }
                self.keys |= held;
                if held != 0 {
                    return None;
                }
                // Plover remembers even an empty chord here, which ends a double tap.
                let keys = std::mem::take(&mut self.keys);
                self.last_chord = keys;
                (!std::mem::take(&mut self.reported) && keys != 0).then_some(keys)
            }
            ChordMode::FirstUp => {
                let released = self.keys & !held != 0;
                let chord = (released && !self.reported).then_some(self.keys);
                if chord.is_some() {
                    self.reported = true;
                }
                if held & !self.keys != 0 {
                    self.reported = false;
                }
                self.keys = held;
                if let Some(chord) = chord {
                    self.last_chord = chord;
                }
                chord
            }
        }
    }

    /// Returns the held keys again if double-tap repeat is on and they are the last chord, held
    /// past the delay, with an interval since the last repeat, as Plover HID repeats them.
    ///
    /// Plover checks at each interval after the last key change, so a repeat falls due at the
    /// first such check past the delay. The chord does not report again on release unless a key
    /// is pressed in between, where Plover reports it again in [`ChordMode::AllKeysUp`].
    pub fn update_repeat(&mut self, now: Duration) -> Option<u64> {
        let repeat = self.repeat?;
        if self.held == 0 || self.held != self.last_chord {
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
        self.reported = true;
        Some(self.held)
    }
}
