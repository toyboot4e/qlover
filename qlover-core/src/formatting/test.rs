use proptest::prelude::*;
use test_strategy::proptest;

use crate::formatting::{pieces, writes_only};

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

/// Checks that only the written text counts, and not what makes up a command.
#[test]
fn only_written_text_is_tested() {
    let writes_x = |text| !writes_only(text, |c| c != 'x' && c != '{' && c != '#');
    for text in [
        "x",
        "a x",
        "{^x}",
        "{^x^}",
        "{&x}",
        "{:glue:x}",
        "{~|x^}",
        "{:stop:x}",
        "{:stitch:a:x}",
        "{:retro_currency:x c}",
        "{MODE:SET_SPACE:x}",
        "{=[a]/x/b}",
        "{=[a]/b/x}",
        "a \\{",
        "#",
    ] {
        assert!(writes_x(text), "{text}");
    }
    for text in [
        "",
        "a",
        "{^a}",
        "{#x}",
        "{@x}",
        "{PLOVER:x}",
        "{=x/a/b}",
        "{-|}",
        "{x}",
        "{}",
    ] {
        assert!(!writes_x(text), "{text}");
    }
}

#[proptest]
fn plain_text_is_tested_in_full(#[strategy("[a-dé ]{0,8}")] text: String) {
    prop_assert_eq!(writes_only(&text, |c| c != 'é'), !text.contains('é'));
}
