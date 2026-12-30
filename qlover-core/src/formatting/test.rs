use proptest::prelude::*;
use test_strategy::proptest;

use crate::formatting::pieces;

#[proptest]
fn pieces_keep_every_brace_free_character(#[strategy("[a-c{}\\\\ ]{0,12}")] text: String) {
    let joined = pieces(&text).concat();
    let strip = |s: &str| {
        s.chars()
            .filter(|c| !"{}\\".contains(*c))
            .collect::<String>()
    };
    prop_assert_eq!(strip(&joined), strip(&text));
}
