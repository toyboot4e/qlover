use proptest::prelude::*;
use test_strategy::proptest;

use super::{Bitmask, REPORT_ID, parse_report};

#[proptest]
fn parse_report_reads_the_first_8_bytes_as_big_endian(keys: u64, rest: Vec<u8>) {
    let mut data = keys.to_be_bytes().to_vec();
    data.extend(rest);
    prop_assert_eq!(parse_report(REPORT_ID, &data), Some(Bitmask(keys)));
}

#[proptest]
fn parse_report_rejects_other_report_ids(
    #[filter(#id != REPORT_ID)] id: u8,
    #[strategy(prop::collection::vec(any::<u8>(), 8..64))] data: Vec<u8>,
) {
    prop_assert_eq!(parse_report(id, &data), None);
}

#[proptest]
fn parse_report_rejects_short_reports(
    #[strategy(prop::collection::vec(any::<u8>(), 0..8))] data: Vec<u8>,
) {
    prop_assert_eq!(parse_report(REPORT_ID, &data), None);
}
