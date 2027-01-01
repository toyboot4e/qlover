use proptest::prelude::*;
use test_strategy::proptest;

use crate::{
    hid::Tap,
    key::{Key, Modifiers},
};

#[test]
fn keys_have_the_usages_of_the_hid_tables() {
    for (key, usage, modifiers) in [
        (Key::Char('a'), 0x04, 0),
        (Key::Char('Z'), 0x1D, 2),
        (Key::Char('1'), 0x1E, 0),
        (Key::Char('0'), 0x27, 0),
        (Key::Char(')'), 0x27, 2),
        (Key::Char(' '), 0x2C, 0),
        (Key::Char('-'), 0x2D, 0),
        (Key::Char('+'), 0x2E, 2),
        (Key::Char('{'), 0x2F, 2),
        (Key::Char(']'), 0x30, 0),
        (Key::Char('\\'), 0x31, 0),
        (Key::Char(':'), 0x33, 2),
        (Key::Char('"'), 0x34, 2),
        (Key::Char('~'), 0x35, 2),
        (Key::Char(','), 0x36, 0),
        (Key::Char('?'), 0x38, 2),
        (Key::F(1), 0x3A, 0),
        (Key::F(12), 0x45, 0),
        (Key::F(13), 0x68, 0),
        (Key::F(24), 0x73, 0),
        (Key::Keypad('/'), 0x54, 0),
        (Key::Keypad('1'), 0x59, 0),
        (Key::Keypad('9'), 0x61, 0),
        (Key::Keypad('0'), 0x62, 0),
        (Key::KeypadEnter, 0x58, 0),
        (Key::Menu, 0x65, 0),
        (Key::AudioMute, 0x7F, 0),
        (Key::Henkan, 0x8A, 0),
        (Key::Muhenkan, 0x8B, 0),
        (Key::ZenkakuHankaku, 0x94, 0),
    ] {
        let tap = Tap::of(key, Modifiers::empty());
        assert_eq!(tap, Some(Tap { usage, modifiers }), "{key:?}");
    }
    for key in [
        Key::Char('é'),
        Key::F(25),
        Key::Keypad('x'),
        Key::AudioPlay,
        Key::Kanji,
    ] {
        assert_eq!(Tap::of(key, Modifiers::empty()), None, "{key:?}");
    }
}

#[proptest]
fn printable_characters_have_keys_of_their_own(
    #[strategy(prop::char::range(' ', '~'))] a: char,
    #[strategy(prop::char::range(' ', '~'))] b: char,
) {
    let [x, y] = [a, b].map(|c| Tap::of(Key::Char(c), Modifiers::empty()).unwrap());
    prop_assert_eq!(a == b, x == y);
}
