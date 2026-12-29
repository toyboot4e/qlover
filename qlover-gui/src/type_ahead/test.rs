use proptest::prelude::*;
use test_strategy::proptest;

use super::{PAUSE, TypeAhead};

/// Lists whose items often share letters.
fn items() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec("[abAB]{1,3}([ :.][abAB]{1,3})?", 1..8)
}

/// Checks that typing the start of an item letter by letter finds one that starts so.
#[proptest]
fn the_start_of_an_item_finds_one(
    #[strategy(items())] items: Vec<String>,
    index: prop::sample::Index,
    length: prop::sample::Index,
    current: Option<prop::sample::Index>,
) {
    let item = index.get(&items);
    let typed = &item[..=length.index(item.len())];
    let mut current = current.map(|i| i.index(items.len()));
    let mut search = TypeAhead::default();
    for c in typed.chars() {
        current = search.find(&items, current, &c.to_string(), 0.0);
    }
    let found = items[current.unwrap()].to_lowercase();
    prop_assert!(found.starts_with(&typed.to_lowercase()));
}

/// Checks that a letter typed again goes through every item that starts with it, in order.
#[proptest]
fn a_repeated_letter_goes_through_its_items(
    #[strategy(prop::collection::vec("[ab][xy]", 1..8))] items: Vec<String>,
    #[strategy(0.0..3.0f64)] pause: f64,
) {
    let expected = (0..items.len()).filter(|&i| items[i].starts_with('a'));
    let expected = expected.collect::<Vec<_>>();
    prop_assume!(!expected.is_empty());
    let mut search = TypeAhead::default();
    let mut current = None;
    for (step, &i) in expected.iter().cycle().take(2 * items.len()).enumerate() {
        current = search.find(&items, current, "a", pause * step as f64);
        prop_assert_eq!(current, Some(i));
    }
}

#[test]
fn a_word_is_found_only_if_no_item_starts_so() {
    let find = |items: &[&str], typed| {
        let items = items.iter().map(|&i| i.to_owned()).collect::<Vec<_>>();
        TypeAhead::default().find(&items, None, typed, 0.0)
    };
    assert_eq!(find(&["steno machine", "Mejiro 31"], "m"), Some(1));
    assert_eq!(find(&["Uni v4", "steno machine"], "m"), Some(1));
    assert_eq!(find(&["system:main.json", "builtin:numbers"], "n"), Some(1));
    assert_eq!(find(&["steno machine"], "a"), None);
    assert_eq!(find(&["steno machine"], " "), None);
}

#[test]
fn a_pause_starts_a_new_search() {
    let items = ["steno machine", "Uni v4", "Mejiro 31"].map(str::to_owned);
    let mut search = TypeAhead::default();
    assert_eq!(search.find(&items, None, "s", 0.0), Some(0));
    assert_eq!(search.find(&items, Some(0), "u", PAUSE), None);
    assert_eq!(search.find(&items, Some(0), "u", 2.5 * PAUSE), Some(1));
}
