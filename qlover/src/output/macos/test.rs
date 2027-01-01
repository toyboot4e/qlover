use super::*;

#[test]
fn ansi_keycode_finds_both_levels() {
    assert_eq!(ansi_keycode('c'), Some((KeyCode::ANSI_C, false)));
    assert_eq!(ansi_keycode('C'), Some((KeyCode::ANSI_C, true)));
    assert_eq!(ansi_keycode('/'), Some((KeyCode::ANSI_SLASH, false)));
    assert_eq!(ansi_keycode('?'), Some((KeyCode::ANSI_SLASH, true)));
    assert_eq!(ansi_keycode('é'), None);
}

#[test]
fn event_flags_maps_each_modifier() {
    assert_eq!(
        event_flags(Modifiers::empty()),
        CGEventFlags::CGEventFlagNull
    );
    assert_eq!(
        event_flags(Modifiers::SUPER | Modifiers::SHIFT),
        CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift
    );
}

#[test]
fn named_keys_have_keycodes_of_their_own() {
    let keycodes = Key::NAMED
        .iter()
        .filter(|&&key| !matches!(key, Key::ImeOn | Key::ImeOff))
        .filter_map(|&key| named_keycode(key))
        .collect::<Vec<_>>();
    let distinct = keycodes.iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), keycodes.len());
    assert_eq!(named_keycode(Key::Delete), Some(KeyCode::FORWARD_DELETE));
    assert_eq!(named_keycode(Key::F(12)), Some(KeyCode::F12));
    assert_eq!(named_keycode(Key::F(20)), Some(0x5A));
    assert_eq!(named_keycode(Key::Keypad('0')), Some(0x52));
    assert_eq!(named_keycode(Key::ImeOn), named_keycode(Key::Hiragana));
    assert_eq!(named_keycode(Key::F(0)), None);
    assert_eq!(named_keycode(Key::F(21)), None);
    assert_eq!(named_keycode(Key::Keypad('x')), None);
    assert_eq!(named_keycode(Key::Henkan), None);
    assert_eq!(named_keycode(Key::Char('a')), None);
    assert_eq!(named_keycode(Key::Press('a')), None);
}

#[test]
fn space_types_without_shift() {
    assert_eq!(ansi_keycode(' '), Some((KeyCode::SPACE, false)));
}

#[test]
fn ansi_char_is_the_unshifted_character_of_a_key() {
    for keycode in 0..=CGKeyCode::MAX {
        if let Some(c) = ansi_char(keycode) {
            assert_eq!(ansi_keycode(c), Some((keycode, false)));
        }
    }
}

#[test]
fn every_steno_key_of_the_keyboard_has_a_keycode() {
    for (c, _) in crate::input::keyboard::KEYS {
        let (keycode, _) = ansi_keycode(c).unwrap();
        assert_eq!(ansi_char(keycode), Some(c));
    }
}
