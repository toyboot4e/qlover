#[cfg(any(target_os = "macos", windows))]
use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use std::sync::atomic::Ordering;

use proptest::prelude::*;
use test_strategy::proptest;

use super::{Filtered, KEYS, KeyFilter, Modes, SPACE, index_of_char, index_of_scan_code};
use crate::{
    input::{Machine, plover_hid::Bitmask},
    model::{keymap::DeviceKeys, keys::LetterWithSide, systems::test::english},
    test::PLOVER_ENGLISH,
};

/// Returns the bits of the keys that press steno keys by default.
fn steno() -> u64 {
    DeviceKeys::of(&english(), Machine::Keyboard).mask()
}

/// Returns the bit of a key by its index, if it presses a steno key by default.
fn bit(index: usize) -> u64 {
    steno() & 1 << index
}

/// Returns a filter for the default keys.
fn filter() -> KeyFilter {
    KeyFilter {
        steno: steno(),
        ..KeyFilter::default()
    }
}

#[test]
fn keys_are_those_of_plover() {
    let Some(plover) = PLOVER_ENGLISH.as_ref() else {
        return;
    };
    let device_keys = DeviceKeys::of(&english(), Machine::Keyboard);
    let mut captured = 0;
    for (key, chars) in plover["keyboard"].as_object().unwrap() {
        if key == "arpeggiate" {
            continue;
        }
        let expected = (key != "no-op").then(|| LetterWithSide::parse(key).unwrap());
        for c in chars.as_array().unwrap() {
            let c = c.as_str().unwrap().chars().next().unwrap();
            let found = device_keys.get(index_of_char(c).unwrap());
            assert_eq!(found, expected, "{c}");
            captured += 1;
        }
    }
    assert_eq!(captured, KEYS.len());
}

#[test]
fn every_key_has_a_scan_code() {
    let mut found = (0..0x60).filter_map(index_of_scan_code).collect::<Vec<_>>();
    found.sort_unstable();
    assert_eq!(found, (0..=SPACE).collect::<Vec<_>>());
    // These are from the scan code tables of PC keyboards.
    for (code, c) in [
        (0x02, '1'),
        (0x0D, '='),
        (0x1A, '['),
        (0x28, '\''),
        (0x35, '/'),
    ] {
        assert_eq!(index_of_scan_code(code), index_of_char(c));
    }
    // These are Backspace, Tab, Enter and Ctrl.
    for code in [0x0E, 0x0F, 0x1C, 0x1D] {
        assert_eq!(index_of_scan_code(code), None);
    }
}

/// Press or release of a key, with whether a modifier is held and keys are suppressed.
type Event = (usize, bool, bool, bool);

/// Any press or release.
fn event() -> impl Strategy<Value = Event> {
    // With few keys, presses meet their releases. `z` is not a steno key.
    (
        prop::sample::select(vec![12, 13, 24, 36]),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
}

#[proptest]
fn other_applications_see_whole_presses(
    #[strategy(prop::collection::vec(event(), 0..40))] events: Vec<Event>,
) {
    let mut filter = filter();
    // The values tell whether the press of a held key passed, and whether it was steno.
    let mut held = std::collections::BTreeMap::<usize, (bool, bool)>::new();
    let mut last = 0;
    for (index, press, modified, suppress) in events {
        let filtered = filter.key(index, press, modified, suppress);
        let pass = match held.get(&index) {
            Some(&(passed, _)) => passed,
            None if press => modified || !suppress,
            None => true,
        };
        prop_assert_eq!(filtered.pass, pass);
        if press {
            held.entry(index).or_insert((pass, !modified));
        } else {
            held.remove(&index);
        }
        let steno = held
            .iter()
            .filter(|(_, h)| h.1)
            .map(|(&i, _)| bit(i))
            .sum::<u64>();
        prop_assert_eq!(filtered.held, (steno != last).then_some(Bitmask(steno)));
        last = steno;
    }
}

#[test]
fn paused_keys_type_and_stroke() {
    let mut filter = filter();
    let w = index_of_char('w').unwrap();
    let expected = Filtered {
        pass: true,
        held: Some(Bitmask(bit(w))),
        chord: None,
    };
    assert_eq!(filter.key(w, true, false, false), expected);
}

/// Checks that arpeggiating strokes the keys pressed in any order once the space bar follows.
#[proptest]
fn the_space_bar_completes_arpeggiated_keys(
    #[strategy(prop::sample::subsequence(vec![12, 13, 24, 36], 0..=4).prop_shuffle())] keys: Vec<
        usize,
    >,
    overlap: bool,
) {
    let mut filter = filter();
    filter.set_arpeggiate(true);
    let mut strokes = Vec::new();
    let mut key = |index, press| {
        let filtered = filter.key(index, press, false, true);
        assert!(!filtered.pass);
        assert_eq!(filtered.held, None);
        strokes.extend(filtered.chord);
    };
    for &index in &keys {
        key(index, true);
        if !overlap {
            key(index, false);
        }
    }
    key(SPACE, true);
    key(SPACE, false);
    if overlap {
        for &index in &keys {
            key(index, false);
        }
    }
    let expected = keys.iter().fold(0, |bits, &i| bits | bit(i));
    let expected = (expected != 0).then_some(Bitmask(expected));
    prop_assert_eq!(strokes, expected.into_iter().collect::<Vec<_>>());
}

#[test]
fn the_space_bar_types_unless_it_completes_strokes() {
    let modes = Modes::default();
    modes.suppress.store(true, Ordering::Relaxed);
    let mut filter = filter();
    assert!(filter.key_in(&modes, SPACE, true, false).pass);
    assert!(filter.key_in(&modes, SPACE, false, false).pass);
    modes.arpeggiate.store(true, Ordering::Relaxed);
    assert!(filter.key_in(&modes, SPACE, true, true).pass);
    assert!(filter.key_in(&modes, SPACE, false, false).pass);
    assert!(!filter.key_in(&modes, SPACE, true, false).pass);
    let w = index_of_char('w').unwrap();
    filter.key_in(&modes, w, true, false);
    filter.key_in(&modes, w, false, false);
    // Leaving the mode forgets the stroke in progress.
    modes.arpeggiate.store(false, Ordering::Relaxed);
    assert_eq!(filter.key_in(&modes, SPACE, false, false).chord, None);
    modes.arpeggiate.store(true, Ordering::Relaxed);
    filter.key_in(&modes, SPACE, true, false);
    assert_eq!(filter.key_in(&modes, SPACE, false, false).chord, None);
}

#[test]
fn a_space_bar_with_a_steno_key_strokes_unless_it_completes_strokes() {
    let modes = Modes::default();
    modes.suppress.store(true, Ordering::Relaxed);
    modes.steno.store(1 << SPACE | bit(12), Ordering::Relaxed);
    let mut filter = KeyFilter::default();
    let pressed = filter.key_in(&modes, SPACE, true, false);
    assert!(!pressed.pass);
    assert_eq!(pressed.held, Some(Bitmask(1 << SPACE)));
    // Its release counts even if it lost the steno key meanwhile.
    modes.steno.store(bit(12), Ordering::Relaxed);
    let released = filter.key_in(&modes, SPACE, false, false);
    assert_eq!(released.held, Some(Bitmask(0)));
    modes.steno.store(1 << SPACE | bit(12), Ordering::Relaxed);
    modes.arpeggiate.store(true, Ordering::Relaxed);
    filter.key_in(&modes, 12, true, false);
    filter.key_in(&modes, 12, false, false);
    filter.key_in(&modes, SPACE, true, false);
    let completed = filter.key_in(&modes, SPACE, false, false);
    assert_eq!(completed.chord, Some(Bitmask(bit(12))));
}

/// Checks that the capture starts, and stops once its link is gone. Keys pass meanwhile.
#[cfg(any(target_os = "macos", windows))]
#[test]
#[ignore = "reads the keyboard, which needs the Accessibility permission on macOS"]
fn e2e_capture_stops_with_its_link() {
    let modes = Arc::new(Modes::default());
    let link = super::capture(Arc::clone(&modes)).unwrap();
    assert_eq!(Arc::strong_count(&modes), 2);
    drop(link);
    let start = Instant::now();
    while Arc::strong_count(&modes) > 1 {
        assert!(start.elapsed() < Duration::from_secs(5), "still captured");
        thread::sleep(Duration::from_millis(10));
    }
}
