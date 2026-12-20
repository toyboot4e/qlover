use test_strategy::proptest;

use crate::{
    model::orthography::{ENGLISH_RULES, add_suffix},
    test::PLOVER_ENGLISH,
};

/// Examples from the comments of Plover's English orthography rules.
const EXAMPLES: &[(&str, &str, &str)] = &[
    ("artistic", "ly", "artistically"),
    ("humble", "ly", "humbly"),
    ("statute", "ry", "statutory"),
    ("confirm", "tory", "confirmatory"),
    ("supervise", "ary", "supervisory"),
    ("frequent", "cy", "frequency"),
    ("establish", "s", "establishes"),
    ("speech", "s", "speeches"),
    ("cherry", "s", "cherries"),
    ("die", "ing", "dying"),
    ("metallurgy", "ist", "metallurgist"),
    ("beauty", "ful", "beautiful"),
    ("write", "en", "written"),
    ("pretty", "ify", "prettify"),
    ("fantastic", "ical", "fantastical"),
    ("complementary", "ity", "complementarity"),
    ("perform", "tive", "performative"),
    ("token", "ize", "tokenize"),
    ("conditional", "ize", "conditionalize"),
    ("category", "ize", "categorize"),
    ("criminal", "ology", "criminology"),
    ("similar", "ish", "similarish"),
    ("free", "ed", "freed"),
    ("narrate", "ing", "narrating"),
    ("defer", "ed", "deferred"),
    ("walk", "ing", "walking"),
    ("Speech", "s", "Speeches"),
    ("march", "s", "marches"),
    ("search", "s", "searches"),
    ("cat", "s things", "cats things"),
];

#[test]
fn adds_suffixes_like_plover() {
    for &(word, suffix, expected) in EXAMPLES {
        assert_eq!(add_suffix(word, suffix), expected, "{word} + {suffix}");
    }
}

#[proptest]
fn keeps_the_rest_after_a_space(
    #[strategy("[a-z]{1,8}")] word: String,
    #[strategy("[a-z]{1,4}")] suffix: String,
    #[strategy("[a-z ]{0,8}")] rest: String,
) {
    let with_rest = add_suffix(&word, &format!("{suffix} {rest}"));
    assert_eq!(with_rest, format!("{} {rest}", add_suffix(&word, &suffix)));
}

#[test]
fn rules_match_plover_english_stenotype() {
    let Some(plover) = PLOVER_ENGLISH.as_ref() else {
        return;
    };
    let rules = plover["orthography_rules"].as_array().unwrap();
    assert_eq!(rules.len(), ENGLISH_RULES.len());
    let mut rewritten = Vec::new();
    for (rule, &(pattern, replacement)) in rules.iter().zip(ENGLISH_RULES) {
        let (plover_pattern, plover_replacement) =
            (rule[0].as_str().unwrap(), rule[1].as_str().unwrap());
        let plover_replacement = (1..=9).fold(plover_replacement.to_owned(), |r, n| {
            r.replace(&format!("\\{n}"), &format!("${{{n}}}"))
        });
        assert_eq!(replacement, plover_replacement, "{plover_pattern}");
        if pattern != plover_pattern {
            rewritten.push(plover_pattern);
        }
    }
    // The `regex` crate has no lookbehind, so the one rule with it is rewritten.
    assert_eq!(rewritten.len(), 1, "{rewritten:?}");
    assert!(rewritten[0].contains("(?<"), "{rewritten:?}");
}
