use std::convert::Infallible;

use proptest::prelude::*;
use test_strategy::proptest;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    Char(char),
    Special(Key),
    Mod(Modifiers),
}

/// [`KeyEvents`] backend that records its events and flushes.
///
/// It types lowercase ASCII as is, uppercase ASCII with shift and every special key, but no other
/// character.
#[derive(Default)]
struct Recorder {
    events: Vec<(Code, bool)>,
    flushes: usize,
}

impl KeyEvents for Recorder {
    type Code = Code;
    type Error = Infallible;

    fn key_code(&self, key: Key, _modifiers: Modifiers) -> Option<(Code, bool)> {
        match key {
            Key::Char(c) if c.is_ascii_lowercase() => Some((Code::Char(c), false)),
            Key::Char(c) if c.is_ascii_uppercase() => {
                Some((Code::Char(c.to_ascii_lowercase()), true))
            }
            Key::Char(_) => None,
            special => Some((Code::Special(special), false)),
        }
    }

    fn modifier_code(&self, modifier: Modifiers) -> Option<Code> {
        Some(Code::Mod(modifier))
    }

    fn key_event(&mut self, code: Code, press: bool) -> std::result::Result<(), Infallible> {
        self.events.push((code, press));
        Ok(())
    }

    fn flush(&mut self) -> std::result::Result<(), Infallible> {
        self.flushes += 1;
        Ok(())
    }
}

fn record(strokes: &[(Key, Modifiers)]) -> Recorder {
    let mut recorder = Recorder::default();
    let Ok(()) = tap_keys(&mut recorder, strokes);
    recorder
}

fn tap(code: Code) -> [(Code, bool); 2] {
    [(code, true), (code, false)]
}

#[test]
fn taps_plain_keys_without_modifiers() {
    let r = record(&[
        (Key::Char('a'), Modifiers::empty()),
        (Key::Backspace, Modifiers::empty()),
    ]);
    assert_eq!(
        r.events,
        [tap(Code::Char('a')), tap(Code::Special(Key::Backspace))].concat()
    );
    assert_eq!(r.flushes, 1);
}

#[test]
fn toggles_only_changed_modifiers() {
    let r = record(&[
        (Key::Char('a'), Modifiers::CTRL),
        (Key::Char('b'), Modifiers::CTRL | Modifiers::ALT),
        (Key::Char('c'), Modifiers::empty()),
    ]);
    let ctrl = Code::Mod(Modifiers::CTRL);
    let alt = Code::Mod(Modifiers::ALT);
    assert_eq!(
        r.events,
        [
            &[(ctrl, true)][..],
            &tap(Code::Char('a')),
            &[(alt, true)],
            &tap(Code::Char('b')),
            &[(ctrl, false), (alt, false)],
            &tap(Code::Char('c')),
        ]
        .concat()
    );
}

#[test]
fn holds_shift_for_shifted_characters() {
    let shift = Code::Mod(Modifiers::SHIFT);
    let r = record(&[(Key::Char('A'), Modifiers::empty())]);
    assert_eq!(
        r.events,
        [
            &[(shift, true)][..],
            &tap(Code::Char('a')),
            &[(shift, false)]
        ]
        .concat()
    );
}

#[test]
fn skips_keys_the_backend_cannot_type() {
    let r = record(&[
        (Key::Char('é'), Modifiers::CTRL),
        (Key::Char('a'), Modifiers::empty()),
    ]);
    assert_eq!(r.events, tap(Code::Char('a')));
}

fn stroke_strategy() -> impl Strategy<Value = (Key, Modifiers)> {
    let key = prop_oneof![
        any::<char>().prop_map(Key::Char),
        Just(Key::Backspace),
        Just(Key::Return),
        Just(Key::Tab),
        Just(Key::Escape),
    ];
    (key, any::<u8>().prop_map(Modifiers::from_bits_truncate))
}

/// Checks that every press is released by the end and no key is pressed twice in a row.
#[proptest]
fn releases_everything_it_presses(
    #[strategy(prop::collection::vec(stroke_strategy(), 0..16))] strokes: Vec<(Key, Modifiers)>,
) {
    let r = record(&strokes);
    let mut held = Vec::new();
    for (code, press) in r.events {
        if press {
            prop_assert!(!held.contains(&code), "{code:?} pressed twice");
            held.push(code);
        } else {
            prop_assert!(held.contains(&code), "{code:?} released unpressed");
            held.retain(|&c| c != code);
        }
    }
    prop_assert!(held.is_empty(), "left held: {held:?}");
}

/// Strokes that the end-to-end tests of the backends type: text that needs shift, a special key and
/// a shortcut.
#[cfg_attr(
    not(any(target_os = "macos", windows, target_os = "linux")),
    allow(dead_code, reason = "no backend to test end to end")
)]
pub(super) const E2E_STROKES: [(Key, Modifiers); 5] = [
    (Key::Char('H'), Modifiers::empty()),
    (Key::Char('i'), Modifiers::empty()),
    (Key::Char('!'), Modifiers::empty()),
    (Key::Return, Modifiers::empty()),
    (Key::Char('c'), Modifiers::CTRL),
];

/// Calls a closure until it returns `true`, for at most two seconds.
///
/// Returns the last result of the closure.
#[cfg_attr(
    not(any(target_os = "macos", windows, target_os = "linux")),
    allow(dead_code, reason = "no backend to test end to end")
)]
pub(super) fn poll_until(mut poll: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        if poll() {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
