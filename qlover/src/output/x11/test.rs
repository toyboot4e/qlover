use proptest::prelude::*;
use test_strategy::proptest;

use super::*;

/// Lowest keycode of an X11 server.
const MIN_KEYCODE: u8 = 8;

/// Returns the keysym of a character that has one.
fn keysym(c: char) -> u32 {
    char_to_keysym(c).unwrap()
}

#[proptest]
fn keysyms_are_read_back(c: char) {
    prop_assert_eq!(char_to_keysym(c).is_none(), c.is_control());
    prop_assert!(char_to_keysym(c).is_none_or(|sym| keysym_to_char(sym) == Some(c)));
}

/// Checks that every keycode is either a key or spare, and that a spare one is not lost when the
/// keyboard mapping is read again, unless another client gave it a symbol.
#[proptest]
fn spare_keys_stay_spare(
    #[strategy(prop::collection::vec(prop::option::of(prop::char::range('a', 'z')), 1..40))]
    symbols: Vec<Option<char>>,
    #[strategy(any::<prop::sample::Index>())] given: prop::sample::Index,
    #[strategy(prop::char::range('あ', 'ん'))] c: char,
    taken: bool,
) {
    let mut keysyms = symbols
        .iter()
        .flat_map(|c| {
            [
                c.map_or(0, keysym),
                c.map_or(0, |c| keysym(c.to_ascii_uppercase())),
            ]
        })
        .collect::<Vec<_>>();
    let mut keys = Keys::new(MIN_KEYCODE, 2, &keysyms, &Keys::default());
    let empty = symbols.iter().filter(|c| c.is_none()).count();
    prop_assert_eq!(keys.spares.len(), empty);
    prop_assert!(keys.spares.iter().all(|spare| spare.c.is_none()));
    for c in symbols.iter().flatten() {
        prop_assert!(keys.chars.contains_key(c) && !keys.chars.contains_key(&'é'));
    }
    prop_assume!(empty > 0);

    let given = given.index(empty);
    keys.spares[given].c = Some(c);
    keys.spares[given].used = Some(Instant::now());
    let keycode = keys.spares[given].keycode;
    let i = usize::from(keycode - MIN_KEYCODE) * 2;
    keysyms[i..i + 2].fill(keysym(if taken { 'é' } else { c }));
    let read = Keys::new(MIN_KEYCODE, 2, &keysyms, &keys);
    prop_assert_eq!(read.spares.len(), empty - usize::from(taken));
    prop_assert_eq!(read.chars.contains_key(&'é'), taken);
    prop_assert!(!read.chars.contains_key(&c));
    // It was pressed last, so that the others get a symbol before it.
    let last = read.spares.back().map(|spare| spare.keycode);
    prop_assert!(taken || last == Some(keycode));
}

#[test]
fn layouts_have_their_variants() {
    for (names, expected) in [
        ("evdev\0pc105\0us,de\0,neo\0\0", Some("us,de(neo)")),
        ("evdev\0pc105\0us\0\0\0", Some("us")),
        ("evdev\0pc105\0\0\0\0", None),
        ("", None),
    ] {
        assert_eq!(
            layouts_of(names.as_bytes()).as_deref(),
            expected,
            "{names:?}"
        );
    }
}
