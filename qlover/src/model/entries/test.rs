use proptest::prelude::*;
use test_strategy::proptest;

use super::{EntryFilter, FoundEntry};
use crate::model::{
    dictionary::{Dictionaries, Outline, Output, StenoDictionary},
    systems::{StenoSystem, test::english},
};

/// Creates dictionaries of outlines and texts.
fn dictionaries(stack: &[&[(&str, &str)]]) -> Dictionaries {
    let dictionary = |entries: &&[(&str, &str)]| {
        let entries = entries.iter().map(|(outline, text)| {
            let strokes = outline.split('/').map(str::to_owned).collect();
            (Outline(strokes), Output::String((*text).to_owned()))
        });
        StenoDictionary::new(entries.collect())
    };
    Dictionaries {
        stack: stack.iter().map(dictionary).collect(),
    }
}

/// Finds entries, as their dictionaries, outlines and texts.
fn find(dicts: &Dictionaries, outline: &str, text: &str) -> Vec<(usize, String, String)> {
    let filter = EntryFilter {
        outline: outline.to_owned(),
        text: text.to_owned(),
    };
    let system = english();
    let (found, count) = filter.find(dicts, system.keyboard(), usize::MAX);
    assert_eq!(found.len(), count);
    let entry = |e: FoundEntry| (e.dictionary, e.outline.to_string(), e.text);
    found.into_iter().map(entry).collect()
}

#[test]
fn entries_come_in_steno_order_by_both_starts() {
    let dicts = dictionaries(&[
        &[("KAT", "cat"), ("T", "it"), ("KAT/TKOG", "Catdog")],
        &[("KAT", "CAT"), ("S", "is"), ("TKOG", "a\nb")],
    ]);
    let entry = |i, outline: &str, text: &str| (i, outline.to_owned(), text.to_owned());
    let cats = [
        entry(0, "KAT", "cat"),
        entry(1, "KAT", "CAT"),
        entry(0, "KAT/TKOG", "Catdog"),
    ];
    assert_eq!(find(&dicts, "", "cat"), cats);
    assert_eq!(find(&dicts, "kat", ""), cats);
    assert_eq!(find(&dicts, "KAT/", " c"), cats[2..]);
    let all_i = [entry(1, "S", "is"), entry(0, "T", "it")];
    assert_eq!(find(&dicts, "", "I"), all_i);
    assert_eq!(find(&dicts, "", "a\\n"), [entry(1, "TKOG", "a\\nb")]);
    assert_eq!(find(&dicts, " ", ""), []);
}

/// Checks that the entries that the filter has in full come before those that go on.
#[proptest]
fn whole_matches_come_first(
    #[strategy(prop::collection::vec(("[STK]{1,2}", "[abA]{1,2}"), 0..12))] entries: Vec<(
        String,
        String,
    )>,
    #[strategy("[STK]?")] outline: String,
    #[strategy("[ab]{0,2}")] text: String,
) {
    let entries = entries
        .iter()
        .map(|(o, t)| (o.as_str(), t.as_str()))
        .collect::<Vec<_>>();
    let found = find(&dictionaries(&[&entries]), &outline, &text);
    let is_whole = |(_, o, t): &(usize, String, String)| {
        (outline.is_empty() || *o == outline) && (text.is_empty() || t.eq_ignore_ascii_case(&text))
    };
    prop_assert!(found.is_sorted_by_key(|entry| !is_whole(entry)));
}

/// Checks that a limit keeps the first entries, and that each one found starts as asked.
#[proptest]
fn a_limit_keeps_the_first_entries(
    #[strategy(prop::collection::vec(("[STKP]{1,2}", "[ab]{1,3}"), 0..12))] entries: Vec<(
        String,
        String,
    )>,
    #[strategy("[STKP]?")] outline: String,
    #[strategy("[ab]{0,2}")] text: String,
    #[strategy(0..6usize)] limit: usize,
) {
    let entries = entries
        .iter()
        .map(|(o, t)| (o.as_str(), t.as_str()))
        .collect::<Vec<_>>();
    let dicts = dictionaries(&[&entries]);
    let system = english();
    let filter = EntryFilter { outline, text };
    let (all, count) = filter.find(&dicts, system.keyboard(), usize::MAX);
    let (some, same_count) = filter.find(&dicts, system.keyboard(), limit);
    prop_assert_eq!(count, same_count);
    prop_assert_eq!(&some[..], &all[..limit.min(count)]);
    let matches = |(outline, output): &(&Outline, &Output)| {
        let Output::String(text) = output;
        outline.to_string().starts_with(&filter.outline) && text.starts_with(&filter.text)
    };
    let expected = dicts.stack[0].iter().filter(matches).count();
    prop_assert_eq!(count, if filter.is_blank() { 0 } else { expected });
}

/// Checks that one dictionary lists what a search of it alone finds, or all without a filter.
#[proptest]
fn one_dictionary_lists_its_own_entries(
    #[strategy(prop::collection::vec(("[STKP]{1,2}", "[ab]{1,3}"), 0..12))] entries: Vec<(
        String,
        String,
    )>,
    #[strategy("[STKP]?")] outline: String,
    #[strategy("[ab]{0,2}")] text: String,
) {
    let entries = entries
        .iter()
        .map(|(o, t)| (o.as_str(), t.as_str()))
        .collect::<Vec<_>>();
    let dicts = dictionaries(&[&[("S", "a")], &entries]);
    let system = english();
    let filter = EntryFilter { outline, text };
    let listed = filter.find_in(&dicts, 1, system.keyboard());
    prop_assert!(listed.iter().all(|entry| entry.dictionary == 1));
    if filter.is_blank() {
        prop_assert_eq!(listed.len(), dicts.stack[1].iter().count());
    } else {
        let (mut found, _) = filter.find(&dicts, system.keyboard(), usize::MAX);
        found.retain(|entry| entry.dictionary == 1);
        prop_assert_eq!(listed, found);
    }
    prop_assert_eq!(filter.find_in(&dicts, 2, system.keyboard()), []);
}
