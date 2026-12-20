use proptest::prelude::*;
use rustc_hash::FxHashMap;
use test_strategy::proptest;

use crate::{
    Engine,
    input::chord::ChordMode,
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        formatting::{Formatter, OutputCommand, atoms},
        systems::en::EnglishStenoSystem,
    },
};

/// Strokes that overlap as outlines and suffixes, so that random dictionaries interact.
const ALPHABET: &[&str] = &["KAT", "HROG", "KATS", "-S", "-D", "TKOG", "A", "PH"];

/// Dictionary text with every kind of meta.
const TEXTS: &[&str] = &[
    "cat",
    "dog",
    "foo bar",
    "{^ing}",
    "{^s}",
    "{^}",
    "{-|}",
    "{>}",
    "{<}",
    "{*-|}",
    "{*<}",
    "{*>}",
    "{.}",
    "{,}",
    "{?}",
    "{:}",
    "{&a}",
    "{&1}",
    "{~|'}",
    "{^~|'^}",
    "{^-^}",
    "{MODE:caps}",
    "{MODE:title}",
    "{MODE:lower}",
    "{MODE:snake}",
    "{MODE:camel}",
    "{MODE:reset}",
    "{MODE:set_space:-}",
    "{*($c)}",
    "{$}",
    "123",
    "{#control(c)}",
    "{PLOVER:toggle}",
    "\\{x\\}",
    "{^ ^}",
    "{ ^}",
    "{foo}",
    "{:retro_currency:$c}",
    "1,000",
    "3.5",
    "x{^}y",
    "a}b{c",
    "=undo",
    "",
];

/// Any dictionary entries over [`ALPHABET`] and [`TEXTS`].
fn entries() -> impl Strategy<Value = Vec<(String, String)>> {
    let outline =
        prop::collection::vec(prop::sample::select(ALPHABET), 1..=3).prop_map(|s| s.join("/"));
    let text = prop::collection::vec(prop::sample::select(TEXTS), 1..=3).prop_map(|t| t.concat());
    prop::collection::vec((outline, text), 0..=12)
}

/// Any strokes over [`ALPHABET`] and the undo stroke.
fn strokes() -> impl Strategy<Value = Vec<&'static str>> {
    prop::collection::vec(prop::sample::select([ALPHABET, &["*"]].concat()), 0..=30)
}

/// Creates an [`Engine`] with one dictionary.
fn engine(entries: &[(&str, &str)]) -> Engine {
    let map = entries
        .iter()
        .map(|(k, v)| {
            (
                Outline(k.split('/').map(str::to_string).collect()),
                Output::String(v.to_string()),
            )
        })
        .collect::<FxHashMap<_, _>>();
    let mut engine = Engine::new(Box::new(EnglishStenoSystem::new()), ChordMode::FirstUp);
    engine.dicts = Dictionaries {
        stack: vec![StenoDictionary::new(map)],
    };
    engine
}

/// Applies [`OutputCommand`]s to text, checking that backspaces stay within it.
fn apply(text: &mut String, commands: &[OutputCommand]) {
    for command in commands {
        match command {
            OutputCommand::Backspace(n) => {
                let len = text.chars().count();
                assert!(*n <= len, "{n} backspaces after {text:?}");
                *text = text.chars().take(len - n).collect();
            }
            OutputCommand::Text(s) => text.push_str(s),
            OutputCommand::KeyCombo(_) | OutputCommand::Command(_) => {}
        }
    }
}

/// Translates strokes in notation and returns the text that the output makes.
fn type_strokes(engine: &mut Engine, strokes: &[&str]) -> String {
    let mut text = String::new();
    for s in strokes {
        let stroke = engine.system.keyboard().parse_stroke(s).unwrap();
        let (_, output) = engine.translate(stroke);
        apply(&mut text, &output);
    }
    text
}

fn borrowed(entries: &[(String, String)]) -> Vec<(&str, &str)> {
    entries
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

#[proptest]
fn incremental_output_matches_formatting_at_once(
    #[strategy(entries())] entries: Vec<(String, String)>,
    #[strategy(strokes())] strokes: Vec<&'static str>,
) {
    let mut engine = engine(&borrowed(&entries));
    let typed = type_strokes(&mut engine, &strokes);

    let mut translations = engine.translator.translations().to_vec();
    let commands = Formatter::new().format(&[], &mut translations, &[]);
    let mut at_once = String::new();
    apply(&mut at_once, &commands);
    prop_assert_eq!(typed, at_once);
}

#[proptest]
fn undoing_every_stroke_erases_the_text(
    #[strategy(entries())] entries: Vec<(String, String)>,
    #[strategy(prop::collection::vec(prop::sample::select(ALPHABET), 0..=20))] strokes: Vec<
        &'static str,
    >,
) {
    let entries = borrowed(&entries)
        .into_iter()
        .filter(|(_, v)| !v.contains("=undo"))
        .collect::<Vec<_>>();
    let mut engine = engine(&entries);
    let undos = vec!["*"; strokes.len()];
    let text = type_strokes(&mut engine, &[strokes, undos].concat());
    prop_assert_eq!(text, "");
}

#[proptest]
fn atoms_keep_every_brace_free_character(#[strategy("[a-c{}\\\\ ]{0,12}")] text: String) {
    let joined = atoms(&text).concat();
    let strip = |s: &str| {
        s.chars()
            .filter(|c| !"{}\\".contains(*c))
            .collect::<String>()
    };
    prop_assert_eq!(strip(&joined), strip(&text));
}

/// Dictionary entries, strokes, and the text that they type.
type Example = (
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
    &'static str,
);

/// [`Example`]s of what Plover types.
const EXAMPLES: &[Example] = &[
    (
        &[("WAUBG", "walk"), ("-G", "{^ing}")],
        &["WAUBG", "-G"],
        " walking",
    ),
    (
        &[("KAT", "cat"), ("-T", "{.}")],
        &["-T", "KAT", "-T"],
        ". Cat.",
    ),
    (
        &[("KAT", "cat"), ("KP", "{-|}")],
        &["KP", "KAT", "KAT"],
        " Cat cat",
    ),
    (
        &[("KAT", "cat"), ("KR", "{MODE:caps}")],
        &["KR", "KAT", "KAT"],
        " CAT CAT",
    ),
    (
        &[("KAT", "cat dog"), ("TK", "{MODE:snake}")],
        &["TK", "KAT"],
        "_cat_dog",
    ),
    (&[("#S", "1"), ("#T", "2")], &["#S", "#T", "#S"], " 121"),
    (
        &[("KAT", "{&c}"), ("A", "{&a}")],
        &["KAT", "A", "KAT"],
        " cac",
    ),
    (
        &[("KAT", "1000"), ("TK", "{*($c)}")],
        &["KAT", "TK"],
        " $1,000",
    ),
    (
        &[("KAT", "cat"), ("KAT/HROG", "catalog")],
        &["KAT", "HROG", "*"],
        " cat",
    ),
    (&[("KAT", "cat"), ("KR", "{*-|}")], &["KAT", "KR"], " Cat"),
    (
        &[("KAT", "cat"), ("A", "{^}")],
        &["KAT", "A", "KAT"],
        " catcat",
    ),
    (&[("KAT", "cat"), ("A", "{~|'^}")], &["A", "KAT"], " 'cat"),
    (
        &[("KAT", "cat"), ("A", "{~|'^}"), ("KP", "{-|}")],
        &["KP", "A", "KAT"],
        " 'Cat",
    ),
    (&[("KAT", "\\{cat\\}")], &["KAT"], " {cat}"),
    (&[("KAT", "cat")], &["TKOG"], " TKOG"),
];

#[test]
fn formats_like_plover() {
    for &(entries, strokes, expected) in EXAMPLES {
        let mut engine = engine(entries);
        assert_eq!(type_strokes(&mut engine, strokes), expected, "{strokes:?}");
    }
}

#[test]
fn key_combos_and_commands_flush_the_text_first() {
    let mut engine = engine(&[("KAT", "cat{#control(c)}dog{PLOVER:toggle}")]);
    let stroke = engine.system.keyboard().parse_stroke("KAT").unwrap();
    let (_, output) = engine.translate(stroke);
    assert_eq!(
        output,
        [
            OutputCommand::Text(" cat".to_string()),
            OutputCommand::KeyCombo("control(c)".to_string()),
            OutputCommand::Text(" dog".to_string()),
            OutputCommand::Command("toggle".to_string()),
        ]
    );
}
