use proptest::prelude::*;
use serde_json::json;
use test_strategy::proptest;

use super::PacketReader;
use crate::input::{
    Machine,
    plover_hid::Bitmask,
    steno_keys::test::{names, strokes_of_plover},
};

/// Reads bytes, with `None` for silence, and returns the keys of every packet.
fn read(reads: &[Option<u8>]) -> Vec<Bitmask> {
    let mut reader = PacketReader::default();
    let mut chords = Vec::new();
    for read in reads {
        match read {
            Some(byte) => chords.extend(reader.push(*byte)),
            None => reader.reset(),
        }
    }
    chords
}

/// Any packets, most of them valid, and noise.
fn reads() -> impl Strategy<Value = Vec<Option<u8>>> {
    let packet =
        (0..0x80u8, any::<[u8; 2]>()).prop_map(|(a, [b, c])| [a, b, c, 0xFF].map(Some).to_vec());
    let noise = prop::collection::vec(prop::option::weighted(0.8, any::<u8>()), 1..6);
    let reads = prop_oneof![3 => packet, 1 => noise, 1 => Just(vec![None])];
    prop::collection::vec(reads, 0..10).prop_map(|reads| reads.concat())
}

#[proptest]
fn strokes_are_those_of_plover(#[strategy(reads())] reads: Vec<Option<u8>>) {
    if let Some(expected) = strokes_of_plover(Machine::Procat, &reads) {
        prop_assert_eq!(names(Machine::Procat, &read(&reads)), expected);
    }
}

#[test]
fn only_valid_packets_are_strokes() {
    let strokes = |bytes: &[u8]| {
        let reads = bytes.iter().copied().map(Some).collect::<Vec<_>>();
        names(Machine::Procat, &read(&reads))
    };
    assert_eq!(strokes(&[0x20, 0, 0, 0xFF]), json!([["S-"]]));
    assert_eq!(strokes(&[0x40, 0, 0x01, 0xFF]), json!([["#", "-Z"]]));
    assert_eq!(strokes(&[0x80, 0, 0, 0xFF]), json!([]));
    assert_eq!(strokes(&[0x20, 0, 0, 0]), json!([]));
}

#[test]
fn silence_drops_a_packet_cut_short() {
    let whole = [0x20, 0, 0, 0xFF].map(Some);
    let reads = [&[Some(0x10), None][..], &whole].concat();
    assert_eq!(names(Machine::Procat, &read(&reads)), json!([["S-"]]));
}
