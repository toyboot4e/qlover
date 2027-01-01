use std::convert::Infallible;

use proptest::prelude::*;
use test_strategy::proptest;

use super::*;

/// Level of a key pressed with `AltGr`.
const ALTGR: Level = Level {
    shift: false,
    altgr: true,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    Char(char),
    Special(Key),
    Mod(Modifiers),
    AltGr,
}

/// [`KeyEvents`] backend that records its events and flushes.
///
/// It types lowercase ASCII as is, uppercase ASCII with shift, `@` with `AltGr` and every special
/// key, but no other character.
#[derive(Default)]
struct Recorder {
    events: Vec<(Code, bool)>,
    flushes: usize,
    /// Keys that [`tap_keys`] returned.
    missing: Vec<Key>,
    /// Whether it has no key for [`Key::ImeOff`].
    no_ime_off: bool,
}

impl KeyEvents for Recorder {
    type Code = Code;
    type Error = Infallible;

    fn key_code(&self, key: Key, _modifiers: Modifiers) -> Option<(Code, Level)> {
        match key {
            Key::Char(c) | Key::Press(c) if c.is_ascii_lowercase() => {
                Some((Code::Char(c), Level::PLAIN))
            }
            Key::Char(c) | Key::Press(c) if c.is_ascii_uppercase() => {
                Some((Code::Char(c.to_ascii_lowercase()), Level::SHIFT))
            }
            Key::Char('@') => Some((Code::Char('q'), ALTGR)),
            Key::Char(_) | Key::Press(_) => None,
            Key::ImeOff if self.no_ime_off => None,
            special => Some((Code::Special(special), Level::PLAIN)),
        }
    }

    fn altgr_code(&self) -> Option<Code> {
        Some(Code::AltGr)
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
    let Ok(missing) = tap_keys(&mut recorder, strokes);
    recorder.missing = missing;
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

#[proptest]
fn shift_adds_nothing_to_shifted_characters(
    #[strategy(prop::char::range('A', 'Z'))] c: char,
    #[strategy(any::<u8>().prop_map(Modifiers::from_bits_truncate))] mods: Modifiers,
) {
    let key = Key::Char(c);
    prop_assert_eq!(
        record(&[(key, mods | Modifiers::SHIFT)]).events,
        record(&[(key, mods - Modifiers::SHIFT)]).events
    );
}

#[test]
fn skips_keys_the_backend_cannot_type() {
    let r = record(&[
        (Key::Char('é'), Modifiers::CTRL),
        (Key::Char('a'), Modifiers::empty()),
    ]);
    assert_eq!(r.events, tap(Code::Char('a')));
    assert_eq!(r.missing, [Key::Char('é')]);
}

#[test]
fn holds_altgr_for_the_characters_that_need_it() {
    let keys = ['a', '@', '@', 'A'].map(|c| (Key::Char(c), Modifiers::empty()));
    let shift = Code::Mod(Modifiers::SHIFT);
    let expected = [
        &tap(Code::Char('a'))[..],
        &[(Code::AltGr, true)],
        &tap(Code::Char('q')),
        &tap(Code::Char('q')),
        &[(shift, true), (Code::AltGr, false)],
        &tap(Code::Char('a')),
        &[(shift, false)],
    ];
    assert_eq!(record(&keys).events, expected.concat());
}

/// Checks that each key is either tapped or returned as missing.
#[proptest]
fn no_key_is_skipped_silently(
    #[strategy(prop::collection::vec(stroke_strategy(), 0..8))] strokes: Vec<(Key, Modifiers)>,
) {
    let r = record(&strokes);
    let presses = r
        .events
        .iter()
        .filter(|(code, press)| *press && !matches!(code, Code::Mod(_) | Code::AltGr));
    prop_assert_eq!(presses.count() + r.missing.len(), strokes.len());
}

#[test]
fn missing_keys_are_described_on_one_line() {
    assert_eq!(describe_missing(&[]), None);
    let keys = [Key::Char('é'), Key::Press('あ'), Key::ImeOff];
    let expected = "cannot type é あ ImeOff: not in the keyboard layout";
    assert_eq!(describe_missing(&keys).as_deref(), Some(expected));
}

fn stroke_strategy() -> impl Strategy<Value = (Key, Modifiers)> {
    let key = prop_oneof![
        any::<char>().prop_map(Key::Char),
        prop::char::range('?', 'B').prop_map(Key::Char),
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

/// Checks that Linux turns an input method off from on only, and not at all without the key for it.
#[proptest]
fn linux_turns_input_methods_off_from_on(
    #[strategy(prop::collection::vec(prop_oneof![
        stroke_strategy(),
        Just((Key::ImeOff, Modifiers::empty())),
    ], 0..8))]
    strokes: Vec<(Key, Modifiers)>,
    no_ime_off: bool,
) {
    let mut recorder = Recorder {
        no_ime_off,
        ..Recorder::default()
    };
    let Ok(_) = tap_linux_keys(&mut recorder, &strokes);
    let expected = strokes.iter().flat_map(|&(key, mods)| match key {
        Key::ImeOff if no_ime_off => vec![],
        Key::ImeOff => vec![(Key::ImeOn, mods), (key, mods)],
        _ => vec![(key, mods)],
    });
    let expected = record(&expected.collect::<Vec<_>>());
    prop_assert_eq!(recorder.events, expected.events);
}

#[test]
fn keysyms_are_those_of_x11() {
    // Those of the input method are those of `Hiragana` and `Zenkaku_Hankaku`.
    let keys = Key::NAMED
        .into_iter()
        .filter(|key| !matches!(key, Key::ImeOn | Key::ImeOff));
    let keysyms = keys.map(|key| key.keysym().unwrap()).collect::<Vec<_>>();
    let distinct = keysyms.iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), keysyms.len());
    let (xf86, misc) = (0x1008_FF00..=0x1008_FFFF, 0xFF00..=0xFFFF);
    assert!(keysyms.iter().all(|k| misc.contains(k) || xf86.contains(k)));

    assert_eq!(Key::Backspace.keysym(), Some(0xFF08));
    assert_eq!(Key::F(1).keysym(), Some(0xFFBE));
    assert_eq!(Key::F(12).keysym(), Some(0xFFC9));
    assert_eq!(Key::F(24).keysym(), Some(0xFFD5));
    assert_eq!(Key::Keypad('0').keysym(), Some(0xFFB0));
    assert_eq!(Key::Keypad('9').keysym(), Some(0xFFB9));
    assert_eq!(Key::Keypad('=').keysym(), Some(0xFFBD));
    assert_eq!(Key::Henkan.keysym(), Some(0xFF23));
    assert_eq!(Key::AudioMute.keysym(), Some(0x1008_FF12));
    assert_eq!(Key::ImeOn.keysym(), Key::Hiragana.keysym());
    assert_eq!(Key::ImeOff.keysym(), Key::ZenkakuHankaku.keysym());
    assert_eq!(Key::F(0).keysym(), None);
    assert_eq!(Key::F(25).keysym(), None);
    assert_eq!(Key::Keypad('x').keysym(), None);
    assert_eq!(Key::Char('a').keysym(), None);
}

/// [`Output`] backend that records the keys of each call.
#[derive(Default)]
struct Sent(Vec<Vec<(Key, Modifiers)>>);

impl Output for Sent {
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> Result<Vec<Key>> {
        self.0.push(strokes.to_vec());
        Ok(Vec::new())
    }
}

#[test]
fn send_types_all_commands_at_once_but_those_it_cannot() {
    let mut sent = Sent::default();
    let commands = [
        OutputCommand::Backspace(2),
        OutputCommand::Text("a\n\r\tB".to_string()),
        OutputCommand::KeyCombo("nokey".to_string()),
        OutputCommand::Command("lookup".to_string()),
        OutputCommand::KeyCombo("control(c)".to_string()),
    ];
    send(&mut sent, &commands, Duration::ZERO).unwrap();
    let plain = [
        Key::Backspace,
        Key::Backspace,
        Key::Char('a'),
        Key::Return,
        Key::Return,
        Key::Tab,
        Key::Char('B'),
    ]
    .map(|key| (key, Modifiers::empty()));
    let expected = [&plain[..], &[(Key::Char('c'), Modifiers::CTRL)]].concat();
    assert_eq!(sent.0, [expected]);
}

/// Checks that text to press differs from text to type only in its keys.
#[proptest]
fn text_to_press_has_the_keys_of_text(#[strategy("[a-zA-Z0-9あ\n\t]{0,8}")] text: String) {
    let keys = |command| {
        let mut sent = Sent::default();
        send(&mut sent, &[command], Duration::ZERO).unwrap();
        sent.0.concat()
    };
    let typed = keys(OutputCommand::Text(text.clone())).into_iter();
    let expected = typed.map(|(key, modifiers)| match key {
        Key::Char(c) => (Key::Press(c), modifiers),
        key => (key, modifiers),
    });
    prop_assert_eq!(
        keys(OutputCommand::Type(text)),
        expected.collect::<Vec<_>>()
    );
}

#[test]
fn a_character_held_with_shift_alone_is_pressed() {
    let mut sent = Sent::default();
    let combo = OutputCommand::KeyCombo("shift(0) control(shift(a)) 1".to_owned());
    send(&mut sent, &[combo], Duration::ZERO).unwrap();
    let expected = [
        (Key::Press('0'), Modifiers::SHIFT),
        (Key::Char('a'), Modifiers::CTRL | Modifiers::SHIFT),
        (Key::Char('1'), Modifiers::empty()),
    ];
    assert_eq!(sent.0, [expected]);
}

#[test]
fn send_does_not_call_the_backend_without_keys() {
    let mut sent = Sent::default();
    send(&mut sent, &[], Duration::ZERO).unwrap();
    send(
        &mut sent,
        &[OutputCommand::Command("lookup".to_string())],
        Duration::ZERO,
    )
    .unwrap();
    assert!(sent.0.is_empty());
}

#[test]
fn summary_shows_each_command() {
    let commands = [
        OutputCommand::Backspace(3),
        OutputCommand::Text("cats".to_string()),
    ];
    assert_eq!(summary(&commands), "⌫3 \"cats\"");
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

/// Backend that records each call.
#[derive(Default)]
struct Calls(Vec<Vec<(Key, Modifiers)>>);

impl Output for Calls {
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> Result<Vec<Key>> {
        self.0.push(strokes.to_vec());
        Ok(Vec::new())
    }
}

#[proptest]
fn a_delay_splits_the_same_keys_between_held_modifiers(
    #[strategy("[a-c]{0,4}")] text: String,
    #[strategy(0..3usize)] tabs: usize,
) {
    let commands = [
        OutputCommand::Text(text),
        OutputCommand::KeyCombo(format!("Alt_L({})", "Tab ".repeat(tabs))),
        OutputCommand::Backspace(2),
    ];
    let (mut at_once, mut delayed) = (Calls::default(), Calls::default());
    send(&mut at_once, &commands, Duration::ZERO).unwrap();
    send(&mut delayed, &commands, Duration::from_nanos(1)).unwrap();
    prop_assert_eq!(at_once.0.concat(), delayed.0.concat());
    for group in &delayed.0 {
        prop_assert!(group.len() == 1 || group[0].1 == Modifiers::ALT);
    }
    let with_alt = delayed.0.iter().filter(|g| g[0].1 == Modifiers::ALT);
    prop_assert_eq!(with_alt.count(), usize::from(tabs > 0));
}

/// Checks that XTEST types only in a session of X11, and not under Wayland, which may set `DISPLAY`
/// too.
#[proptest]
fn a_session_with_wayland_is_not_one_of_x11(
    #[strategy(prop::option::of(":?[0-9]{0,1}"))] display: Option<String>,
    #[strategy(prop::option::of("(wayland-[0-9])?"))] wayland: Option<String>,
) {
    let var = |name: &str| match name {
        "DISPLAY" => display.clone().map(Into::into),
        "WAYLAND_DISPLAY" => wayland.clone().map(Into::into),
        _ => None,
    };
    let is_set = |value: &Option<String>| value.as_ref().is_some_and(|v| !v.is_empty());
    prop_assert_eq!(
        names_x11_session(var),
        is_set(&display) && !is_set(&wayland)
    );
}

/// Checks that the other backend stands in for one that is not available, and only then.
#[proptest]
fn the_first_available_backend_is_used(works: [bool; 2]) {
    let created = std::cell::Cell::new(0);
    let backends = [0, 1].map(|i| {
        let created = &created;
        move || {
            created.set(created.get() + 1);
            let error = PlatformError::backend(std::io::Error::other(i.to_string()));
            works[i].then_some(i).ok_or(error)
        }
    });
    let used = first_available(backends).map_err(|e| e.to_string());
    let expected = match works {
        [true, _] => Ok(0),
        [false, true] => Ok(1),
        [false, false] => Err("backend error: 1".to_owned()),
    };
    prop_assert_eq!(used, expected);
    prop_assert_eq!(created.get(), if works[0] { 1 } else { 2 });
}
