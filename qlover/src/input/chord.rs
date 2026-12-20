//! Chord detection: turns the keys held on a device into chords.

#[cfg(test)]
mod test;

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

/// Reports chords from the successive key states of a device, one bit per key.
#[derive(Debug, Clone, Default)]
pub struct ChordDetector {
    /// When chords are reported.
    mode: ChordMode,
    /// Keys pressed since the last chord in [`ChordMode::AllKeysUp`], or the keys held in the last
    /// state in [`ChordMode::FirstUp`].
    keys: u64,
    /// Whether a chord was reported since a key was last pressed, in [`ChordMode::FirstUp`].
    reported: bool,
}

impl ChordDetector {
    /// Creates a [`ChordDetector`] with no keys held.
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
        *self = Self::new(mode);
    }

    /// Forgets the keys of the chord in progress.
    pub fn reset(&mut self) {
        self.set_mode(self.mode);
    }

    /// Takes the keys held now, and returns the keys of a chord if one is complete.
    pub fn update(&mut self, held: u64) -> Option<u64> {
        match self.mode {
            ChordMode::AllKeysUp => {
                self.keys |= held;
                (held == 0 && self.keys != 0).then(|| std::mem::take(&mut self.keys))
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
                chord
            }
        }
    }
}
