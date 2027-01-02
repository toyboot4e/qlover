use proptest::prelude::*;
use test_strategy::proptest;

use super::{Board, BoardShape, DeviceKeymap, KEY, key_places};
use crate::{
    input::{Machine, keyboard::SPACE, plover_hid::key_bit},
    model::{
        keymap::DeviceKeys,
        keys::{StenoKeyboardLayout, parse_keyboard_layout},
        systems::{
            StenoSystem,
            data::DataSystem,
            test::{affixes, english, other},
        },
    },
};

fn layout(keys: &str) -> StenoKeyboardLayout {
    parse_keyboard_layout(keys, None).unwrap().unwrap()
}

/// Returns the keymap of a system, whose keys a Plover HID device presses.
fn keymap_of(system: &DataSystem) -> DeviceKeymap {
    let keys = DeviceKeys::of(system, Machine::PloverHid);
    DeviceKeymap::of(system.keyboard(), &keys)
}

/// Draws a board with each key as its letter, or a dot without one, with two columns and two rows
/// for a plain key.
fn draw(board: &Board) -> Vec<String> {
    let mut cells = vec![vec![' '; board.width.into()]; board.height.into()];
    for key in &board.keys {
        let p = key.place;
        let letter = if key.letter == ' ' { '.' } else { key.letter };
        for row in &mut cells[p.y.into()..(p.y + p.height).into()] {
            for cell in &mut row[p.x.into()..(p.x + p.width).into()] {
                assert_eq!(*cell, ' ', "{letter} overlaps");
                *cell = letter;
            }
        }
    }
    let half = usize::from(KEY / 2);
    cells
        .iter()
        .step_by(half)
        .map(|row| row.iter().step_by(half).collect::<String>())
        .map(|row| row.trim_end().to_owned())
        .collect()
}

/// Draws the board of a system.
fn drawn(system: &DataSystem, shape: BoardShape) -> Vec<String> {
    draw(&Board::new(system.keyboard(), &keymap_of(system), shape))
}

#[test]
fn english_keys_lie_as_on_each_keyboard() {
    let english = |shape| drawn(&english(), shape);
    assert_eq!(
        english(BoardShape::StenoMachine),
        [
            "####################",
            "####################",
            "SSTTPPHH**FFPPLLTTDD",
            "SSTTPPHH**FFPPLLTTDD",
            "SSKKWWRR**RRBBGGSSZZ",
            "SSKKWWRR**RRBBGGSSZZ",
            "    AAOO  EEUU",
            "    AAOO  EEUU",
        ]
    );
    assert_eq!(
        english(BoardShape::UniV4),
        [
            "SSTTPPHH**  **FFPPLLTTDD",
            "SSTTPPHH**  **FFPPLLTTDD",
            "SSKKWWRR**  **RRBBGGSSZZ",
            "SSKKWWRR**  **RRBBGGSSZZ",
            "",
            "    ##AAOO  EEUU##",
            "    ##AAOO  EEUU##",
        ]
    );
    assert_eq!(
        english(BoardShape::Polyglot),
        [
            "..SSTTPPHH**  **FFPPLLTTDD",
            "..SSTTPPHH**  **FFPPLLTTDD",
            "..SSKKWWRR**  **RRBBGGSSZZ",
            "..SSKKWWRR**  **RRBBGGSSZZ",
            "............  ............",
            "............  ............",
            "      ##AAOO  EEUU##",
            "      ##AAOO  EEUU##",
        ]
    );
    assert_eq!(
        english(BoardShape::Asterisk),
        [
            "########        ########",
            "########        ########",
            "SSTTPPHH**    **FFPPLLTTDD",
            "SSTTPPHH**    **FFPPLLTTDD",
            "SSKKWWRR**    **RRBBGGSSZZ",
            "SSKKWWRR**    **RRBBGGSSZZ",
            "",
            "      AAOO    EEUU",
            "      AAOO    EEUU",
        ]
    );
    assert_eq!(
        english(BoardShape::Leversteno),
        [
            "######################",
            "######################",
            "SSTTPPHH****FFPPLLTTDD",
            "SSTTPPHH****FFPPLLTTDD",
            "SSTTPPHH****FFPPLLTTDD",
            "SSKKWWRR****RRBBGGSSZZ",
            "SSKKWWRR****RRBBGGSSZZ",
            "SSKKWWRR****RRBBGGSSZZ",
            "     AAOO  EEUU",
            "     AAOO  EEUU",
            "     AAOO  EEUU",
        ]
    );
    assert_eq!(
        english(BoardShape::Multisteno),
        [
            "..##########    ##########..",
            "..##########    ##########..",
            "..SSTTPPHH**    **FFPPLLTTDD",
            "..SSTTPPHH**    **FFPPLLTTDD",
            "..SSKKWWRR**    **RRBBGGSSZZ",
            "..SSKKWWRR**    **RRBBGGSSZZ",
            "",
            "       AAOO##  ##EEUU",
            "       AAOO##  ##EEUU",
        ]
    );
    assert_eq!(
        english(BoardShape::Ecosteno),
        [
            "  ########        ########",
            "  ########        ########",
            "..SSTTPPHH**    **FFPPLLTTDD",
            "..SSTTPPHH**    **FFPPLLTTDD",
            "..SSKKWWRR**    **RRBBGGSSZZ",
            "..SSKKWWRR**    **RRBBGGSSZZ",
            "",
            "        AAOO    EEUU",
            "        AAOO    EEUU",
        ]
    );
    // Columns that start a quarter of a key lower read as the half below it.
    let rows = english(BoardShape::Jarne);
    assert_eq!(rows[1], "..SSTTPPHH**      **FFPPLLTTDD");
    assert_eq!(rows[3], "..SSKKWWRR**      **RRBBGGSSZZ");
    assert_eq!(rows[5], "............      ............");
    assert_eq!(rows[9], "        ..AAOO  EEUU ##");
    let rows = english(BoardShape::Jaffle);
    assert_eq!(rows[1], "............          ............");
    assert_eq!(rows[3], "..SSTTPPHH**          **FFPPLLTTDD");
    assert_eq!(rows[5], "..SSKKWWRR**          **RRBBGGSSZZ");
    assert_eq!(rows[7], "............          ............");
    assert_eq!(rows[11], "        ..AAOO..  ..EEUU ##");
    assert_eq!(
        english(BoardShape::Mejiro31),
        [
            "##SSTTPPHH**  **FFPPLLTTDD",
            "##SSTTPPHH**  **FFPPLLTTDD",
            "##SSKKWWRR**  **RRBBGGSSZZ",
            "##SSKKWWRR**  **RRBBGGSSZZ",
            "",
            "        ####  ####",
            "        ####  ####",
            "        AAOO..EEUU",
            "        AAOO..EEUU",
        ]
    );
    // The third row starts at a quarter of a key, which reads as the half before it.
    let rows = english(BoardShape::Keyboard);
    assert_eq!(rows[0], "########################");
    assert_eq!(rows[2], " SSTTPPHH****FFPPLLTTDD....");
    assert!(rows[4].contains("SKKWWRR****RRBBGGSSZZ"), "{rows:?}");
    assert!(rows[6].contains("....AAOO..EEUU......"), "{rows:?}");
}

#[test]
fn a_system_can_give_the_keys_of_a_device_another_use() {
    let rows = drawn(&other(), BoardShape::UniV4);
    assert_eq!(rows[0], "##TTPPHH**  **FFPPLLTTDD");
    assert_eq!(rows[2], "SSKKWWRR**  **RRBBGGSSZZ");
}

#[test]
fn keys_of_a_system_of_its_own_lie_on_a_steno_keyboard() {
    let rows = drawn(&affixes(), BoardShape::UniV4);
    assert_eq!(rows[0], "~~KKTTSS&&  **MMNN....gg");
    assert_eq!(rows[2], "++KKNNSS&&  ..LLTT......");
    assert!(rows[5].starts_with("    ..AAEE  YYII"), "{rows:?}");
}

#[test]
fn devices_have_their_number_of_keys() {
    let system = english();
    let keymap = keymap_of(&system);
    let count = |shape| Board::new(system.keyboard(), &keymap, shape).keys.len();
    assert_eq!(count(BoardShape::Mejiro31), 31);
    assert_eq!(count(BoardShape::UniV4), 28);
    assert_eq!(count(BoardShape::Polyglot), 42);
    assert_eq!(count(BoardShape::Asterisk), 26);
    assert_eq!(count(BoardShape::Leversteno), 24);
    assert_eq!(count(BoardShape::Multisteno), 42);
    assert_eq!(count(BoardShape::Ecosteno), 32);
    assert_eq!(count(BoardShape::Jarne), 42);
    assert_eq!(count(BoardShape::Jaffle), 56);
}

#[test]
fn keys_that_a_keyboard_lacks_lie_in_a_row() {
    let board = |keys, shape| {
        draw(&Board::new(
            &layout(keys),
            &DeviceKeymap::from_hid([None; 64]),
            shape,
        ))
    };
    assert_eq!(
        board("S- X- * -E -Q", BoardShape::StenoMachine),
        ["SSXX**EEQQ"; 2]
    );
    // Two keys would share a place.
    assert_eq!(board("S- S- -T", BoardShape::StenoMachine), ["SSSSTT"; 2]);
    let uni = board("S- X-", BoardShape::UniV4);
    assert_eq!(uni[0], "..........  ............");
    assert_eq!(uni[7..], ["SSXX"; 2]);
}

/// Checks that each key of a stroke has a place, whatever the system.
#[proptest]
fn every_key_has_a_place_without_overlapping(
    #[strategy(prop::collection::vec("[A-Z#*]-", 0..12))] left: Vec<String>,
    #[strategy(prop::collection::vec("-[A-Z]", 0..12))] right: Vec<String>,
    #[strategy(prop::collection::vec(prop::option::of(any::<prop::sample::Index>()), 64))]
    keymap: Vec<Option<prop::sample::Index>>,
    #[strategy(prop::sample::select(&BoardShape::ALL))] shape: BoardShape,
) {
    let layout = layout(&[left, right].concat().join(" "));
    let len = layout.keys.len();
    let keymap = DeviceKeymap::from_hid(std::array::from_fn(|bit| {
        keymap[bit].filter(|_| len > 0).map(|i| i.index(len))
    }));
    let board = Board::new(&layout, &keymap, shape);
    draw(&board);
    let mut indices = board
        .keys
        .iter()
        .filter_map(|k| k.index)
        .collect::<Vec<_>>();
    indices.sort_unstable();
    indices.dedup();
    prop_assert_eq!(indices, (0..len).collect::<Vec<_>>());
    for key in &board.keys {
        let letter = key.index.map_or(' ', |i| layout.keys[i].letter);
        prop_assert_eq!(key.letter, letter);
    }
}

#[test]
fn keymaps_name_the_place_in_the_paper_tape() {
    let system = english();
    let keymap = keymap_of(&system);
    let letter = |name| {
        let index = keymap.hid[key_bit(name).unwrap()].unwrap();
        system.keyboard().paper_tape_header().chars().nth(index)
    };
    assert_eq!(letter("S2-"), Some('S'));
    assert_eq!(letter("-Z"), Some('Z'));
    assert_eq!(keymap.hid[key_bit("X1").unwrap()], None);
}

#[test]
fn rows_of_a_us_keyboard_are_staggered() {
    let system = english();
    let board = Board::new(system.keyboard(), &keymap_of(&system), BoardShape::Keyboard);
    let left = |y| {
        let row = board.keys.iter().filter(|k| k.place.y == y * KEY);
        row.map(|k| k.place.x).min().unwrap()
    };
    // The places are in quarters of a key.
    assert_eq!([left(0), left(1), left(2), left(3)], [0, 2, 3, 5]);
}

#[test]
fn a_keyboard_shows_what_its_own_keys_press() {
    let system = english();
    let mut keys = DeviceKeys::of(&system, Machine::Keyboard);
    let bit = |name| Machine::Keyboard.key_bit(name).unwrap();
    let board = |keys: &DeviceKeys, shape| {
        let keymap = DeviceKeymap::of(system.keyboard(), keys);
        draw(&Board::new(system.keyboard(), &keymap, shape))
    };
    // The default keys show the same as those of a Plover HID device.
    for shape in BoardShape::ALL {
        assert_eq!(board(&keys, shape), drawn(&system, shape));
    }
    let s = keys.get(bit("q"));
    keys.set(bit("q"), None);
    keys.set(bit("]"), s);
    keys.set(bit("space"), keys.get(bit("c")));
    let rows = board(&keys, BoardShape::Keyboard);
    assert!(rows[2].starts_with(" ..TT"), "{rows:?}");
    assert!(rows[2].ends_with("DDSS.."), "{rows:?}");
    assert_eq!(rows[8], "      AAAAAAAAAAAA");
    assert!(board(&keys, BoardShape::UniV4)[0].starts_with("..TT"));
}

#[test]
fn every_key_of_a_machine_has_a_place_of_its_own() {
    for (machine, count) in [
        (Machine::PloverHid, 64),
        (Machine::GeminiPr, 42),
        (Machine::TxBolt, 23),
        (Machine::Passport, 28),
        (Machine::Procat, 23),
        (Machine::Stentura, 24),
        (Machine::Keyboard, SPACE + 1),
    ] {
        let places = key_places(machine);
        let mut bits = places.iter().map(|p| p.0).collect::<Vec<_>>();
        bits.sort_unstable();
        assert_eq!(bits, (0..count).collect::<Vec<_>>());
        for (i, (_, a)) in places.iter().enumerate() {
            for (_, b) in &places[..i] {
                let apart = a.x + a.width <= b.x
                    || b.x + b.width <= a.x
                    || a.y + a.height <= b.y
                    || b.y + b.height <= a.y;
                assert!(apart, "{machine:?}: {a:?} and {b:?}");
            }
        }
    }
}
