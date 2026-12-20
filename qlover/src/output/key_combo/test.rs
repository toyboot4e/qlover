use test_strategy::proptest;

use crate::output::{
    Key, Modifiers,
    key_combo::{KeyComboError, parse},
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
