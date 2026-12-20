use proptest::prelude::*;
use rustc_hash::FxHashMap;
use test_strategy::proptest;

use crate::model::{
    dictionary::{Outline, Output, PLOVER_ENGLISH_DIGITS, StenoDictionary},
    keys::Stroke,
    systems::{StenoSystem, en::EnglishStenoSystem},
};

fn stroke_strategy() -> impl Strategy<Value = String> {
    prop::string::string_regex("[A-Z]+").unwrap()
}

impl Arbitrary for Outline {
    type Parameters = ();
    type Strategy = BoxedStrategy<Self>;

    fn arbitrary_with(_: Self::Parameters) -> Self::Strategy {
        prop::collection::vec(stroke_strategy(), 1..=4)
            .prop_map(Outline)
            .boxed()
    }
}

impl Arbitrary for Output {
    type Parameters = ();
    type Strategy = BoxedStrategy<Self>;

    fn arbitrary_with(_: Self::Parameters) -> Self::Strategy {
        ".+".prop_map(Output::String).boxed()
    }
}

#[proptest]
fn outline_serde_roundtrip(outline: Outline) {
    let json = serde_json::to_string(&outline).unwrap();
    let roundtripped: Outline = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtripped, outline);
}

#[proptest]
fn outline_display_joins_with_slash(outline: Outline) {
    let expected = outline.0.join("/");
    assert_eq!(format!("{}", outline), expected);
}

#[proptest]
fn dictionary_get_returns_inserted(
    #[strategy(prop::collection::vec(any::<(Outline, Output)>(), 1..=20))] entries: Vec<(
        Outline,
        Output,
    )>,
) {
    let map: FxHashMap<Outline, Output> = entries.iter().cloned().collect();
    let dict = StenoDictionary::new(map.clone());
    for (outline, output) in &map {
        assert_eq!(dict.get(outline), Some(output));
    }
}

#[proptest]
fn dictionary_serde_roundtrip(
    #[strategy(prop::collection::vec(any::<(Outline, Output)>(), 1..=20))] entries: Vec<(
        Outline,
        Output,
    )>,
) {
    let map: FxHashMap<Outline, Output> = entries.into_iter().collect();
    let dict = StenoDictionary::new(map);
    let json = serde_json::to_string(&dict).unwrap();
    let roundtripped: StenoDictionary = serde_json::from_str(&json).unwrap();
    let json2 = serde_json::to_string(&roundtripped).unwrap();
    let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
    let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
    assert_eq!(v1, v2);
}

#[test]
fn from_plover_json_normalizes_outlines() {
    let system = EnglishStenoSystem::new();
    let json = r#"{"RR": "a", "12K": "b", "1-/-9": "c", "KAT/HROG": "d", "XYZ": "e"}"#;
    let dict = StenoDictionary::from_plover_json(json, system.keyboard()).unwrap();
    let get = |s: &str| dict.get(&outline(s)).cloned();
    assert_eq!(get("R-R"), Some(Output::String("a".to_string())));
    assert_eq!(get("#STK"), Some(Output::String("b".to_string())));
    assert_eq!(get("#S/#-T"), Some(Output::String("c".to_string())));
    assert_eq!(dict.longest_outline(), 2);
    assert_eq!(dict.get(&outline("XYZ")), None);
}

#[test]
fn from_plover_json_keeps_the_last_of_duplicates() {
    let system = EnglishStenoSystem::new();
    let json = r#"{"R-R": "first", "RR": "second"}"#;
    let dict = StenoDictionary::from_plover_json(json, system.keyboard()).unwrap();
    assert_eq!(
        dict.get(&outline("R-R")),
        Some(&Output::String("second".to_string()))
    );
}

fn outline(s: &str) -> Outline {
    Outline(s.split('/').map(str::to_string).collect())
}

/// Any non-empty set of the digit keys, as bits over [`PLOVER_ENGLISH_DIGITS`].
fn digit_subset() -> impl Strategy<Value = usize> {
    1usize..1 << PLOVER_ENGLISH_DIGITS.digits.len()
}

#[proptest]
fn numbers_dictionary_writes_the_digits_of_the_keys(#[strategy(digit_subset())] subset: usize) {
    let system = EnglishStenoSystem::new();
    let layout = system.keyboard();
    let dict = StenoDictionary::numbers(layout, &PLOVER_ENGLISH_DIGITS);
    let keys = PLOVER_ENGLISH_DIGITS
        .digits
        .iter()
        .enumerate()
        .filter(|(bit, _)| subset & (1 << bit) != 0)
        .map(|(_, &(_, key))| key)
        .chain([PLOVER_ENGLISH_DIGITS.number_key])
        .collect::<Vec<_>>();
    let notation = layout.canoncial_from_keys(&keys).unwrap();

    let Some(Output::String(digits)) = dict.get(&outline(&notation)).cloned() else {
        panic!("no entry for {notation}");
    };
    let read_back = layout
        .parse_stroke_with_digits(&digits, Some(&PLOVER_ENGLISH_DIGITS))
        .map(|s| layout.canoncial_from_stroke(s));
    prop_assert_eq!(read_back, Some(notation));
}

#[proptest]
fn numbers_dictionary_needs_the_number_key(#[strategy(digit_subset())] subset: usize) {
    let system = EnglishStenoSystem::new();
    let layout = system.keyboard();
    let dict = StenoDictionary::numbers(layout, &PLOVER_ENGLISH_DIGITS);
    let keys = PLOVER_ENGLISH_DIGITS
        .digits
        .iter()
        .enumerate()
        .filter(|(bit, _)| subset & (1 << bit) != 0)
        .map(|(_, &(_, key))| key)
        .collect::<Vec<_>>();
    let notation = layout.canoncial_from_keys(&keys).unwrap();
    prop_assert_eq!(dict.get(&outline(&notation)), None);
}

/// Any stroke of the English keys in canonical notation.
fn canonical_stroke() -> impl Strategy<Value = String> {
    (1usize..1 << 23).prop_map(|mask| {
        let system = EnglishStenoSystem::new();
        system.keyboard().canoncial_from_stroke(Stroke::new(mask))
    })
}

#[proptest]
fn from_plover_json_finds_entries_by_canonical_outline(
    #[strategy(prop::collection::vec((prop::collection::vec(canonical_stroke(), 1..=3), ".*"), 1..=20))]
    entries: Vec<(Vec<String>, String)>,
) {
    let system = EnglishStenoSystem::new();
    let json = serde_json::to_string(
        &entries
            .iter()
            .map(|(strokes, output)| (strokes.join("/"), output.clone()))
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .unwrap();
    let dict = StenoDictionary::from_plover_json(&json, system.keyboard()).unwrap();
    let last = entries
        .iter()
        .map(|(strokes, output)| (strokes.join("/"), output))
        .collect::<std::collections::BTreeMap<_, _>>();
    for (outline_text, output) in last {
        prop_assert_eq!(
            dict.get(&outline(&outline_text)),
            Some(&Output::String(output.clone()))
        );
    }
}
