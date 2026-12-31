use std::collections::BTreeMap;

use proptest::prelude::*;
use test_strategy::proptest;

use crate::{
    input::{
        Machine,
        plover_hid::{key_bit, key_name},
    },
    model::{
        keymap::{DeviceKeys, Keymap, Keymaps},
        keys::LetterWithSide,
        systems::{
            StenoSystem,
            data::{DataSystem, SystemError},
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

#[test]
fn a_profile_changes_the_keys_of_each_machine() {
    let mut system = DataSystem::from_toml(ENGLISH_TOML).unwrap();
    let keymap = |key: &str| Keymap::from([("*".to_owned(), vec![key.to_owned()])]);
    let bad = Keymaps {
        plover_hid: keymap("X1"),
        keyboard: keymap("X1"),
        ..Keymaps::default()
    };
    assert!(matches!(system.remap(&bad), Err(SystemError::DeviceKey(k)) if k == "X1"));
    let x1 = 1 << key_bit("X1").unwrap();
    assert_eq!(system.hid_to_keys(x1), []);
    let good = Keymaps {
        plover_hid: keymap("X1"),
        ..Keymaps::default()
    };
    system.remap(&good).unwrap();
    assert_eq!(
        system.hid_to_keys(x1),
        [LetterWithSide::parse("*").unwrap()]
    );
    // The file of the system still tells what to go back to.
    let own = DataSystem::from_toml(ENGLISH_TOML).unwrap();
    for machine in Machine::ALL {
        assert_eq!(system.system_keys(machine), DeviceKeys::of(&own, machine));
    }
    system.remap(&Keymaps::default()).unwrap();
    assert_eq!(system.hid_to_keys(u64::MAX), own.hid_to_keys(u64::MAX));
}

/// Checks that a system file changes the keys of a machine as a profile would, and no others.
#[proptest]
fn a_system_file_changes_the_keys_of_each_machine(
    #[strategy(prop::sample::select(&Machine::ALL[..]))] machine: Machine,
    #[strategy(prop::collection::btree_map(0..23usize, prop::collection::vec(0..64usize, 0..3), 0..5))]
    listed: BTreeMap<usize, Vec<usize>>,
) {
    prop_assume!(machine != Machine::PloverHid);
    let own = DataSystem::from_toml(ENGLISH_TOML).unwrap();
    let keymap = listed.iter().map(|(&key, bits)| {
        let names = bits.iter().filter_map(|&bit| machine.key_name(bit));
        (own.keyboard().keys[key].to_string(), names.collect())
    });
    let keymap = keymap.collect::<Keymap>();
    let table = match machine {
        Machine::GeminiPr => "gemini_pr",
        _ => "keyboard",
    };
    let text = toml::to_string(&keymap).unwrap();
    let system = DataSystem::from_toml(&format!("{ENGLISH_TOML}\n[keymaps.{table}]\n{text}"));

    let mut expected = own.system_keys(machine);
    match expected.remap(&keymap, own.keyboard()) {
        Err(e) => prop_assert_eq!(system.unwrap_err().to_string(), e.to_string()),
        Ok(()) => {
            let system = system.unwrap();
            for other in Machine::ALL {
                let keys = system.system_keys(other);
                if other == machine {
                    prop_assert_eq!(&keys, &expected);
                } else {
                    prop_assert_eq!(keys, own.system_keys(other));
                }
            }
        }
    }
}
