use proptest::prelude::*;
use rustc_hash::FxHashMap;
use test_strategy::proptest;

use crate::model::{
    dictionary::{Dictionaries, Outline, Output, StenoDictionary},
    keys::Stroke,
    systems::{StenoSystem, en::EnglishStenoSystem},
    translation::{Diff, Translation, Translator},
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
    let system = EnglishStenoSystem::new();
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
    let system = EnglishStenoSystem::new();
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
    let system = EnglishStenoSystem::new();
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
    let system = EnglishStenoSystem::new();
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
    let system = EnglishStenoSystem::new();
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
    let system = EnglishStenoSystem::new();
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
