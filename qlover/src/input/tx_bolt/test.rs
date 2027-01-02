use proptest::prelude::*;
use test_strategy::proptest;

use super::PacketReader;
use crate::input::{
    Machine,
    plover_hid::Bitmask,
    steno_keys::test::{names, strokes_of_plover},
};

/// Reads bytes, with `None` for silence, and returns the keys of every chord.
fn read(reads: &[Option<u8>]) -> Vec<Bitmask> {
    let mut reader = PacketReader::default();
    let push = |read: &Option<u8>| match read {
        Some(byte) => reader.push(*byte),
        None => reader.finish(),
    };
    reads.iter().filter_map(push).collect()
}

#[proptest]
fn strokes_are_those_of_plover(
    #[strategy(prop::collection::vec(prop::option::weighted(0.9, any::<u8>()), 0..30))]
    mut reads: Vec<Option<u8>>,
) {
    reads.push(None);
    if let Some(expected) = strokes_of_plover(Machine::TxBolt, &reads) {
        prop_assert_eq!(names(Machine::TxBolt, &read(&reads)), expected);
    }
}

#[test]
fn chords_end_by_their_last_set_a_lower_one_or_silence() {
    let strokes = |reads: &[Option<u8>]| names(Machine::TxBolt, &read(reads));
    // The chords are `KAT`, whose `-T` is of the last set, and then `S-` twice.
    let bytes = [0x04, 0x42, 0xC1, 0x01, 0x01].map(Some);
    assert_eq!(
        strokes(&bytes),
        serde_json::json!([["-T", "A-", "K-"], ["S-"]])
    );
    assert_eq!(
        strokes(&[&bytes[..], &[None]].concat()),
        serde_json::json!([["-T", "A-", "K-"], ["S-"], ["S-"]])
    );
    assert_eq!(strokes(&[Some(0xD0)]), serde_json::json!([["#"]]));
    assert_eq!(
        strokes(&[Some(0), None, Some(0), None]),
        serde_json::json!([])
    );
}
