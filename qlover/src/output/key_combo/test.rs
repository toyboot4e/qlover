use test_strategy::proptest;

use crate::output::{
    Key, Modifiers,
    key_combo::{KeyComboError, LATIN1_NAMES, named_char, parse},
};

/// Result of [`parse`].
type Taps = Result<Vec<(Key, Modifiers)>, KeyComboError>;

#[test]
fn parses_plover_key_combinations() {
    let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
    let cases: &[(&str, Taps)] = &[
        ("a", Ok(vec![(Key::Char('a'), Modifiers::empty())])),
        ("Control_L(c)", Ok(vec![(Key::Char('c'), Modifiers::CTRL)])),
        ("command(a)", Ok(vec![(Key::Char('a'), Modifiers::SUPER)])),
        ("option (minus)", Ok(vec![(Key::Char('-'), Modifiers::ALT)])),
        (
            "control(shift(a) b) Return",
            Ok(vec![
                (Key::Char('a'), ctrl_shift),
                (Key::Char('b'), Modifiers::CTRL),
                (Key::Return, Modifiers::empty()),
            ]),
        ),
        (
            "BackSpace tab escape",
            Ok(vec![
                (Key::Backspace, Modifiers::empty()),
                (Key::Tab, Modifiers::empty()),
                (Key::Escape, Modifiers::empty()),
            ]),
        ),
        (
            "Control_L(Left) Delete Prior next F12 Home end",
            Ok(vec![
                (Key::Left, Modifiers::CTRL),
                (Key::Delete, Modifiers::empty()),
                (Key::PageUp, Modifiers::empty()),
                (Key::PageDown, Modifiers::empty()),
                (Key::F(12), Modifiers::empty()),
                (Key::Home, Modifiers::empty()),
                (Key::End, Modifiers::empty()),
            ]),
        ),
        (
            "ime_on IME_OFF",
            Ok(vec![
                (Key::ImeOn, Modifiers::empty()),
                (Key::ImeOff, Modifiers::empty()),
            ]),
        ),
        ("f13", Err(KeyComboError::UnknownKey("f13".into()))),
        ("", Ok(vec![])),
        ("nokey", Err(KeyComboError::UnknownKey("nokey".into()))),
        ("a(b)", Err(KeyComboError::HeldKey("a".into()))),
        ("control(a", Err(KeyComboError::Unbalanced)),
        ("a)", Err(KeyComboError::Unbalanced)),
        ("a+b", Err(KeyComboError::InvalidChar('+'))),
    ];
    for (combo, expected) in cases {
        assert_eq!(&parse(combo), expected, "{combo}");
    }
}

#[proptest]
fn single_letters_tap_themselves(#[strategy("[a-z0-9]")] letter: String) {
    let c = letter.chars().next().unwrap();
    assert_eq!(parse(&letter), Ok(vec![(Key::Char(c), Modifiers::empty())]));
    let held = format!("shift({letter})");
    assert_eq!(parse(&held), Ok(vec![(Key::Char(c), Modifiers::SHIFT)]));
}

#[test]
fn parses_the_combinations_of_plover_commands_dictionary() {
    for combo in [
        "Alt_L(Left)",
        "Alt_L(Right)",
        "Alt_L(Tab Tab)",
        "BackSpace",
        "Control_L(End)",
        "Control_L(Home)",
        "Control_L(Left)",
        "Control_L(Right)",
        "Control_L(c)",
        "Delete",
        "Down",
        "Escape",
        "Left",
        "Return",
        "Right",
        "Super_L(w)",
        "Tab",
        "Up",
    ] {
        assert!(parse(combo).is_ok(), "{combo}");
    }
}

#[test]
fn every_named_key_and_modifier_has_the_names_of_plover() {
    let keys: &[(&str, Key)] = &[
        ("BackSpace", Key::Backspace),
        ("Return", Key::Return),
        ("Tab", Key::Tab),
        ("Escape", Key::Escape),
        ("Delete", Key::Delete),
        ("Insert", Key::Insert),
        ("Home", Key::Home),
        ("End", Key::End),
        ("Prior", Key::PageUp),
        ("Page_Up", Key::PageUp),
        ("Next", Key::PageDown),
        ("Page_Down", Key::PageDown),
        ("Left", Key::Left),
        ("Right", Key::Right),
        ("Up", Key::Up),
        ("Down", Key::Down),
    ];
    for &(name, key) in keys {
        assert_eq!(parse(name), Ok(vec![(key, Modifiers::empty())]), "{name}");
    }
    let modifiers: &[(&[&str], Modifiers)] = &[
        (&["Control", "Control_L", "Control_R"], Modifiers::CTRL),
        (&["Shift", "Shift_L", "Shift_R"], Modifiers::SHIFT),
        (&["Alt", "Alt_L", "Alt_R", "Option"], Modifiers::ALT),
        (
            &["Super", "Super_L", "Super_R", "Command", "Windows"],
            Modifiers::SUPER,
        ),
    ];
    for &(names, modifier) in modifiers {
        for name in names {
            let held = Ok(vec![(Key::Char('a'), modifier)]);
            assert_eq!(parse(&format!("{name}(a)")), held, "{name}");
        }
    }
}

#[test]
fn latin1_names_stand_for_their_characters() {
    for (name, c) in [
        ("space", ' '),
        ("slash", '/'),
        ("at", '@'),
        ("quoteleft", '`'),
        ("asciitilde", '~'),
        ("questiondown", '¿'),
        ("multiply", '×'),
        ("ssharp", 'ß'),
        ("division", '÷'),
        ("ydiaeresis", 'ÿ'),
        ("ooblique", 'Ø'),
        ("clear", '\u{b}'),
    ] {
        assert_eq!(named_char(name), Some(c), "{name}");
    }
    let names = LATIN1_NAMES.iter().flat_map(|(_, names)| names.split(' '));
    let mut names = names.collect::<Vec<_>>();
    let len = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), len);
    assert_eq!(named_char("nokey"), None);
}
