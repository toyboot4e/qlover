use proptest::prelude::*;
use serde_json::json;
use test_strategy::proptest;

use super::{KEYS, MAX_LEN, PacketReader};
use crate::input::{
    Machine,
    plover_hid::Bitmask,
    steno_keys::test::{names, strokes_of_plover},
};

/// Reads text, and returns the keys of every packet.
fn read(text: &str) -> Vec<Bitmask> {
    let mut reader = PacketReader::default();
    text.bytes().filter_map(|byte| reader.push(byte)).collect()
}

/// Returns the names of the keys of every packet of a text.
fn strokes(text: &str) -> serde_json::Value {
    names(Machine::Passport, &read(text))
}

/// Any packet.
fn packet() -> impl Strategy<Value = String> {
    let names = KEYS.map(|key| key.0).to_vec();
    let keys = prop::sample::subsequence(names, 0..=KEYS.len());
    (keys, "[0-9a-fA-F]{28}").prop_map(|(names, depths)| {
        let keys = names.into_iter().zip(depths.chars());
        let keys = keys.map(|(name, depth)| format!("{name}{depth}"));
        format!("<123/{}/checksum>", keys.collect::<String>())
    })
}

#[proptest]
fn strokes_are_those_of_plover(
    #[strategy(prop::collection::vec(packet(), 0..5))] packets: Vec<String>,
) {
    let text = packets.concat();
    let reads = text.bytes().map(Some).collect::<Vec<_>>();
    if let Some(expected) = strokes_of_plover(Machine::Passport, &reads) {
        prop_assert_eq!(strokes(&text), expected);
    }
}

/// Checks that noise stops no later packet from being read, where Plover raises.
#[proptest]
fn reading_recovers_after_any_bytes(
    #[strategy("[ -~]{0,300}")] noise: String,
    #[strategy(packet())] packet: String,
) {
    let expected = read(&packet);
    prop_assert_eq!(expected.len(), 1);
    let found = read(&(noise + &packet));
    prop_assert_eq!(found.last(), expected.last());
}

#[test]
fn a_key_is_pressed_from_half_its_depth() {
    assert_eq!(strokes("<1/S9T8A7/x>"), json!([["S", "T"]]));
}

#[test]
fn malformed_packets_are_dropped() {
    for text in ["<>", "<1>", "<1/S/x>", "<1/Sx/x>", "S9/Tf/x>", "<1/S9<"] {
        assert_eq!(read(text), [], "{text}");
    }
    let padded = |n: usize| format!("<{}/S9/>", "1".repeat(n));
    // The slashes and the key are four bytes.
    assert_eq!(strokes(&padded(MAX_LEN - 4)), json!([["S"]]));
    assert_eq!(read(&padded(MAX_LEN - 3)), []);
}
