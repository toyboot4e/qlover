use std::collections::BTreeMap;

use proptest::prelude::*;
use test_strategy::proptest;

use super::{DeviceKeys, Keymap};
use crate::{
    input::Machine,
    model::{
        keys::LetterWithSide,
        systems::{StenoSystem, data::SystemError, test::english},
    },
};

/// Any [`Machine`].
fn machine() -> impl Strategy<Value = Machine> {
    prop::sample::select(&Machine::ALL)
}

#[test]
fn every_key_of_a_machine_has_a_name_of_its_own() {
    for machine in Machine::ALL {
        for bit in 0..70 {
            if let Some(name) = machine.key_name(bit) {
                assert_eq!(machine.key_bit(&name), Some(bit), "{name}");
            } else {
                assert_eq!(machine.hid_bit(bit), None, "{machine:?} {bit}");
            }
        }
        assert_eq!(machine.key_bit("no such key"), None);
    }
}

#[proptest]
fn a_keymap_changes_only_the_steno_keys_it_lists(
    #[strategy(machine())] machine: Machine,
    #[strategy(prop::collection::btree_map(0..23usize, prop::collection::vec(0..64usize, 0..4), 0..6))]
    listed: BTreeMap<usize, Vec<usize>>,
) {
    let system = english();
    let layout = system.keyboard();
    let named = |&bit: &usize| machine.key_name(bit);
    let keymap = listed
        .iter()
        .map(|(&key, bits)| {
            let names = bits.iter().filter_map(named).collect();
            (layout.keys[key].to_string(), names)
        })
        .collect::<Keymap>();
    let before = DeviceKeys::of(&system, machine);
    let mut after = before.clone();
    let result = after.remap(&keymap, layout);

    let mut device_keys = keymap.values().flatten().collect::<Vec<_>>();
    let count = device_keys.len();
    device_keys.sort_unstable();
    device_keys.dedup();
    if device_keys.len() < count {
        prop_assert!(matches!(result, Err(SystemError::DeviceKeyTwice(_))));
        prop_assert_eq!(after, before);
        return Ok(());
    }
    prop_assert!(result.is_ok(), "{:?}", result);
    for bit in 0..64 {
        let listed_by = machine.key_name(bit).and_then(|name| {
            let (key, _) = keymap.iter().find(|(_, names)| names.contains(&name))?;
            LetterWithSide::parse(key)
        });
        let kept = before
            .get(bit)
            .filter(|key| !keymap.contains_key(&key.to_string()));
        prop_assert_eq!(after.get(bit), listed_by.or(kept), "{}", bit);
    }
}

/// Checks that the changes between any keys make the same keys again, and list no other.
#[proptest]
fn changes_make_the_same_keys(
    #[strategy(machine())] machine: Machine,
    #[strategy(prop::collection::vec((0..70usize, prop::option::of(0..23usize)), 0..12))]
    edits: Vec<(usize, Option<usize>)>,
) {
    let system = english();
    let layout = system.keyboard();
    let base = DeviceKeys::of(&system, machine);
    let mut edited = base.clone();
    for (bit, key) in edits {
        let key = key.map(|i| layout.keys[i]);
        edited.set(bit, key);
        let there = machine.key_name(bit).is_some();
        prop_assert_eq!(edited.get(bit), key.filter(|_| there));
    }
    let changes = edited.changes_from(&base, layout);
    let mut remapped = base.clone();
    remapped.remap(&changes, layout).unwrap();
    prop_assert_eq!(&remapped, &edited);
    for name in changes.keys() {
        let key = LetterWithSide::parse(name);
        let differs = |bit| (base.get(bit) == key) != (edited.get(bit) == key);
        prop_assert!((0..64).any(differs));
    }
}

#[proptest]
fn held_keys_press_their_steno_keys(#[strategy(machine())] machine: Machine, bits: u64) {
    let keys = DeviceKeys::of(&english(), machine);
    prop_assert_eq!(keys.pressed(bits), keys.pressed(bits & keys.mask()));
    prop_assert_eq!(
        keys.pressed(bits).len(),
        (bits & keys.mask()).count_ones() as usize
    );
}

#[test]
fn a_keymap_of_unknown_keys_changes_nothing() {
    let system = english();
    let mut keys = DeviceKeys::of(&system, Machine::Keyboard);
    let before = keys.clone();
    let mut remap = |key: &str, device_key: &str| {
        let keymap = Keymap::from([
            ("*".to_owned(), vec!["q".to_owned()]),
            (key.to_owned(), vec![device_key.to_owned()]),
        ]);
        keys.remap(&keymap, system.keyboard())
    };
    assert!(matches!(remap("Q-", "w"), Err(SystemError::KeymapKey(k)) if k == "Q-"));
    assert!(matches!(remap("T-", "S1-"), Err(SystemError::DeviceKey(k)) if k == "S1-"));
    assert_eq!(keys, before);
}
