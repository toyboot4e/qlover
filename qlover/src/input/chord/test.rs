use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
    time::Duration,
};

use proptest::prelude::*;
use serde_json::json;
use test_strategy::proptest;

use super::{ChordDetector, ChordMode, Repeat};

/// Feeds key states to a new [`ChordDetector`] and collects the chords it reports.
fn chords(mode: ChordMode, states: &[u64]) -> Vec<u64> {
    let mut detector = ChordDetector::new(mode);
    states
        .iter()
        .filter_map(|&s| detector.update(s, Duration::ZERO))
        .collect()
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
    // The keys roll from one chord into the next without all being released.
    assert_eq!(
        chords(ChordMode::FirstUp, &[0b011, 0b001, 0b101, 0b100, 0]),
        [0b011, 0b101]
    );
}

#[test]
fn set_mode_forgets_the_chord_in_progress() {
    let mut detector = ChordDetector::new(ChordMode::AllKeysUp);
    detector.update(0b1, Duration::ZERO);
    detector.set_mode(ChordMode::AllKeysUp);
    assert_eq!(detector.update(0, Duration::ZERO), None);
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
        if let Some(chord) = detector.update(state, Duration::ZERO) {
            prop_assert_ne!(chord, 0);
            prop_assert_eq!(chord & !pressed, 0);
            pressed = state;
        }
    }
}

/// Detector with double-tap repeat of 200 ms of delay and 30 ms between repeats.
fn repeating(mode: ChordMode) -> ChordDetector {
    let mut detector = ChordDetector::new(mode);
    detector.set_repeat(Some(Repeat {
        delay: Duration::from_millis(200),
        interval: Duration::from_millis(30),
    }));
    detector
}

#[test]
fn double_tap_repeats_past_the_delay_at_each_interval() {
    let ms = Duration::from_millis;
    let mut detector = repeating(ChordMode::FirstUp);
    assert_eq!(detector.update(0b11, ms(0)), None);
    assert_eq!(detector.update(0, ms(50)), Some(0b11));
    assert_eq!(detector.update(0b11, ms(100)), None);
    // 200 ms is not past the delay, so the first repeat waits for the check at 210 ms.
    assert_eq!(detector.update_repeat(ms(300)), None);
    assert_eq!(detector.update_repeat(ms(310)), Some(0b11));
    assert_eq!(detector.update_repeat(ms(320)), None);
    assert_eq!(detector.update_repeat(ms(340)), Some(0b11));
    assert_eq!(detector.update(0, ms(345)), None);
    assert_eq!(detector.update_repeat(ms(1000)), None);
}

#[test]
fn held_chord_without_a_tap_does_not_repeat() {
    let mut detector = repeating(ChordMode::FirstUp);
    assert_eq!(detector.update(0b11, Duration::ZERO), None);
    assert_eq!(detector.update_repeat(Duration::from_secs(1)), None);
}

#[test]
fn repeated_chord_in_all_keys_up_does_not_report_on_release() {
    let ms = Duration::from_millis;
    let mut detector = repeating(ChordMode::AllKeysUp);
    detector.update(0b1, ms(0));
    assert_eq!(detector.update(0, ms(10)), Some(0b1));
    detector.update(0b1, ms(20));
    assert_eq!(detector.update_repeat(ms(260)), Some(0b1));
    assert_eq!(detector.update(0, ms(270)), None);
    detector.update(0b1, ms(280));
    assert_eq!(detector.update(0, ms(290)), Some(0b1));
}

/// Plover's Plover HID machine loop, answering in `testdata/plover_hid_oracle.py`.
struct PloverHid {
    /// Queries to the script, one per line.
    stdin: ChildStdin,
    /// Answers of the script, one per line.
    stdout: BufReader<ChildStdout>,
    /// The script, kept so that it lives as long as the pipes.
    _child: Child,
}

/// The one [`PloverHid`] of the test process, or `None` without Python or Plover.
static PLOVER_HID: LazyLock<Option<Mutex<PloverHid>>> = LazyLock::new(|| {
    let python = std::env::var_os("PLOVER_STROKE_PYTHON")?;
    std::env::var_os("PLOVER_SRC")?;
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plover_hid_oracle.py");
    let mut child = Command::new(python)
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("PLOVER_STROKE_PYTHON should run");
    Some(Mutex::new(PloverHid {
        stdin: child.stdin.take().unwrap(),
        stdout: BufReader::new(child.stdout.take().unwrap()),
        _child: child,
    }))
});

/// Leaves out of Plover's chords those that all-keys-up mode sends on releasing a repeated chord
/// with no key pressed since the repeat, which qlover leaves out on purpose.
fn without_release_after_repeat(
    chords: Vec<(u64, u64, bool)>,
    reports: &[(u64, u64)],
) -> Vec<(u64, u64, bool)> {
    let mut last_press = 0;
    let mut held = 0;
    let mut presses = Vec::new();
    for &(at, keys) in reports {
        if keys & !held != 0 {
            last_press = at;
        }
        held = keys;
        presses.push((at, last_press));
    }
    let mut repeated_since = None;
    let mut kept = Vec::new();
    for chord in chords {
        let (at, _, repeated) = chord;
        let press = presses
            .iter()
            .rev()
            .find(|&&(t, _)| t <= at)
            .map_or(0, |&(_, p)| p);
        if repeated {
            repeated_since = Some(press);
        } else if repeated_since == Some(press) {
            continue;
        }
        kept.push(chord);
    }
    kept
}

#[proptest]
fn chords_and_repeats_match_plover(
    #[strategy(prop::sample::select(ChordMode::ALL.to_vec()))] mode: ChordMode,
    #[strategy(prop::bool::weighted(0.8))] double_tap_repeat: bool,
    #[strategy(2..=40u64)] interval: u64,
    #[strategy(0..=8u64)] intervals: u64,
    #[strategy(1..#interval)] offset: u64,
    #[strategy(prop::collection::vec((1..=300u64, 0..8u64), 0..12))] steps: Vec<(u64, u64)>,
) {
    let Some(oracle) = PLOVER_HID.as_ref() else {
        return Ok(());
    };
    // Plover compares float seconds, so the delay is kept off the checks to stay clear of ties.
    let delay = interval * intervals + offset;
    let mut at = 0;
    let reports = steps
        .iter()
        .map(|&(gap, keys)| {
            at += gap;
            (at, keys)
        })
        .collect::<Vec<_>>();
    let end = at + 600;

    let line = json!({
        "first_up_chord_send": mode == ChordMode::FirstUp,
        "double_tap_repeat": double_tap_repeat,
        "repeat_delay_ms": delay,
        "repeat_interval_ms": interval,
        "reports": reports,
        "end": end,
    });
    let mut oracle = oracle.lock().unwrap();
    writeln!(oracle.stdin, "{line}").unwrap();
    let mut answer = String::new();
    oracle.stdout.read_line(&mut answer).unwrap();
    let mut expected: Vec<(u64, u64, bool)> = serde_json::from_str(&answer).unwrap();
    if mode != ChordMode::FirstUp {
        expected = without_release_after_repeat(expected, &reports);
    }

    let mut detector = ChordDetector::new(mode);
    detector.set_repeat(double_tap_repeat.then(|| Repeat {
        delay: Duration::from_millis(delay),
        interval: Duration::from_millis(interval),
    }));
    let mut found = Vec::new();
    let mut pending = reports.iter().peekable();
    for t in 0..=end {
        let now = Duration::from_millis(t);
        if pending.peek().is_some_and(|&&(at, _)| at == t) {
            while let Some(&(_, keys)) = pending.next_if(|&&(at, _)| at == t) {
                found.extend(detector.update(keys, now).map(|c| (t, c, false)));
            }
        } else {
            found.extend(detector.update_repeat(now).map(|c| (t, c, true)));
        }
    }
    prop_assert_eq!(found, expected);
}

#[proptest]
fn changing_the_mode_or_resetting_keeps_the_mode_and_repeat(
    #[strategy(prop::sample::select(ChordMode::ALL.to_vec()))] before: ChordMode,
    #[strategy(prop::sample::select(ChordMode::ALL.to_vec()))] after: ChordMode,
    #[strategy(prop::option::of((any::<u32>(), any::<u32>())))] repeat: Option<(u32, u32)>,
) {
    let repeat = repeat.map(|(delay, interval)| Repeat {
        delay: Duration::from_millis(delay.into()),
        interval: Duration::from_millis(interval.into()),
    });
    let mut detector = ChordDetector::new(before);
    detector.set_repeat(repeat);
    detector.set_mode(after);
    prop_assert_eq!((detector.mode(), detector.repeat()), (after, repeat));
    detector.update(0b1, Duration::ZERO);
    detector.reset();
    prop_assert_eq!((detector.mode(), detector.repeat()), (after, repeat));
    prop_assert_eq!(detector.update(0, Duration::ZERO), None);
}
