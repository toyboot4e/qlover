use proptest::prelude::*;
use test_strategy::proptest;

use super::{ChordDetector, ChordMode};

/// Feeds key states to a new [`ChordDetector`] and collects the chords it reports.
fn chords(mode: ChordMode, states: &[u64]) -> Vec<u64> {
    let mut detector = ChordDetector::new(mode);
    states.iter().filter_map(|&s| detector.update(s)).collect()
}

#[test]
fn all_keys_up_reports_every_key_pressed_once_all_are_released() {
    assert_eq!(chords(ChordMode::AllKeysUp, &[0b01, 0b11, 0b10, 0]), [0b11]);
}

#[test]
fn all_keys_up_ignores_empty_states() {
    assert_eq!(chords(ChordMode::AllKeysUp, &[0, 0, 0b1, 0, 0]), [0b1]);
}

#[test]
fn first_up_reports_the_keys_held_at_the_first_release() {
    assert_eq!(chords(ChordMode::FirstUp, &[0b01, 0b11, 0b10, 0]), [0b11]);
}

#[test]
fn first_up_reports_again_after_a_new_press() {
    // Rolling from one chord into the next without releasing every key.
    assert_eq!(
        chords(ChordMode::FirstUp, &[0b011, 0b001, 0b101, 0b100, 0]),
        [0b011, 0b101]
    );
}

#[test]
fn set_mode_forgets_the_chord_in_progress() {
    let mut detector = ChordDetector::new(ChordMode::AllKeysUp);
    detector.update(0b1);
    detector.set_mode(ChordMode::AllKeysUp);
    assert_eq!(detector.update(0), None);
}

#[test]
fn modes_round_trip_through_their_names() {
    for mode in ChordMode::ALL {
        let json = format!("\"{}\"", mode.name());
        assert_eq!(serde_json::from_str::<ChordMode>(&json).unwrap(), mode);
    }
}

/// Checks that each chord holds only keys that were pressed since the previous chord.
#[proptest]
fn chords_hold_only_pressed_keys(
    #[strategy(prop::sample::select(ChordMode::ALL.to_vec()))] mode: ChordMode,
    #[strategy(prop::collection::vec(any::<u8>().prop_map(u64::from), 0..32))] states: Vec<u64>,
) {
    let mut detector = ChordDetector::new(mode);
    let mut pressed = 0;
    for state in states {
        pressed |= state;
        if let Some(chord) = detector.update(state) {
            prop_assert_ne!(chord, 0);
            prop_assert_eq!(chord & !pressed, 0);
            pressed = state;
        }
    }
}
