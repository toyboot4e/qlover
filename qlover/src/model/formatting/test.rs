use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
};

use proptest::prelude::*;
use rustc_hash::FxHashMap;
use serde_json::{Value, json};
use test_strategy::proptest;

use crate::{
    Engine,
    input::chord::ChordMode,
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        formatting::{FormatOptions, Formatter, OutputCommand, pieces},
        systems::{StenoSystem, test::english},
    },
};

/// Strokes that overlap as outlines and suffixes, so that random dictionaries interact.
const ALPHABET: &[&str] = &["KAT", "HROG", "KATS", "-S", "-D", "TKOG", "A", "PH"];

/// Dictionary text with every kind of meta.
const TEXTS: &[&str] = &[
    "cat",
    "dog",
    "try",
    "{^ed}",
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
    "1_0",
    "_",
    "x{^}y",
    "a}b{c",
    "=undo",
    "{*}",
    "{*!}",
    "{*?}",
    "{*+}",
    "{=[AEIOUaeiou]/an/a}",
    "{=i/I/x}",
    "{=c/x\\/y/z}",
    "{=[^a-z]/A/B}",
    "{=a//b}",
    "",
];

/// Dictionary text that Plover does not know.
const OWN_TEXTS: &[&str] = &["{:erase:1}", "{:erase:3}{^x^}", "{:erase:99}"];

/// Any dictionary entries over [`ALPHABET`] and [`TEXTS`].
fn entries() -> impl Strategy<Value = Vec<(String, String)>> {
    entries_of(TEXTS.to_vec())
}

/// Any dictionary entries over [`ALPHABET`], [`TEXTS`] and [`OWN_TEXTS`].
fn own_entries() -> impl Strategy<Value = Vec<(String, String)>> {
    entries_of([TEXTS, OWN_TEXTS].concat())
}

/// Any dictionary entries over [`ALPHABET`] and some texts.
fn entries_of(texts: Vec<&'static str>) -> impl Strategy<Value = Vec<(String, String)>> {
    let outline =
        prop::collection::vec(prop::sample::select(ALPHABET), 1..=3).prop_map(|s| s.join("/"));
    let text = prop::collection::vec(prop::sample::select(texts), 1..=3).prop_map(|t| t.concat());
    prop::collection::vec((outline, text), 0..=12)
}

/// Any strokes over [`ALPHABET`] and the undo stroke.
fn strokes() -> impl Strategy<Value = Vec<&'static str>> {
    prop::collection::vec(prop::sample::select([ALPHABET, &["*"]].concat()), 0..=30)
}

/// Any [`Formatter`] options at the start of output, with the English orthography.
fn formatter() -> impl Strategy<Value = Formatter> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::sample::select(&[" ", "-", ""][..]),
    )
        .prop_map(
            |(spaces_after, start_capitalized, start_attached, space)| Formatter {
                options: FormatOptions {
                    spaces_after,
                    start_capitalized,
                    start_attached,
                },
                space: space.to_string(),
                orthography: english().orthography().clone(),
                ..Formatter::new()
            },
        )
}

/// Creates an [`Engine`] with one dictionary and a [`Formatter`].
fn engine_with(entries: &[(&str, &str)], formatter: Formatter) -> Engine {
    let mut engine = engine(entries);
    engine.formatter = formatter;
    engine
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
    let mut engine = Engine::new(Box::new(english()), ChordMode::FirstUp);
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
            OutputCommand::Text(s) | OutputCommand::Type(s) => text.push_str(s),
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
    #[strategy(own_entries())] entries: Vec<(String, String)>,
    #[strategy(strokes())] strokes: Vec<&'static str>,
    #[strategy(formatter())] formatter: Formatter,
) {
    let mut engine = engine_with(&borrowed(&entries), formatter.clone());
    let typed = type_strokes(&mut engine, &strokes);

    let mut translations = engine.translator.translations().to_vec();
    let n = translations.len();
    let commands = { formatter }.format(&[], &mut translations, n);
    let mut at_once = String::new();
    apply(&mut at_once, &commands);
    prop_assert_eq!(typed, at_once);
}

#[proptest]
fn undoing_every_stroke_erases_the_text(
    #[strategy(own_entries())] entries: Vec<(String, String)>,
    #[strategy(prop::collection::vec(prop::sample::select(ALPHABET), 0..=20))] strokes: Vec<
        &'static str,
    >,
    #[strategy(formatter())] formatter: Formatter,
) {
    let entries = borrowed(&entries)
        .into_iter()
        .filter(|(_, v)| !v.contains("=undo"))
        .collect::<Vec<_>>();
    let mut engine = engine_with(&entries, formatter);
    let undos = vec!["*"; strokes.len()];
    let text = type_strokes(&mut engine, &[strokes, undos].concat());
    prop_assert_eq!(text, "");
}

/// Checks that the last word is whole after the text before it was erased with its space.
#[proptest]
fn a_word_after_erased_text_is_whole(
    #[strategy("[a-z]{2,6}")] word: String,
    #[strategy(3..9usize)] count: usize,
    #[strategy(formatter())] formatter: Formatter,
) {
    let count = count + formatter.space.len();
    let erase = format!("{{:erase:{count}}}{word}");
    let mut engine = engine_with(&[("KAT", "cat"), ("TKOG", &erase)], formatter);
    type_strokes(&mut engine, &["KAT", "TKOG"]);
    let last = engine.formatter.last_word();
    prop_assert_eq!(last.map(str::to_lowercase), Some(word));
}

/// Checks that erasing leaves the start of the text, and attaches what follows.
#[proptest]
fn erases_characters(
    #[strategy("[a-zあ-ん]{1,6}")] word: String,
    #[strategy(0..9usize)] count: usize,
) {
    let (word, erase) = (format!("{{^{word}^}}"), format!("{{:erase:{count}}}end"));
    let mut engine = engine(&[("KAT", &word), ("TKOG", &erase)]);
    let before = type_strokes(&mut engine, &["KAT"]);
    let mut text = before.clone();
    let stroke = engine.system.keyboard().parse_stroke("TKOG").unwrap();
    apply(&mut text, &engine.translate(stroke).1);
    let kept = before.chars().count().saturating_sub(count);
    prop_assert_eq!(
        text,
        before
            .chars()
            .take(kept)
            .chain("end".chars())
            .collect::<String>()
    );
}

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
    (
        &[("KAT", "1_000"), ("TK", "{*($c)}")],
        &["KAT", "TK"],
        " $1,000",
    ),
    (
        &[("KAT", "1__000"), ("TK", "{*($c)}")],
        &["KAT", "TK"],
        " 1__000",
    ),
    (
        &[
            ("KAT", "-0012345678901234567890123456789012345678901"),
            ("TK", "{*($c)}"),
        ],
        &["KAT", "TK"],
        " -$12,345,678,901,234,567,890,123,456,789,012,345,678,901",
    ),
    (
        &[("KAT", "inf"), ("TK", "{*($c)}")],
        &["KAT", "TK"],
        " $inf",
    ),
    (
        &[("KAT", "NaN"), ("TK", "{*($c)}")],
        &["KAT", "TK"],
        " $nan",
    ),
    (
        &[("KAT", "try"), ("A", "{^}"), ("-S", "{^s}")],
        &["KAT", "A", "-S"],
        " trys",
    ),
    (&[("KAT", "cat")], &["TKOG"], " TKOG"),
    // Empty actions pass on the state of the word before them.
    (
        &[("KAT", "try"), ("A", "{^}{$}"), ("-S", "{^s}")],
        &["KAT", "A", "-S"],
        " trys",
    ),
    (
        &[("KAT", "cat"), ("KR", "{<}"), ("A", "{$}"), ("-S", "{^s}")],
        &["KR", "KAT", "A", "-S"],
        " CATS",
    ),
    (
        &[("A", "{so^}"), ("KP", "{-|}"), ("/S", "new"), ("S", "is")],
        &["A", "KP", "S"],
        " soIs",
    ),
    // The choice still sees the word that a retro meta rewrites.
    (
        &[("KAT", "{=[aeiou]/an/a}apple{*-|}")],
        &["KAT"],
        " an Apple",
    ),
    (
        &[("KAT", "{=[aeiou]/an/a}apple{&}{*-|}")],
        &["KAT"],
        " an Apple ",
    ),
    // Text that changes a choice may come after empty actions, with or without a space.
    (
        &[("KAT", "{=[aeiou]/an/a}"), ("A", "{^}"), ("-S", "apple")],
        &["KAT", "A", "-S"],
        " anapple",
    ),
    (
        &[("KAT", "{=[aeiou]/an/a}"), ("A", "{&}"), ("-S", "apple")],
        &["KAT", "A", "-S"],
        " an  apple",
    ),
    // A blank entry keeps the state too.
    (
        &[("KAT", "{so^}"), ("A", " "), ("-S", "apple")],
        &["KAT", "A", "-S"],
        " soapple",
    ),
];

#[test]
fn formats_like_plover() {
    for &(entries, strokes, expected) in EXAMPLES {
        let mut engine = engine(entries);
        assert_eq!(type_strokes(&mut engine, strokes), expected, "{strokes:?}");
    }
}

#[test]
fn a_word_attached_at_the_start_is_not_finished() {
    let entries = [("KP", "{-|}"), ("/S", "new"), ("S", "is")];
    for (start_attached, expected) in [(true, "Is"), (false, " New")] {
        let formatter = Formatter {
            options: FormatOptions {
                start_attached,
                ..FormatOptions::default()
            },
            ..Formatter::new()
        };
        let mut engine = engine_with(&entries, formatter);
        assert_eq!(type_strokes(&mut engine, &["KP", "S"]), expected);
    }
}

// Plover fails an assertion here, so this is qlover's own behavior.
#[test]
fn retro_case_after_a_suffix_replaces_the_whole_word() {
    let mut engine = engine(&[("KAT", "try"), ("-S", "{^ed}{*-|}")]);
    assert_eq!(
        type_strokes(&mut engine, &["KAT", "-S", "KAT"]),
        " Tried try"
    );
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

/// Plover answering queries in `testdata/plover_formatter_oracle.py`, for differential tests.
struct PloverFormatter {
    /// Queries to the script, one per line.
    stdin: ChildStdin,
    /// Answers of the script, one per line.
    stdout: BufReader<ChildStdout>,
    /// The script, kept so that it lives as long as the pipes.
    _child: Child,
}

impl PloverFormatter {
    /// Runs the script with the Python of `PLOVER_STROKE_PYTHON` on the Plover sources in
    /// `PLOVER_SRC`, which the Nix dev shell sets.
    fn spawn() -> Option<Self> {
        let (Some(python), Some(_)) = (
            std::env::var_os("PLOVER_STROKE_PYTHON"),
            std::env::var_os("PLOVER_SRC"),
        ) else {
            eprintln!(
                "PLOVER_STROKE_PYTHON or PLOVER_SRC is unset: skipping the formatter differential tests"
            );
            return None;
        };
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plover_formatter_oracle.py");
        let mut child = Command::new(python)
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("PLOVER_STROKE_PYTHON should run");
        Some(Self {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            _child: child,
        })
    }

    /// Returns the output of each stroke in Plover with the options of a [`Formatter`], or the last
    /// words after it if asked for, or `None` if Plover raises.
    fn query(
        &mut self,
        entries: &[(&str, &str)],
        strokes: &[&str],
        formatter: &Formatter,
        words: bool,
    ) -> Option<Vec<Value>> {
        let entries = entries
            .iter()
            .map(|&(k, v)| (k.to_string(), Value::from(v)))
            .collect::<serde_json::Map<_, _>>();
        writeln!(
            self.stdin,
            "{}",
            json!({
                "entries": entries,
                "strokes": strokes,
                "words": words,
                "options": {
                    "spaces_after": formatter.options.spaces_after,
                    "start_capitalized": formatter.options.start_capitalized,
                    "start_attached": formatter.options.start_attached,
                    "space_char": formatter.space,
                },
            })
        )
        .unwrap();
        let mut line = String::new();
        assert_ne!(
            self.stdout.read_line(&mut line).unwrap(),
            0,
            "the script exited"
        );
        match serde_json::from_str(&line).unwrap() {
            Value::Array(steps) => Some(steps),
            _ => None,
        }
    }
}

/// The one [`PloverFormatter`] of the test process, or `None` without Python or Plover.
static PLOVER_FORMATTER: LazyLock<Option<Mutex<PloverFormatter>>> =
    LazyLock::new(|| PloverFormatter::spawn().map(Mutex::new));

/// Renders [`OutputCommand`]s as the script does.
fn to_plover_json(commands: &[OutputCommand]) -> Value {
    commands
        .iter()
        .map(|c| match c {
            OutputCommand::Backspace(n) => json!(["b", n]),
            OutputCommand::Text(s) | OutputCommand::Type(s) => json!(["s", s]),
            OutputCommand::KeyCombo(combo) => json!(["c", combo]),
            OutputCommand::Command(command) => json!(["e", command]),
        })
        .collect()
}

#[proptest]
fn output_matches_plover(
    #[strategy(entries())] entries: Vec<(String, String)>,
    #[strategy(strokes())] strokes: Vec<&'static str>,
    #[strategy(formatter())] formatter: Formatter,
) {
    let Some(oracle) = PLOVER_FORMATTER.as_ref() else {
        return Ok(());
    };
    // Plover runs any `=name` entry as a macro, failing on unknown names.
    let entries = borrowed(&entries);
    let Some(expected) = oracle
        .lock()
        .unwrap()
        .query(&entries, &strokes, &formatter, false)
    else {
        return Ok(());
    };
    let mut engine = engine_with(&entries, formatter);
    for (s, expected) in strokes.iter().zip(expected) {
        let stroke = engine.system.keyboard().parse_stroke(s).unwrap();
        let (_, output) = engine.translate(stroke);
        prop_assert_eq!(to_plover_json(&output), expected, "{}", s);
    }
}

#[proptest]
fn last_words_match_plover(
    #[strategy(entries())] entries: Vec<(String, String)>,
    #[strategy(strokes())] strokes: Vec<&'static str>,
    #[strategy(formatter())] formatter: Formatter,
) {
    let Some(oracle) = PLOVER_FORMATTER.as_ref() else {
        return Ok(());
    };
    let entries = borrowed(&entries);
    let answer = oracle
        .lock()
        .unwrap()
        .query(&entries, &strokes, &formatter, true);
    let Some(expected) = answer else {
        return Ok(());
    };
    let mut engine = engine_with(&entries, formatter);
    for (s, expected) in strokes.iter().zip(expected) {
        let stroke = engine.system.keyboard().parse_stroke(s).unwrap();
        engine.translate(stroke);
        let words = engine.formatter.last_words(10);
        prop_assert_eq!(json!(words), expected, "{}", s);
    }
}

#[test]
fn stitches_letters() {
    let entries = [
        ("A", "{:stitch:A}"),
        ("PW", "{:stitch:B}"),
        ("KR", "{:stitch:C:~}"),
        ("KAT", "nasa"),
        ("TKOG", "big dog"),
        ("-FPLT", "{:stitch_last_word:1:.}"),
        ("-FPL", "{:stitch_last_word:2}"),
        ("-F", "{:stitch_last_word}"),
        ("EUPBG", "{^ing}"),
    ];
    let cases: &[(&[&str], &str)] = &[
        (&["A", "PW", "KR"], " A-B~C"),
        (&["KAT", "A", "PW", "KAT"], " nasa A-B nasa"),
        (&["KAT", "-FPLT"], " n.a.s.a"),
        (&["KAT", "-F"], " n-a-s-a"),
        (&["TKOG", "-FPL"], " b-i-g d-o-g"),
        (&["TKOG", "-F"], " big d-o-g"),
        (&["TKOG", "-F", "*"], " big dog"),
        (&["-F"], ""),
        // Later suffixes and commands go by the stitched word.
        (&["TKOG", "-F", "EUPBG"], " big d-o-ging"),
    ];
    for (strokes, expected) in cases {
        let mut engine = engine(&entries);
        assert_eq!(type_strokes(&mut engine, strokes), *expected, "{strokes:?}");
    }
}

#[proptest(cases = 32)]
fn undo_erases_long_text_after_old_marks_are_forgotten(
    #[strategy(200usize..700)] n: usize,
    #[strategy(1usize..100)] undone: usize,
) {
    let long = "long ".repeat(9);
    let mut engine = engine(&[("KAT", &long), ("A", "{*-|}"), ("KR", "{=l/a/b}")]);
    let strokes = ["KAT", "A", "KR"].into_iter().cycle();
    let strokes = strokes.take(n).collect::<Vec<_>>();
    let before = type_strokes(&mut engine, &strokes[..n - undone]);
    let mut text = before.clone();
    for s in strokes[n - undone..].iter().chain(&vec!["*"; undone]) {
        let stroke = engine.system.keyboard().parse_stroke(s).unwrap();
        apply(&mut text, &engine.translate(stroke).1);
    }
    prop_assert_eq!(text, before);
}

/// Checks that the text does not depend on how many strokes undo can erase.
#[proptest]
fn undo_levels_keep_the_context_of_formatting(
    #[strategy(entries())] entries: Vec<(String, String)>,
    #[strategy(prop::collection::vec(prop::sample::select(ALPHABET), 0..=20))] strokes: Vec<
        &'static str,
    >,
    #[strategy(1..5usize)] levels: usize,
) {
    let entries = borrowed(&entries)
        .into_iter()
        .filter(|(_, v)| !v.contains("=undo") && !v.contains("{*}"))
        .collect::<Vec<_>>();
    let mut few = engine(&entries);
    few.set_undo_levels(levels);
    let mut many = engine(&entries);
    prop_assert_eq!(
        type_strokes(&mut few, &strokes),
        type_strokes(&mut many, &strokes)
    );
}
