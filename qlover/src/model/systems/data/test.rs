use std::collections::BTreeMap;

use proptest::prelude::*;
use test_strategy::proptest;

use crate::{
    input::plover_hid::key_name,
    model::{
        keys::LetterWithSide,
        systems::{
            StenoSystem,
            data::{DataSystem, Keymap, SystemError},
            test::{ENGLISH_TOML, affixes, other},
        },
    },
};

/// Returns the English key that a Plover HID key name presses, as Plover's English keymap does.
fn english_key(hid_name: &str) -> LetterWithSide {
    let name = match hid_name {
        "S1-" | "S2-" => "S-",
        n if n.starts_with('*') => "*",
        n if n.starts_with('#') => "#",
        n => n,
    };
    LetterWithSide::parse(name).unwrap()
}

#[proptest]
fn english_maps_hid_keys_like_plover(bits: u64) {
    let system = DataSystem::from_toml(ENGLISH_TOML).unwrap();
    let expected = (0..64)
        .filter(|&i| bits & (1 << i) != 0)
        .filter_map(|i| key_name(i).map(english_key))
        .collect::<Vec<_>>();
    assert_eq!(system.hid_to_keys(bits), expected);
}

#[test]
fn english_reads_its_rules() {
    let system = DataSystem::from_toml(ENGLISH_TOML).unwrap();
    let kbd = system.keyboard();
    assert_eq!(system.name(), "Test Steno");
    assert_eq!(system.undo_stroke(), kbd.parse_stroke("*"));
    let suffixes = ["-Z", "-D", "-S", "-G"].map(|s| kbd.parse_stroke(s).unwrap());
    assert_eq!(system.suffix_keys(), suffixes);
    assert_eq!(
        system.default_dictionaries(),
        ["commands.json", "words.json", "builtin:numbers"]
    );
    assert_eq!(
        kbd.canoncial_from_stroke(kbd.parse_stroke("KAT").unwrap()),
        "KAT"
    );
}

#[test]
fn reads_a_system_with_its_own_keys() {
    let system = affixes();
    let kbd = system.keyboard();
    assert_eq!(system.version(), "3.1");
    assert_eq!(system.undo_stroke(), kbd.parse_stroke("-ML"));
    let x1 = 1 << 25;
    let s1 = 1 << 63;
    let keys = system.hid_to_keys(x1 | s1);
    assert_eq!(
        keys,
        [
            LetterWithSide::parse("-z").unwrap(),
            LetterWithSide::parse("~-").unwrap()
        ]
    );
    let stroke = kbd.stroke_from_keys(&keys).unwrap();
    assert_eq!(kbd.canoncial_from_stroke(stroke), "~-z");
}

#[test]
fn rejects_invalid_systems() {
    let with = |from: &str, to: &str| {
        assert!(ENGLISH_TOML.contains(from), "{from}");
        DataSystem::from_toml(&ENGLISH_TOML.replacen(from, to, 1))
    };
    assert!(matches!(
        with("format = 1", "format = 3"),
        Err(SystemError::Format { found: 3 })
    ));
    assert!(matches!(
        with("format = 1", "format = 3\nfuture_field = true"),
        Err(SystemError::Format { found: 3 })
    ));
    assert!(matches!(
        with("name =", "nickname ="),
        Err(SystemError::Parse(_))
    ));
    assert!(matches!(
        with("\"T-\" = [\"T-\"]", "\"Q-\" = [\"T-\"]"),
        Err(SystemError::KeymapKey(k)) if k == "Q-"
    ));
    assert!(matches!(
        with("\"T-\" = [\"T-\"]", "\"T-\" = [\"T9-\"]"),
        Err(SystemError::DeviceKey(k)) if k == "T9-"
    ));
    assert!(matches!(
        with("\"T-\" = [\"T-\"]", "\"T-\" = [\"K-\"]"),
        Err(SystemError::DeviceKeyTwice(k)) if k == "K-"
    ));
    assert!(matches!(
        with("\"A- O- * -E -U\"", "\"A- * -E -U\""),
        Err(SystemError::ImplicitHyphenKeys(_))
    ));
    assert!(matches!(
        with("builtin:numbers", "builtin:nope"),
        Err(SystemError::Dictionary(d)) if d == "nope"
    ));
    assert!(matches!(
        with("undo_stroke = \"*\"", "undo_stroke = \"Q\""),
        Err(SystemError::Key(k)) if k == "Q"
    ));
}

/// Checks that a system needs format 2 to have a program or options for one.
#[proptest]
fn only_format_2_has_programs(is_first: bool, program: bool, options: bool) {
    let mut fields = format!("format = {}\n", if is_first { 1 } else { 2 });
    if program {
        fields += "program = \"a.wasm\"\n";
    }
    if options {
        fields += "program_options = { a = 1 }\n";
    }
    let read = DataSystem::from_toml(&ENGLISH_TOML.replacen("format = 1\n", &fields, 1));
    if is_first && (program || options) {
        prop_assert!(matches!(read, Err(SystemError::ProgramFormat)));
    } else {
        let system = read.unwrap();
        prop_assert_eq!(system.program_file(), program.then_some("a.wasm"));
        // Reading the module is up to the configuration.
        prop_assert!(system.program().is_none());
    }
}

#[proptest]
fn other_maps_the_upper_left_key_to_the_number_key(bits: u64) {
    let system = other();
    let expected = (0..64)
        .filter(|&i| bits & (1 << i) != 0)
        .filter_map(key_name)
        .map(|name| match name {
            "S1-" => LetterWithSide::parse("#").unwrap(),
            name => english_key(name),
        })
        .collect::<Vec<_>>();
    assert_eq!(system.hid_to_keys(bits), expected);
}

#[proptest]
fn a_keymap_changes_only_the_steno_keys_it_lists(
    #[strategy(prop::collection::btree_map(0..23usize, prop::collection::vec(0..64usize, 0..4), 0..6))]
    listed: BTreeMap<usize, Vec<usize>>,
) {
    let system = DataSystem::from_toml(ENGLISH_TOML).unwrap();
    let keys = system.keyboard().keys.clone();
    let named = |bit: &usize| key_name(*bit).map(str::to_owned);
    let keymap = listed
        .iter()
        .map(|(&key, bits)| {
            (
                keys[key].to_string(),
                bits.iter().filter_map(named).collect(),
            )
        })
        .collect::<Keymap>();
    let mut remapped = system.clone();
    let result = remapped.remap(&keymap);

    let pressed = |system: &DataSystem, bit: usize| system.hid_to_keys(1 << bit).first().copied();
    let mut device_keys = keymap.values().flatten().collect::<Vec<_>>();
    let count = device_keys.len();
    device_keys.sort_unstable();
    device_keys.dedup();
    let twice = device_keys.len() < count;
    prop_assert_eq!(
        matches!(result, Err(SystemError::DeviceKeyTwice(_))),
        twice,
        "{:?}",
        result
    );
    for bit in 0..64 {
        let before = pressed(&system, bit);
        let listed_by = named(&bit).and_then(|name| {
            let (key, _) = keymap.iter().find(|(_, names)| names.contains(&name))?;
            LetterWithSide::parse(key)
        });
        let expected = if twice {
            before
        } else {
            listed_by.or(before.filter(|key| !keymap.contains_key(&key.to_string())))
        };
        prop_assert_eq!(pressed(&remapped, bit), expected, "{:?}", named(&bit));
    }
}

#[test]
fn a_keymap_of_unknown_keys_changes_nothing() {
    let mut system = DataSystem::from_toml(ENGLISH_TOML).unwrap();
    let keymap = |key: &str, device_key: &str| {
        Keymap::from([
            ("*".to_owned(), vec!["S1-".to_owned()]),
            (key.to_owned(), vec![device_key.to_owned()]),
        ])
    };
    assert!(matches!(
        system.remap(&keymap("Q-", "T-")),
        Err(SystemError::KeymapKey(k)) if k == "Q-"
    ));
    assert!(matches!(
        system.remap(&keymap("T-", "T9-")),
        Err(SystemError::DeviceKey(k)) if k == "T9-"
    ));
    assert_eq!(
        system.hid_to_keys(u64::MAX),
        DataSystem::from_toml(ENGLISH_TOML)
            .unwrap()
            .hid_to_keys(u64::MAX)
    );
}
