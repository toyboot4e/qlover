use proptest::prelude::*;
use test_strategy::proptest;

use crate::model::formatting::words::{
    WordCase, char_len, has_boundary, last_chars, shared_len, title, unfinished_word, words,
};

/// Text with words, numbers, punctuation and whitespace.
const TEXT: &str = "[a-zA-Zé0-9.,'!_ \\t-]{0,16}";

#[proptest]
fn words_cover_the_text_after_leading_whitespace(#[strategy(TEXT)] s: String) {
    assert_eq!(words(&s).concat(), s.trim_start());
    for word in words(&s) {
        assert!(!word.is_empty() && !word.starts_with(char::is_whitespace));
    }
}

#[proptest]
fn unfinished_word_ends_the_text(#[strategy(TEXT)] s: String) {
    let word = unfinished_word(&s);
    assert!(s.ends_with(word));
    assert_eq!(
        word.is_empty(),
        words(&s)
            .last()
            .is_none_or(|w| w.ends_with(char::is_whitespace))
    );
}

#[proptest]
fn several_words_have_a_boundary(#[strategy(TEXT)] s: String) {
    if words(&s).len() > 1 {
        assert!(has_boundary(&s));
    }
}

#[proptest]
fn case_changes_keep_the_words(#[strategy(TEXT)] s: String) {
    assert_eq!(title(&s).to_lowercase(), s.to_lowercase());
    assert_eq!(WordCase::Shout.apply(&s).to_lowercase(), s.to_lowercase());
}

#[proptest]
fn last_chars_end_the_text(#[strategy(TEXT)] s: String, #[strategy(0usize..20)] n: usize) {
    let last = last_chars(&s, n);
    assert!(s.ends_with(last));
    assert_eq!(char_len(last), char_len(&s).min(n));
}

#[proptest]
fn shared_start_is_the_longest(#[strategy(TEXT)] a: String, #[strategy(TEXT)] b: String) {
    let n = shared_len(&a, &b);
    assert_eq!(a[..n], b[..n]);
    let next = (a[n..].chars().next(), b[n..].chars().next());
    assert!(next.0.is_none() || next.0 != next.1);
}

/// Names of every [`WordCase`] in dictionaries.
const CASE_NAMES: &[(&str, WordCase)] = &[
    ("cap_first_word", WordCase::Capital),
    ("lower_first_char", WordCase::Uncapital),
    ("upper_first_word", WordCase::Shout),
];

#[proptest]
fn case_names_parse_in_any_case(
    #[strategy(prop::sample::select(CASE_NAMES))] entry: (&'static str, WordCase),
    #[strategy(prop::collection::vec(any::<bool>(), 16))] upper: Vec<bool>,
) {
    let (name, case) = entry;
    let name = name
        .chars()
        .zip(upper.iter().cycle())
        .map(|(c, &up)| if up { c.to_ascii_uppercase() } else { c })
        .collect::<String>();
    prop_assert_eq!(WordCase::from_name(&name), Some(case));
}

#[test]
fn splits_words_like_plover() {
    assert_eq!(
        words("Tea, scones; 12.50?! [qlover_9]  "),
        [
            "Tea", ", ", "scones", "; ", "12.50", "?! ", "[", "qlover_9", "]  ",
        ]
    );
    assert_eq!(
        words("don't re-enter 1,000"),
        ["don't ", "re-enter ", "1,000"]
    );
}
