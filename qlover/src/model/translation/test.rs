use proptest::prelude::*;
use rustc_hash::FxHashMap;
use test_strategy::proptest;

use crate::model::{
    dictionary::{Dictionaries, Outline, Output, StenoDictionary},
    keys::Stroke,
    systems::{
        StenoSystem,
        test::{affixes, english},
    },
    translation::{Diff, Macro, Translation, Translator},
};

fn dicts(entries: &[(&str, &str)]) -> Dictionaries {
    let map = entries
        .iter()
        .map(|(k, v)| {
            (
                Outline(k.split('/').map(str::to_string).collect()),
                Output::String(v.to_string()),
            )
        })
        .collect::<FxHashMap<_, _>>();
    Dictionaries {
        stack: vec![StenoDictionary::new(map)],
    }
}

/// Translates strokes in notation and renders each [`Diff`].
fn run(entries: &[(&str, &str)], strokes: &[&str]) -> Vec<String> {
    let system = english();
    let dicts = dicts(entries);
    let mut tr = Translator::new();
    strokes
        .iter()
        .map(|s| {
            let stroke = system.keyboard().parse_stroke(s).unwrap();
            tr.translate(stroke, &system, &dicts).to_string()
        })
        .collect()
}

#[test]
fn translates_a_stroke() {
    assert_eq!(run(&[("KAT", "cat")], &["KAT"]), ["cat"]);
}

#[test]
fn untranslated_stroke_is_its_notation() {
    assert_eq!(run(&[("KAT", "cat")], &["TKOG", "RR"]), ["TKOG", "R-R"]);
}

#[test]
fn longer_outline_replaces_earlier_translations() {
    let entries = [("KAT", "cat"), ("KAT/HROG", "catalog")];
    assert_eq!(
        run(&entries, &["KAT", "HROG"]),
        ["cat", "catalog (replacing cat)"]
    );
}

#[test]
fn longer_outline_replaces_an_untranslated_stroke() {
    let entries = [("KAT/HROG", "catalog")];
    assert_eq!(
        run(&entries, &["KAT", "HROG"]),
        ["KAT", "catalog (replacing KAT)"]
    );
}

#[test]
fn longest_match_stays_within_the_longest_outline() {
    let entries = [("A/-B", "ab"), ("-B/KAT", "bcat")];
    assert_eq!(
        run(&entries, &["A", "-B", "KAT"]),
        ["A", "ab (replacing A)", "KAT"]
    );
}

#[test]
fn folds_a_suffix_key() {
    let entries = [("KAT", "cat"), ("-S", "{^s}")];
    assert_eq!(run(&entries, &["KATS"]), ["cat {^s}"]);
}

#[test]
fn prefers_the_stroke_to_a_suffix() {
    let entries = [("KAT", "cat"), ("-S", "{^s}"), ("KATS", "cats")];
    assert_eq!(run(&entries, &["KATS"]), ["cats"]);
}

#[test]
fn folds_a_suffix_into_a_longer_outline() {
    let entries = [("KAT/HROG", "catalog"), ("-S", "{^s}")];
    assert_eq!(
        run(&entries, &["KAT", "HROGS"]),
        ["KAT", "catalog {^s} (replacing KAT)"]
    );
}

#[test]
fn undo_takes_back_the_last_translation() {
    let entries = [("KAT", "cat"), ("TKOG", "dog")];
    assert_eq!(
        run(&entries, &["KAT", "TKOG", "*", "*", "*"]),
        ["cat", "dog", "undo dog", "undo cat", ""]
    );
}

#[test]
fn undo_restores_replaced_translations() {
    let entries = [("KAT", "cat"), ("KAT/HROG", "catalog")];
    assert_eq!(
        run(&entries, &["KAT", "HROG", "*"]),
        ["cat", "catalog (replacing cat)", "cat (replacing catalog)"]
    );
}

#[test]
fn undo_macro_undoes() {
    let entries = [("KAT", "cat"), ("*", "=undo")];
    assert_eq!(run(&entries, &["KAT", "*"]), ["cat", "undo cat"]);
}

#[test]
fn dictionary_overrides_the_undo_stroke() {
    let entries = [("KAT", "cat"), ("*", "star")];
    assert_eq!(run(&entries, &["KAT", "*"]), ["cat", "star"]);
}

#[test]
fn keeps_only_the_undo_levels() {
    let system = english();
    let dicts = dicts(&[("KAT", "cat")]);
    let mut tr = Translator::new();
    let kat = system.keyboard().parse_stroke("KAT").unwrap();
    for _ in 0..super::UNDO_LEVELS + 10 {
        tr.translate(kat, &system, &dicts);
    }
    assert_eq!(tr.translations().len(), super::UNDO_LEVELS);
}

#[test]
fn diff_lists_what_is_replaced() {
    let system = english();
    let dicts = dicts(&[("KAT", "cat"), ("KAT/HROG", "catalog")]);
    let mut tr = Translator::new();
    let stroke = |s| system.keyboard().parse_stroke(s).unwrap();
    let first = tr.translate(stroke("KAT"), &system, &dicts);
    let Diff { undone, done } = tr.translate(stroke("HROG"), &system, &dicts);
    assert_eq!(undone, first.done);
    assert_eq!(done[0].strokes, [stroke("KAT"), stroke("HROG")]);
    assert_eq!(done[0].outline.to_string(), "KAT/HROG");
    let _: Stroke = done[0].strokes[0];
}

/// Strokes that overlap as outlines and suffixes, so that random dictionaries interact.
const ALPHABET: &[&str] = &["KAT", "HROG", "KATS", "HROGS", "-S", "-D", "TKOG", "A"];

/// Any dictionary entries over [`ALPHABET`], with outlines of up to three strokes.
fn entries() -> impl Strategy<Value = Vec<(String, String)>> {
    let outline =
        prop::collection::vec(prop::sample::select(ALPHABET), 1..=3).prop_map(|s| s.join("/"));
    prop::collection::vec((outline, "[a-z]{1,4}"), 0..=12)
}

/// Any strokes over [`ALPHABET`], with the undo stroke if `undo` is set.
fn strokes(undo: bool) -> impl Strategy<Value = Vec<&'static str>> {
    let alphabet = if undo {
        [ALPHABET, &["*"]].concat()
    } else {
        ALPHABET.to_vec()
    };
    prop::collection::vec(prop::sample::select(alphabet), 0..=30)
}

fn borrowed(entries: &[(String, String)]) -> Vec<(&str, &str)> {
    entries
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

#[proptest]
fn diffs_replay_to_the_translations(
    #[strategy(entries())] entries: Vec<(String, String)>,
    #[strategy(strokes(true))] strokes: Vec<&'static str>,
) {
    let system = english();
    let dicts = dicts(&borrowed(&entries));
    let mut tr = Translator::new();
    let mut replayed = Vec::<Translation>::new();
    for s in strokes {
        let stroke = system.keyboard().parse_stroke(s).unwrap();
        let Diff { undone, done } = tr.translate(stroke, &system, &dicts);
        let kept = replayed.len() - undone.len();
        prop_assert_eq!(&replayed[kept..], &undone[..]);
        replayed.truncate(kept);
        replayed.extend(done);
        prop_assert_eq!(&replayed[..], tr.translations());
    }
}

#[proptest]
fn translations_cover_the_strokes_in_order(
    #[strategy(entries())] entries: Vec<(String, String)>,
    #[strategy(strokes(false))] strokes: Vec<&'static str>,
) {
    let system = english();
    let dicts = dicts(&borrowed(&entries));
    let mut tr = Translator::new();
    let strokes = strokes
        .iter()
        .map(|s| system.keyboard().parse_stroke(s).unwrap())
        .collect::<Vec<_>>();
    for &stroke in &strokes {
        tr.translate(stroke, &system, &dicts);
    }
    let covered = tr
        .translations()
        .iter()
        .flat_map(|t| t.strokes.iter().copied())
        .collect::<Vec<_>>();
    prop_assert_eq!(covered, strokes);
    for t in tr.translations() {
        prop_assert!(t.output.is_some() || t.strokes.len() == 1);
        prop_assert!(t.strokes.len() <= dicts.longest_outline().max(1));
    }
}

#[proptest]
fn undo_restores_the_translations_before_a_stroke(
    #[strategy(entries())] entries: Vec<(String, String)>,
    #[strategy(strokes(false))] strokes: Vec<&'static str>,
) {
    let system = english();
    let dicts = dicts(&borrowed(&entries));
    let undo = system.undo_stroke().unwrap();
    let mut tr = Translator::new();
    for s in strokes {
        let stroke = system.keyboard().parse_stroke(s).unwrap();
        let before = tr.translations().to_vec();
        tr.translate(stroke, &system, &dicts);
        let mut undone = tr.clone();
        undone.translate(undo, &system, &dicts);
        prop_assert_eq!(undone.translations(), &before[..]);
    }
}

#[test]
fn unknown_macro_translates_to_nothing() {
    assert_eq!(run(&[("KAT", "=nope:arg")], &["KAT"]), [""]);
}

#[test]
fn prefix_outline_matches_at_the_start_of_a_word() {
    let entries = [("/S", "so"), ("S", "is")];
    assert_eq!(run(&entries, &["S", "S"]), ["so", "so"]);
}

#[proptest]
fn sustained_entries_translate_while_the_dictionary_does(
    #[strategy(prop::collection::vec(prop::sample::select(&["KAT", "-T", "-S", "TKOG"][..]), 0..=20))]
    strokes: Vec<&'static str>,
) {
    let system = english();
    let movement = StenoDictionary::from_modal_json(
        r#"{"entry": {"KAT": "enter"}, "dict": {"-T": "t", "-S": "s"}}"#,
        system.keyboard(),
    )
    .unwrap();
    let mut dicts = dicts(&[("-T", "the"), ("TKOG", "dog")]);
    dicts.stack.insert(0, movement);
    let mut tr = Translator::new();
    let mut active = false;
    for s in strokes {
        let stroke = system.keyboard().parse_stroke(s).unwrap();
        let expected = match (s, active) {
            ("KAT", _) => "enter",
            ("-T", true) => "t",
            ("-S", true) => "s",
            ("-T", false) => "the",
            ("TKOG", _) => "dog",
            _ => "-S",
        };
        active = s == "KAT" || active && s != "TKOG";
        prop_assert_eq!(tr.translate(stroke, &system, &dicts).to_string(), expected);
    }
}

#[test]
fn repeats_the_last_translations() {
    let repeat = |args: &str| {
        let text = format!("=repeat_last_translation{args}");
        let entries = [("KAT", "cat"), ("TKOG", "dog"), ("#", &*text)];
        run(&entries, &["KAT", "TKOG", "#"]).pop().unwrap()
    };
    assert_eq!(repeat(""), "dog");
    assert_eq!(repeat(":1"), "dog");
    assert_eq!(repeat(":2"), "cat dog");
    assert_eq!(repeat(":2,x"), "cat dog");
    assert_eq!(repeat(":9"), "cat dog");
    assert_eq!(repeat(":0"), "dog");
    assert_eq!(repeat(":x"), "dog");
    let nothing = [("#", "=repeat_last_translation")];
    assert_eq!(run(&nothing, &["#"]), [""]);
}

#[test]
fn old_macro_aliases_run_the_macros_of_their_names() {
    let system = english();
    let stroke = system.keyboard().parse_stroke("S").unwrap();
    let macro_of = |text: &str| {
        let output = Output::String(text.to_owned());
        format!("{:?}", Macro::of(Some(&output), stroke, &system))
    };
    for (alias, name) in [
        ("{*}", "=retro_toggle_asterisk"),
        ("{*!}", "=retro_delete_space"),
        ("{*?}", "=retro_insert_space"),
        ("{*+}", "=repeat_last_stroke"),
    ] {
        assert_eq!(macro_of(alias), macro_of(name));
    }
}

#[test]
fn translations_repeat_after_the_undo_levels_drop() {
    let system = english();
    let dicts = dicts(&[("KAT", "cat"), ("TKOG", "=repeat_last_translation:3")]);
    let mut tr = Translator::new();
    let stroke = |s| system.keyboard().parse_stroke(s).unwrap();
    for _ in 0..4 {
        tr.translate(stroke("KAT"), &system, &dicts);
    }
    tr.undo_levels = 1;
    let n_done = tr.translate(stroke("TKOG"), &system, &dicts).done.len();
    assert_eq!(n_done, 3);
    assert_eq!(tr.translations().len(), 3);
}

#[test]
fn affix_keys_wrap_new_entries_and_spelled_strokes() {
    let system = affixes();
    let banks = include_str!("../../../testdata/plugins/test/affixes/syllables.banks");
    let words = include_str!("../../../testdata/plugins/test/affixes/words.json");
    let mut stack = vec![
        StenoDictionary::from_plover_json(words, system.keyboard()).unwrap(),
        StenoDictionary::from_banks_json(banks, system.keyboard()).unwrap(),
    ];
    let word = |text: &str| Output::String(text.to_owned());
    stack[0].insert(Outline(vec!["TEN".to_owned()]), word("ten"));
    let dicts = Dictionaries { stack };
    let mut tr = Translator::new();
    let mut translate = |s: &str| {
        let stroke = system.keyboard().parse_stroke(s).unwrap();
        tr.translate(stroke, &system, &dicts)
    };
    for (steno, text) in [
        ("TEN", "{}ten"),
        ("TANT", "{}tent"),
        ("KTAEN", "{}don"),
        ("~KTAEN", "{}{-|}don"),
        ("+TANTg", "{^}tent{^ing}"),
        ("~+KTAENgz", "{^}{-|}don{^ings}"),
    ] {
        let done = translate(steno).done;
        assert_eq!(done[0].output, Some(word(text)), "{steno}");
        assert_eq!(translate("-ML").undone, done);
    }
}
