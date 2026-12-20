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
        formatting::{Case, Formatter, OutputCommand, atoms},
        systems::{StenoSystem, en::EnglishStenoSystem},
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
    "{=[AEIOUaeiou]/an/a}",
    "{=i/I/x}",
    "{=c/x\\/y/z}",
    "{=[^a-z]/A/B}",
    "{=a//b}",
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

/// Any [`Formatter`] options at the start of output, with the English orthography.
fn formatter() -> impl Strategy<Value = Formatter> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::sample::select(&[" ", "-", ""][..]),
    )
        .prop_map(
            |(spaces_after, start_capitalized, start_attached, space_char)| Formatter {
                spaces_after,
                start_capitalized,
                start_attached,
                space_char: space_char.to_string(),
                orthography: EnglishStenoSystem::new().orthography().clone(),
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
    #[strategy(formatter())] formatter: Formatter,
) {
    let mut engine = engine_with(&borrowed(&entries), formatter.clone());
    let typed = type_strokes(&mut engine, &strokes);

    let mut translations = engine.translator.translations().to_vec();
    let commands = { formatter }.format(&[], &mut translations, &mut []);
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
];

/// Plover names of every [`Case`].
const CASE_NAMES: &[(&str, Case)] = &[
    ("cap_first_word", Case::CapFirstWord),
    ("lower", Case::Lower),
    ("lower_first_char", Case::LowerFirstChar),
    ("title", Case::Title),
    ("upper", Case::Upper),
    ("upper_first_word", Case::UpperFirstWord),
];

#[proptest]
fn case_names_parse_in_any_case(
    #[strategy(prop::sample::select(CASE_NAMES))] entry: (&'static str, Case),
    #[strategy(prop::collection::vec(any::<bool>(), 16))] upper: Vec<bool>,
) {
    let (name, case) = entry;
    let name = name
        .chars()
        .zip(upper.iter().cycle())
        .map(|(c, &up)| if up { c.to_ascii_uppercase() } else { c })
        .collect::<String>();
    prop_assert_eq!(Case::from_name(&name), Some(case));
}

#[test]
fn formats_like_plover() {
    for &(entries, strokes, expected) in EXAMPLES {
        let mut engine = engine(entries);
        assert_eq!(type_strokes(&mut engine, strokes), expected, "{strokes:?}");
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

    /// Returns the output of each stroke in Plover with the options of a [`Formatter`], or `None`
    /// if Plover raises.
    fn query(
        &mut self,
        entries: &[(&str, &str)],
        strokes: &[&str],
        formatter: &Formatter,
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
                "options": {
                    "spaces_after": formatter.spaces_after,
                    "start_capitalized": formatter.start_capitalized,
                    "start_attached": formatter.start_attached,
                    "space_char": formatter.space_char,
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
            OutputCommand::Text(s) => json!(["s", s]),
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
    let Some(expected) = oracle.lock().unwrap().query(&entries, &strokes, &formatter) else {
        return Ok(());
    };
    let mut engine = engine_with(&entries, formatter);
    for (s, expected) in strokes.iter().zip(expected) {
        let stroke = engine.system.keyboard().parse_stroke(s).unwrap();
        let (_, output) = engine.translate(stroke);
        prop_assert_eq!(to_plover_json(&output), expected, "{}", s);
    }
}
