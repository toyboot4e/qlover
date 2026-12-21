use proptest::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use test_strategy::proptest;

use crate::model::{
    dictionary::{
        Dictionaries, OrderedEntries, Outline, Output, PLOVER_ENGLISH_DIGITS, StenoDictionary,
        add_to_plover_json,
    },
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

/// Outputs that several outlines share.
const SHARED_OUTPUTS: &[&str] = &["a", "b", "c", "d"];

/// Any dictionary whose outputs are among [`SHARED_OUTPUTS`].
fn shared_output_dictionary() -> impl Strategy<Value = FxHashMap<Outline, Output>> {
    prop::collection::hash_map(
        any::<Outline>(),
        prop::sample::select(SHARED_OUTPUTS).prop_map(|s| Output::String(s.to_string())),
        0..=12,
    )
    .prop_map(|m| m.into_iter().collect())
}

#[proptest]
fn rev_get_finds_every_outline_of_an_output(
    #[strategy(shared_output_dictionary())] map: FxHashMap<Outline, Output>,
) {
    let dict = StenoDictionary::new(map.clone());
    for output in SHARED_OUTPUTS.iter().map(|s| Output::String(s.to_string())) {
        let mut expected = map
            .iter()
            .filter(|(_, o)| **o == output)
            .map(|(outline, _)| outline.clone())
            .collect::<Vec<_>>();
        expected.sort();
        let mut found = dict.rev_get(&output).cloned();
        if let Some(found) = &mut found {
            found.sort();
        }
        prop_assert_eq!(found, (!expected.is_empty()).then_some(expected));
    }
}

#[proptest]
fn reverse_lookup_finds_the_outlines_that_translate_to_the_output(
    #[strategy(prop::collection::vec(shared_output_dictionary(), 0..=3))] maps: Vec<
        FxHashMap<Outline, Output>,
    >,
) {
    let outlines = maps
        .iter()
        .flat_map(|m| m.keys().cloned())
        .collect::<Vec<_>>();
    let dicts = Dictionaries {
        stack: maps.into_iter().map(StenoDictionary::new).collect(),
    };
    for output in SHARED_OUTPUTS.iter().map(|s| Output::String(s.to_string())) {
        let expected = outlines
            .iter()
            .filter(|o| dicts.get(o) == Some(&output))
            .collect::<FxHashSet<_>>();
        prop_assert_eq!(dicts.reverse_lookup(&output), expected);
        let Output::String(text) = &output;
        let lowercase = text.to_lowercase();
        for found in dicts.case_reverse_lookup(&lowercase) {
            let Output::String(found) = found;
            prop_assert_eq!(found.to_lowercase(), lowercase.clone());
        }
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

/// Any non-empty set of the digit keys, as bits over [`PLOVER_ENGLISH_DIGITS`], often one key
/// or all of them.
fn digit_subset() -> impl Strategy<Value = usize> {
    let all = (1usize << PLOVER_ENGLISH_DIGITS.digits.len()) - 1;
    prop_oneof![Just(1), Just(all), 1..=all]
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

/// Asserts that two dictionaries have the same entries and indices.
fn assert_same(a: &StenoDictionary, b: &StenoDictionary) -> Result<(), TestCaseError> {
    let sorted = |rev: &FxHashMap<Output, Vec<Outline>>| {
        rev.iter()
            .map(|(k, v)| {
                let mut v = v.clone();
                v.sort();
                (k.clone(), v)
            })
            .collect::<FxHashMap<_, _>>()
    };
    let sorted_case = |rev: &FxHashMap<String, Vec<Output>>| {
        rev.iter()
            .map(|(k, v)| {
                let mut v = v.clone();
                v.sort();
                (k.clone(), v)
            })
            .collect::<FxHashMap<_, _>>()
    };
    prop_assert_eq!(&a.entries, &b.entries);
    prop_assert_eq!(sorted(&a.rev), sorted(&b.rev));
    prop_assert_eq!(sorted_case(&a.case_rev), sorted_case(&b.case_rev));
    prop_assert_eq!(a.longest_outline, b.longest_outline);
    Ok(())
}

/// Outputs that differ only in case, so that inserts replace and share lowercase forms.
const CASED_OUTPUTS: &[&str] = &["cat", "Cat", "CAT", "dog"];

#[proptest]
fn insert_keeps_the_indices_of_a_new_dictionary(
    #[strategy(prop::collection::vec(
        (prop::sample::select(&["KAT", "TKOG", "KA/-T"][..]), prop::sample::select(CASED_OUTPUTS)),
        0..12,
    ))]
    inserts: Vec<(&'static str, &'static str)>,
) {
    let mut inserted = StenoDictionary::new(FxHashMap::default());
    let mut map = FxHashMap::default();
    for (o, v) in inserts {
        inserted.insert(outline(o), Output::String(v.to_owned()));
        map.insert(outline(o), Output::String(v.to_owned()));
    }
    assert_same(&inserted, &StenoDictionary::new(map))?;
}

#[test]
fn plover_json_is_written_as_plover_saves_it() {
    let system = EnglishStenoSystem::new();
    let json = "{\"KAT\": \"cat\"}";
    let text = "d\"o\\g\n\t\u{e9}\u{3042}\u{1}\u{2028}".to_owned();
    let added = add_to_plover_json(
        json,
        &outline("TKOG"),
        &Output::String(text),
        system.keyboard(),
    );
    assert_eq!(
        added.unwrap(),
        "{\n\"KAT\": \"cat\",\n\"TKOG\": \"d\\\"o\\\\g\\n\\t\u{e9}\u{3042}\\u0001\u{2028}\"\n}\n"
    );
}

#[proptest]
fn added_entry_reads_back_as_an_insert(
    #[strategy(prop::collection::vec((prop::collection::vec(canonical_stroke(), 1..=2), ".*"), 0..=8))]
    entries: Vec<(Vec<String>, String)>,
    #[strategy(prop::collection::vec(canonical_stroke(), 1..=2))] strokes: Vec<String>,
    text: String,
    #[strategy(any::<prop::sample::Index>())] reuse: prop::sample::Index,
) {
    let system = EnglishStenoSystem::new();
    let layout = system.keyboard();
    let mut pairs = entries
        .iter()
        .map(|(s, v)| (s.join("/"), v.clone()))
        .collect::<Vec<_>>();
    let new = if pairs.is_empty() {
        Outline(strokes)
    } else {
        Outline(
            pairs[reuse.index(pairs.len())]
                .0
                .split('/')
                .map(str::to_owned)
                .collect(),
        )
    };
    let json = serde_json::to_string(
        &pairs
            .drain(..)
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .unwrap();
    let output = Output::String(text);
    let added = add_to_plover_json(&json, &new, &output, layout).unwrap();
    let mut expected = StenoDictionary::from_plover_json(&json, layout).unwrap();
    expected.insert(new, output);
    let read = StenoDictionary::from_plover_json(&added, layout).unwrap();
    assert_same(&read, &expected)?;
    let OrderedEntries(written) = serde_json::from_str(&added).unwrap();
    prop_assert_eq!(written.len(), read.entries.len());
}
