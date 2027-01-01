use proptest::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use test_strategy::proptest;

use crate::model::{
    dictionary::{
        Builtin, Dictionaries, OrderedEntries, Outline, Output, PLOVER_ENGLISH_DIGITS,
        StenoDictionary, edit_plover_json, escape, unescape,
    },
    keys::{Stroke, parse_keyboard_layout},
    systems::{StenoSystem, test::english},
};

fn stroke_strategy() -> impl Strategy<Value = String> {
    prop::string::string_regex("[A-Z]+").unwrap()
}

/// Any outline, whose strokes need not be of a layout.
fn outlines() -> impl Strategy<Value = Outline> {
    prop::collection::vec(stroke_strategy(), 1..=4).prop_map(Outline)
}

/// Any output that is not empty.
fn outputs() -> impl Strategy<Value = Output> {
    ".+".prop_map(Output::String)
}

#[proptest]
fn outline_serde_roundtrip(#[strategy(outlines())] outline: Outline) {
    let json = serde_json::to_string(&outline).unwrap();
    let roundtripped: Outline = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtripped, outline);
}

#[proptest]
fn outline_display_joins_with_slash(#[strategy(outlines())] outline: Outline) {
    let expected = outline.0.join("/");
    assert_eq!(format!("{}", outline), expected);
}

#[proptest]
fn dictionary_get_returns_inserted(
    #[strategy(prop::collection::vec((outlines(), outputs()), 1..=20))] entries: Vec<(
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
        outlines(),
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
            .filter(|o| dicts.get(o).as_deref() == Some(&output))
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
    #[strategy(prop::collection::vec((outlines(), outputs()), 1..=20))] entries: Vec<(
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
    let system = english();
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
    let system = english();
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
    let system = english();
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
    let system = english();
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
    (1u64..1 << 23).prop_map(|bits| {
        let system = english();
        system
            .keyboard()
            .canoncial_from_stroke(Stroke::from_bits(bits))
    })
}

#[proptest]
fn from_plover_json_finds_entries_by_canonical_outline(
    #[strategy(prop::collection::vec((prop::collection::vec(canonical_stroke(), 1..=3), ".*"), 1..=20))]
    entries: Vec<(Vec<String>, String)>,
) {
    let system = english();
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
    let system = english();
    let json = "{\"KAT\": \"cat\"}";
    let text = "d\"o\\g\n\t\u{e9}\u{3042}\u{1}\u{2028}".to_owned();
    let changes = [(outline("TKOG"), Some(Output::String(text)))];
    let (added, _) = edit_plover_json(json, &changes, system.keyboard()).unwrap();
    assert_eq!(
        added,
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
    let system = english();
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
    let changes = [(new.clone(), Some(output.clone()))];
    let (added, _) = edit_plover_json(&json, &changes, layout).unwrap();
    let mut expected = StenoDictionary::from_plover_json(&json, layout).unwrap();
    expected.insert(new, output);
    let read = StenoDictionary::from_plover_json(&added, layout).unwrap();
    assert_same(&read, &expected)?;
    let OrderedEntries(written) = serde_json::from_str(&added).unwrap();
    prop_assert_eq!(written.len(), read.entries.len());
}

#[test]
fn numbers_dictionary_finds_the_number_key_anywhere() {
    let layout = parse_keyboard_layout("S- T- K- # -F", None)
        .unwrap()
        .unwrap();
    let dict = StenoDictionary::numbers(&layout, &PLOVER_ENGLISH_DIGITS);
    for (steno, digits) in [("S#", "1"), ("ST#", "12"), ("#-F", "6"), ("ST#-F", "126")] {
        assert_eq!(
            dict.get(&outline(steno)),
            Some(&Output::String(digits.to_string())),
            "{steno}"
        );
    }
    assert_eq!(dict.entries.len(), 7);
}

#[test]
fn json_other_than_an_object_is_an_error_naming_the_format() {
    let system = english();
    let error = StenoDictionary::from_plover_json("[1, 2]", system.keyboard()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("expected a map from outlines to outputs"),
        "{error}"
    );
}

#[proptest]
fn length_counts_the_outlines(
    #[strategy(prop::collection::vec((outlines(), outputs()), 0..=8))] entries: Vec<(
        Outline,
        Output,
    )>,
) {
    let mut dict = StenoDictionary::new(FxHashMap::default());
    let mut outlines = FxHashSet::default();
    prop_assert!(dict.is_empty());
    for (outline, output) in entries {
        outlines.insert(outline.clone());
        dict.insert(outline, output);
        prop_assert_eq!(dict.len(), outlines.len());
        prop_assert!(!dict.is_empty());
    }
}

#[test]
fn builtin_dictionaries_are_found_by_name() {
    for builtin in Builtin::ALL {
        assert_eq!(Builtin::from_name(builtin.name()), Some(builtin));
    }
    let system = english();
    assert!(Builtin::Empty.load(system.keyboard()).is_empty());
    assert!(Builtin::Numbers.load(system.keyboard()).longest_outline() > 0);
}

#[test]
fn banks_spell_strokes_of_their_keys() {
    let system = english();
    let read = |json: &str| StenoDictionary::from_banks_json(json, system.keyboard());
    let dict = read(
        r#"[{"keys": "T- K-", "outputs": {"TK": "d"}}, {"keys": "-P -T", "outputs": {"-P": "p"}}]"#,
    )
    .unwrap();
    let spelled = |outline: &[&str]| {
        let outline = Outline(outline.iter().map(ToString::to_string).collect());
        let Output::String(text) = dict.translate(&outline)?.into_owned();
        Some(text)
    };
    assert_eq!(spelled(&["TK-P"]).as_deref(), Some("dp"));
    assert_eq!(spelled(&["T-PT"]).as_deref(), Some("TPT"));
    assert_eq!(spelled(&["TKA"]), None);
    assert_eq!(spelled(&["TK", "TK"]), None);
    assert_eq!(dict.longest_outline(), 1);
    assert_eq!(dict.retain(|_| true).longest_outline(), 0);

    let other = read(r#"[{"keys": "&-", "outputs": {"&": "and"}}]"#).unwrap();
    assert_eq!(other.longest_outline(), 0);
    for invalid in [
        r#"[{"keys": "T- K-", "outputs": {"-P": "p"}}]"#,
        r#"[{"keys": "TK", "outputs": {}}]"#,
        "{}",
    ] {
        assert!(read(invalid).is_err(), "{invalid}");
    }
}

/// Reads a `.modal` dictionary of English outlines.
fn modal(json: &str) -> Result<StenoDictionary, serde_json::Error> {
    StenoDictionary::from_modal_json(json, english().keyboard())
}

#[test]
fn modal_dictionaries_with_other_options_are_errors() {
    let default = r#"{"exclude_entry": false, "exit_on_mismatch": true, "exit_on_match": false,
        "ignore_folding": true, "entry": {"KAT": "cat"}, "dict": {"-T": "t"}}"#;
    assert_eq!(modal(default).unwrap().len(), 1);
    for (from, to) in [
        ("\"exclude_entry\": false", "\"exclude_entry\": true"),
        ("\"exit_on_mismatch\": true", "\"exit_on_mismatch\": false"),
        ("\"exit_on_match\": false", "\"exit_on_match\": true"),
        ("\"ignore_folding\": true", "\"ignore_folding\": false"),
        ("\"-T\"", "\"-T/-T\""),
        ("\"entry\"", "\"exit\""),
    ] {
        assert!(default.contains(from));
        assert!(modal(&default.replace(from, to)).is_err(), "{to}");
    }
}

#[test]
fn earlier_dictionaries_win_over_sustained_entries() {
    let movement = modal(r#"{"entry": {"KAT": "cat"}, "dict": {"-T": "t"}}"#).unwrap();
    let outline = |s: &str| Outline(vec![s.to_owned()]);
    let output = |s: &str| Output::String(s.to_owned());
    let word = StenoDictionary::new([(outline("-T"), output("the"))].into_iter().collect());
    let lookup = |stack: Vec<StenoDictionary>| {
        Dictionaries { stack }
            .get_sustained(&outline("-T"), &outline("KAT"), &output("cat"))
            .cloned()
    };
    assert_eq!(
        lookup(vec![movement.clone(), word.clone()]),
        Some(output("t"))
    );
    assert_eq!(lookup(vec![word.clone(), movement.clone()]), None);
    let mut disabled = word;
    disabled.enabled = false;
    assert_eq!(lookup(vec![disabled, movement.clone()]), Some(output("t")));
    assert_eq!(lookup(vec![movement.retain(|o| *o != output("t"))]), None);
}

#[proptest]
fn removed_entries_leave_no_trace(
    #[strategy(prop::collection::vec((prop::collection::vec("[ST]", 1..=3), "[aA]{1,2}"), 0..=8))]
    entries: Vec<(Vec<String>, String)>,
    #[strategy(prop::collection::vec(prop::collection::vec("[ST]", 1..=3), 0..=8))] removed: Vec<
        Vec<String>,
    >,
) {
    let mut map = entries
        .into_iter()
        .map(|(o, v)| (Outline(o), Output::String(v)))
        .collect::<FxHashMap<_, _>>();
    let mut dict = StenoDictionary::new(map.clone());
    for outline in removed.into_iter().map(Outline) {
        prop_assert_eq!(dict.remove(&outline), map.remove(&outline));
        assert_same(&dict, &StenoDictionary::new(map.clone()))?;
    }
}

/// Checks that changes of a file match those of the dictionary read from it, and that undoing them
/// brings back what it had.
#[proptest]
fn changes_of_a_file_can_be_undone(
    #[strategy(prop::collection::btree_map(prop::collection::vec(canonical_stroke(), 1..=2), "[ab]{1,2}", 0..=6))]
    entries: std::collections::BTreeMap<Vec<String>, String>,
    #[strategy(prop::collection::btree_map(prop::collection::vec(canonical_stroke(), 1..=2), prop::option::of("[ab]{1,2}"), 0..=3))]
    new: std::collections::BTreeMap<Vec<String>, Option<String>>,
    #[strategy(prop::option::of("[cd]"))] replacement: Option<String>,
) {
    let system = english();
    let layout = system.keyboard();
    let mut changes = new;
    if let Some(first) = entries.keys().next() {
        changes.insert(first.clone(), replacement);
    }
    let changes = changes
        .into_iter()
        .map(|(o, v)| (Outline(o), v.map(Output::String)))
        .collect::<Vec<_>>();
    let json = entries
        .into_iter()
        .map(|(o, v)| (o.join("/"), v.into()))
        .collect::<serde_json::Map<_, _>>();
    let json = serde_json::Value::Object(json).to_string();
    let before = StenoDictionary::from_plover_json(&json, layout).unwrap();
    let mut expected = before.clone();
    for (outline, output) in &changes {
        match output {
            Some(output) => expected.insert(outline.clone(), output.clone()),
            None => {
                expected.remove(outline);
            }
        }
    }
    let (edited, undo) = edit_plover_json(&json, &changes, layout).unwrap();
    assert_same(
        &StenoDictionary::from_plover_json(&edited, layout).unwrap(),
        &expected,
    )?;
    let (undone, _) = edit_plover_json(&edited, &undo, layout).unwrap();
    assert_same(
        &StenoDictionary::from_plover_json(&undone, layout).unwrap(),
        &before,
    )?;
}

#[proptest]
fn escaped_text_is_one_line_and_reads_back(#[strategy("[nrt\\\\\n\r\t ]{0,8}")] text: String) {
    // As in Plover, more backslashes before a letter are ambiguous.
    prop_assume!(!text.contains("\\\\"));
    prop_assume!(!text.contains("\\\n") && !text.contains("\\\r") && !text.contains("\\\t"));
    let escaped = escape(&text);
    prop_assert!(!escaped.contains(['\n', '\r', '\t']));
    prop_assert_eq!(unescape(&escaped), text);
}

/// Checks that the entries whose outlines do not fit the keys are counted in each format.
#[test]
fn entries_that_do_not_fit_are_counted() {
    let system = english();
    let layout = system.keyboard();
    let counts = |dict: StenoDictionary| {
        let skipped = dict.skipped()?.clone();
        Some((skipped.count, skipped.total, skipped.example))
    };
    let json = |text| counts(StenoDictionary::from_plover_json(text, layout).unwrap());
    assert_eq!(json(r#"{"KAT": "cat"}"#), None);
    let expected = Some((1, 2, "Q".to_owned()));
    assert_eq!(json(r#"{"KAT": "cat", "Q": "x"}"#), expected);

    let modal = |text| counts(modal(text).unwrap());
    assert_eq!(
        modal(r#"{"entry": {"KAT": "cat"}, "dict": {"-T": "t"}}"#),
        None
    );
    let in_dict = r#"{"entry": {"KAT": "cat"}, "dict": {"Q": "t"}}"#;
    assert_eq!(modal(in_dict), expected);
    let in_both = r#"{"entry": {"Q": "x", "KAT": "cat"}, "dict": {"X": "t"}}"#;
    assert_eq!(modal(in_both), Some((2, 3, "Q".to_owned())));

    let banks = |text| counts(StenoDictionary::from_banks_json(text, layout).unwrap());
    assert_eq!(banks(r#"[{"keys": "T-", "outputs": {"T": "t"}}]"#), None);
    let other = r#"[{"keys": "T-", "outputs": {"T": "t"}}, {"keys": "Q-", "outputs": {"Q": "q"}}]"#;
    assert_eq!(banks(other), Some((2, 2, "Q-".to_owned())));
}

#[test]
fn entries_that_do_actions_not_there_are_not_typable() {
    let entries = [("A", "a{@on}"), ("B", "b"), ("C", "{@off}"), ("D", "é")];
    let dict = StenoDictionary::new(
        entries
            .into_iter()
            .map(|(steno, text)| (outline(steno), Output::String(text.to_owned())))
            .collect(),
    );
    let count = |has_key: fn(char) -> bool, has_action: fn(&str) -> bool| {
        dict.untypable(has_key, has_action)
            .map(|u| (u.count, u.example))
    };
    assert_eq!(count(|_| true, |_| true), None);
    assert_eq!(
        count(|_| true, |name| name == "on"),
        Some((1, "{@off}".to_owned()))
    );
    assert_eq!(
        count(|c| c.is_ascii(), |_| false),
        Some((3, "a{@on}".to_owned()))
    );
}
