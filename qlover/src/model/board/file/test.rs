use proptest::prelude::*;
use test_strategy::proptest;

use super::{BoardFileError, DrawnKeyboard, MAX_LENGTH};
use crate::{
    input::Machine,
    model::board::{KEY, Place},
};

/// Reads a keyboard with one row of these fields.
fn read(machine: Machine, row: &str) -> Result<DrawnKeyboard, BoardFileError> {
    let machine = machine.name();
    DrawnKeyboard::from_toml(&format!(
        "format = 1\nname = \"A\"\nmachine = \"{machine}\"\nrows = [{{ {row} }}]"
    ))
}

/// Checks that the keys of a row are those named, next to each other from its place on.
#[proptest]
fn keys_of_a_row_lie_next_to_each_other(
    #[strategy(prop::sample::select(&Machine::ALL))] machine: Machine,
    #[strategy(prop::collection::vec(prop::option::of(any::<prop::sample::Index>()), 0..8))]
    keys: Vec<Option<prop::sample::Index>>,
    #[strategy((0..40_u16, 0..40_u16, 1..20_u16, 1..20_u16))] place: (u16, u16, u16, u16),
    optional: bool,
) {
    let count = (0..64)
        .filter(|&bit| machine.key_name(bit).is_some())
        .count();
    let bits = keys
        .iter()
        .map(|k| k.map(|i| i.index(count)))
        .collect::<Vec<_>>();
    let names = bits
        .iter()
        .map(|bit| bit.map_or("_".to_owned(), |bit| machine.key_name(bit).unwrap()))
        .collect::<Vec<_>>()
        .join(" ");
    let (x, y, width, height) = place;
    let [left, top, w, h] = [x, y, width, height].map(|n| f64::from(n) / f64::from(KEY));
    // Quotes and backslashes are names of keys.
    let row = format!(
        "x = {left}, y = {top}, width = {w}, height = {h}, optional = {optional}, keys = '''{names} '''"
    );
    let board = read(machine, &row).unwrap();
    prop_assert_eq!(board.machine, machine);
    prop_assert_eq!(board.keys.len(), bits.len());
    for ((i, key), bit) in (0..).zip(&board.keys).zip(bits) {
        prop_assert_eq!(key.bit, bit);
        prop_assert_eq!(key.optional, optional);
        let x = x + i * width;
        prop_assert_eq!(
            key.place,
            Place {
                x,
                y,
                width,
                height
            }
        );
    }
}

#[test]
fn a_row_has_plain_keys_unless_told() {
    let board = read(Machine::PloverHid, "x = 1, y = 0.25, keys = \"S1-\"").unwrap();
    let key = board.keys[0];
    assert_eq!(
        key.place,
        Place {
            x: KEY,
            y: 1,
            width: KEY,
            height: KEY
        }
    );
    assert!(!key.optional);
}

#[test]
fn a_keyboard_has_only_keys_of_its_machine() {
    let row = "x = 0, y = 0, keys = \"q\"";
    assert!(read(Machine::Keyboard, row).is_ok());
    for machine in [Machine::PloverHid, Machine::GeminiPr] {
        let error = read(machine, row).unwrap_err();
        assert!(
            matches!(&error, BoardFileError::Key(name) if name == "q"),
            "{error}"
        );
    }
}

#[test]
fn lengths_are_quarters_of_a_key_in_range() {
    let read = |row: &str| read(Machine::PloverHid, row);
    let last = format!("x = {MAX_LENGTH}, y = 0, keys = ");
    assert!(read(&format!("{last}\"S1-\"")).is_ok());
    for row in [
        "x = 0.1, y = 0, keys = \"S1-\"",
        "x = -1, y = 0, keys = \"S1-\"",
        "x = 0, y = nan, keys = \"S1-\"",
        "x = 0, y = 101, keys = \"S1-\"",
        "x = 0, y = 0, width = 0, keys = \"S1-\"",
        "x = 0, y = 0, height = 0, keys = \"S1-\"",
        &format!("{last}\"S1- T-\""),
    ] {
        let error = read(row).unwrap_err();
        assert!(matches!(error, BoardFileError::Length(_)), "{row}: {error}");
    }
}

#[test]
fn a_typo_in_a_field_is_an_error() {
    let error = read(Machine::PloverHid, "x = 0, y = 0, wide = 2, keys = \"\"").unwrap_err();
    assert!(matches!(error, BoardFileError::Toml(_)), "{error}");
}

#[test]
fn a_file_in_another_format_tells_it() {
    for format in [0, 2] {
        let error = DrawnKeyboard::from_toml(&format!("format = {format}\nkeys = 1")).unwrap_err();
        assert!(
            matches!(error, BoardFileError::Format(f) if f == format),
            "{error}"
        );
    }
}
