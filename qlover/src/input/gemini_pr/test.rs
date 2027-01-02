use proptest::prelude::*;
use test_strategy::proptest;

use super::{FIRST_BYTE, KEY_NAMES, PACKET_LEN, PacketReader};
use crate::{
    input::{Machine, plover_hid::Bitmask},
    model::{keymap::DeviceKeys, keys::LetterWithSide, systems::test::english},
    test::PLOVER_ENGLISH,
};

/// Any packet.
pub(in crate::input) fn packet() -> impl Strategy<Value = [u8; PACKET_LEN]> {
    any::<[u8; PACKET_LEN]>().prop_map(|mut packet| {
        packet[0] |= FIRST_BYTE;
        for byte in &mut packet[1..] {
            *byte &= !FIRST_BYTE;
        }
        packet
    })
}

/// Reads bytes, and returns the keys of every packet.
pub(in crate::input) fn read(bytes: &[u8]) -> Vec<Bitmask> {
    let mut reader = PacketReader::default();
    bytes.iter().filter_map(|&b| reader.push(b)).collect()
}

#[proptest]
fn keys_are_those_of_plover(#[strategy(packet())] packet: [u8; PACKET_LEN]) {
    let Some(plover) = PLOVER_ENGLISH.as_ref() else {
        return Ok(());
    };
    let device_keys = DeviceKeys::of(&english(), Machine::GeminiPr);
    let chart = plover["gemini_pr_chart"].as_array().unwrap();
    prop_assert!(chart.iter().eq(KEY_NAMES));
    let keymap = plover["gemini_pr"].as_object().unwrap();
    let mut expected = (0..PACKET_LEN * 7)
        .filter(|i| packet[i / 7] & (0x40 >> (i % 7)) != 0)
        .filter_map(|i| {
            let (key, _) = keymap
                .iter()
                .find(|(_, device)| device.as_array().unwrap().contains(&chart[i]))
                .unwrap();
            (key != "no-op").then(|| LetterWithSide::parse(key).unwrap().to_string())
        })
        .collect::<Vec<_>>();
    let [keys] = read(&packet)[..] else {
        panic!("one packet");
    };
    let mut found = device_keys
        .pressed(keys.0)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    expected.sort();
    found.sort();
    prop_assert_eq!(found, expected);
}

#[proptest]
fn reading_recovers_after_any_bytes(
    #[strategy(prop::collection::vec(any::<u8>(), 0..20))] noise: Vec<u8>,
    #[strategy(prop::collection::vec(packet(), 1..4))] packets: Vec<[u8; PACKET_LEN]>,
) {
    let expected = packets.iter().flat_map(|p| read(p)).collect::<Vec<_>>();
    prop_assert_eq!(expected.len(), packets.len());
    let found = read(&[noise, packets.concat()].concat());
    prop_assert_eq!(&found[found.len() - expected.len()..], &expected[..]);
}

/// Returns the keys of a device by their names.
fn keys(names: &[&str]) -> Bitmask {
    Bitmask(
        names
            .iter()
            .map(|n| 1 << Machine::GeminiPr.key_bit(n).unwrap())
            .sum(),
    )
}

#[test]
fn packets_of_known_chords() {
    #[rustfmt::skip]
    let cases: &[([u8; PACKET_LEN], &[&str])] = &[
        ([0x80, 0x40, 0, 0, 0, 0], &["S1-"]),
        ([0x80, 0, 0, 0, 0, 0x01], &["-Z"]),
        ([0x80, 0x08, 0x20, 0, 0x04, 0], &["K-", "A-", "-T"]),
        ([0x80, 0x18, 0x10, 0, 0x08, 0], &["T-", "K-", "O-", "-G"]),
        ([0x80, 0, 0x0C, 0x30, 0, 0], &["*1", "*2", "*3", "*4"]),
        ([0xA0, 0, 0, 0, 0, 0x40], &["#1", "#7"]),
        ([0xC0, 0, 0x03, 0x40, 0, 0], &["Fn", "res1", "res2", "pwr"]),
        ([0x80, 0, 0, 0, 0, 0], &[]),
    ];
    for (packet, names) in cases {
        assert_eq!(read(packet), [keys(names)], "{packet:02X?}");
    }
}

#[test]
fn a_packet_cut_short_is_dropped() {
    let whole = [0x80, 0x40, 0, 0, 0, 0];
    for len in 1..PACKET_LEN {
        let cut = &[0xFF, 0x7F, 0x7F, 0x7F, 0x7F][..len];
        assert_eq!(read(&[cut, &whole].concat()), [keys(&["S1-"])]);
    }
}

#[test]
fn bytes_that_follow_no_first_byte_are_dropped() {
    assert_eq!(read(&[0x7F; 12]), []);
    let bytes = [0x01, 0x80, 0x40, 0, 0, 0, 0, 0x7F, 0x7F];
    assert_eq!(read(&bytes), [keys(&["S1-"])]);
}
