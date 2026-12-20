use test_strategy::proptest;

use crate::model::formatting::words::{
    capitalize_all_words, char_len, common_prefix_len, drop_last_chars, fragments,
    has_word_boundary, last_chars, rightmost_word, take_chars, upper_first_word, words,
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
fn fragments_cover_the_text(#[strategy(TEXT)] s: String) {
    let frags = fragments(&s);
    assert_eq!(frags.concat(), s);
    for frag in &frags[1..] {
        assert!(!frag.starts_with(char::is_whitespace));
    }
}

#[proptest]
fn rightmost_word_ends_the_text(#[strategy(TEXT)] s: String) {
    let word = rightmost_word(&s);
    assert!(s.ends_with(&word));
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
        assert!(has_word_boundary(&s));
    }
}

#[proptest]
fn case_changes_keep_the_words(#[strategy(TEXT)] s: String) {
    assert_eq!(capitalize_all_words(&s).to_lowercase(), s.to_lowercase());
    assert_eq!(upper_first_word(&s).to_lowercase(), s.to_lowercase());
}

#[proptest]
fn char_slices_split_the_text(#[strategy(TEXT)] s: String, #[strategy(0usize..20)] n: usize) {
    let len = char_len(&s);
    assert_eq!(
        format!(
            "{}{}",
            take_chars(&s, n),
            last_chars(&s, len.saturating_sub(n))
        ),
        s
    );
    assert_eq!(
        drop_last_chars(&s, n),
        take_chars(&s, len.saturating_sub(n))
    );
}

#[proptest]
fn common_prefix_is_shared(#[strategy(TEXT)] a: String, #[strategy(TEXT)] b: String) {
    let n = common_prefix_len(&a, &b);
    assert_eq!(take_chars(&a, n), take_chars(&b, n));
    if n < char_len(&a) && n < char_len(&b) {
        assert_ne!(a.chars().nth(n), b.chars().nth(n));
    }
}

#[test]
fn splits_words_like_plover() {
    assert_eq!(
        words("Something something, blah! Blah: 45.8... (blah: foo42)   "),
        [
            "Something ",
            "something",
            ", ",
            "blah",
            "! ",
            "Blah",
            ": ",
            "45.8",
            "... ",
            "(",
            "blah",
            ": ",
            "foo42",
            ")   ",
        ]
    );
    assert_eq!(
        words("don't re-enter 1,000"),
        ["don't ", "re-enter ", "1,000"]
    );
}
