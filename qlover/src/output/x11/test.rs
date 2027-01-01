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
    prop_assert!(keys.spares.iter().all(|spare| spare.keysym.is_none()));
    for c in symbols.iter().flatten() {
        prop_assert!(keys.chars.contains_key(c) && !keys.chars.contains_key(&'é'));
    }
    prop_assume!(empty > 0);

    let given = given.index(empty);
    keys.spares[given].keysym = Some(keysym(c));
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
fn keys_without_characters_are_found_by_their_keysyms() {
    let keysyms = [0xFF23, 0, 0xFF2A, 0, 0, 0];
    let keys = Keys::new(MIN_KEYCODE, 2, &keysyms, &Keys::default());
    assert_eq!(keys.named.get(&Key::Henkan), Some(&MIN_KEYCODE));
    assert_eq!(
        keys.named.get(&Key::ZenkakuHankaku),
        Some(&(MIN_KEYCODE + 1))
    );
    assert_eq!(keys.named.get(&Key::ImeOff), Some(&(MIN_KEYCODE + 1)));
    assert_eq!(keys.named.get(&Key::Muhenkan), None);
    assert_eq!(keys.spares.len(), 1);
}

#[test]
fn spare_keys_take_any_key_but_those_of_the_input_method() {
    assert_eq!(spare_keysym(Key::Char('a')), Some(u32::from('a')));
    assert_eq!(spare_keysym(Key::Press('あ')), Some(0x0100_3042));
    assert_eq!(spare_keysym(Key::Char('\u{7}')), None);
    assert_eq!(spare_keysym(Key::Henkan), Some(0xFF23));
    assert_eq!(spare_keysym(Key::AudioMute), Some(0x1008_FF12));
    assert_eq!(spare_keysym(Key::ImeOn), None);
    assert_eq!(spare_keysym(Key::ImeOff), None);
}

/// Checks that a spare key given a key without a character keeps it when the mapping is read
/// again.
#[test]
fn spare_keys_keep_keys_without_characters() {
    let mut keysyms = vec![u32::from('a'), u32::from('A'), 0, 0];
    let mut keys = Keys::new(MIN_KEYCODE, 2, &keysyms, &Keys::default());
    keys.spares[0].keysym = Some(0xFF22);
    keysyms[2..].fill(0xFF22);
    let read = Keys::new(MIN_KEYCODE, 2, &keysyms, &keys);
    assert_eq!(read.spares.len(), 1);
    assert_eq!(read.spares[0].keysym, Some(0xFF22));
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
