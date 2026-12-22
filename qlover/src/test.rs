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
    Engine, EngineRequest, EntryField,
    input::chord::ChordMode,
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        formatting::{FormatOptions, OutputCommand},
        systems::en::EnglishStenoSystem,
    },
};

/// Dictionary of the tests: words, a suffix and the commands that switch output.
const ENTRIES: &[(&str, &str)] = &[
    ("KAT", "cat"),
    ("TKOG", "dog"),
    ("-G", "{^ing}"),
    ("TPHOT", "{PLOVER:toggle}"),
    ("SUS", "{PLOVER:suspend}"),
    ("RE", "{PLOVER:resume}"),
    ("KP", "{#control(c)}"),
    ("KWEUT", "{PLOVER:quit}"),
    ("HRUP", "{PLOVER:LOOKUP}"),
];

/// Strokes of the dictionary and the undo stroke.
const STROKES: &[&str] = &["KAT", "TKOG", "-G", "TPHOT", "SUS", "RE", "KP", "*"];

/// [`STROKES`] but those that resume output.
const SUSPENDED_STROKES: &[&str] = &["KAT", "TKOG", "-G", "SUS", "KP", "*"];

/// Creates an [`Engine`] with [`ENTRIES`].
fn engine() -> Engine {
    let map = ENTRIES
        .iter()
        .map(|&(k, v)| (Outline(vec![k.to_string()]), Output::String(v.to_string())))
        .collect::<FxHashMap<_, _>>();
    let mut engine = Engine::new(Box::new(EnglishStenoSystem::new()), ChordMode::FirstUp);
    engine.dicts = Dictionaries {
        stack: vec![StenoDictionary::new(map)],
    };
    engine
}

/// Strokes `steno` and returns the edits to type.
fn stroke(engine: &mut Engine, steno: &str) -> Vec<OutputCommand> {
    let stroke = engine.system.keyboard().parse_stroke(steno).unwrap();
    engine.stroke(stroke).1
}

#[test]
fn switches_output_by_plover_commands() {
    let mut engine = engine();
    let text = |s: &str| vec![OutputCommand::Text(s.to_string())];
    let steps: &[(&str, Vec<OutputCommand>, bool)] = &[
        ("KAT", text(" cat"), true),
        ("TPHOT", vec![], false),
        ("TKOG", vec![], false),
        ("SUS", vec![], false),
        ("TPHOT", vec![], true),
        ("-G", text("ting"), true),
        ("SUS", vec![], false),
        ("RE", vec![], true),
        ("*", vec![OutputCommand::Backspace(4)], true),
        ("RE", vec![], true),
    ];
    for (steno, expected, enabled) in steps {
        assert_eq!(&stroke(&mut engine, steno), expected, "{steno}");
        assert_eq!(engine.output_enabled(), *enabled, "{steno}");
    }
}

#[proptest]
fn suspended_strokes_leave_the_typed_text_alone(
    #[strategy(prop::collection::vec(prop::sample::select(STROKES), 0..=10))] before: Vec<
        &'static str,
    >,
    #[strategy(prop::collection::vec(prop::sample::select(SUSPENDED_STROKES), 0..=10))] during: Vec<
        &'static str,
    >,
    #[strategy(prop::collection::vec(prop::sample::select(STROKES), 0..=10))] after: Vec<
        &'static str,
    >,
) {
    let mut typed = engine();
    let mut suspended = engine();
    for steno in &before {
        stroke(&mut typed, steno);
        stroke(&mut suspended, steno);
    }
    typed.set_output(true);
    suspended.set_output(true);
    suspended.set_output(false);
    for steno in &during {
        prop_assert!(stroke(&mut suspended, steno).is_empty());
    }
    suspended.set_output(true);
    for steno in &after {
        prop_assert_eq!(stroke(&mut typed, steno), stroke(&mut suspended, steno));
    }
}

/// Returns the dictionaries of [`engine`] with `KAT` translated to `lion`.
fn lion_dicts() -> Dictionaries {
    let map = ENTRIES
        .iter()
        .map(|&(k, v)| {
            let v = if k == "KAT" { "lion" } else { v };
            (Outline(vec![k.to_string()]), Output::String(v.to_string()))
        })
        .collect::<FxHashMap<_, _>>();
    Dictionaries {
        stack: vec![StenoDictionary::new(map)],
    }
}

#[proptest]
fn set_system_types_like_a_fresh_engine_with_the_new_dictionaries(
    #[strategy(prop::collection::vec(prop::sample::select(STROKES), 0..=10))] before: Vec<
        &'static str,
    >,
    #[strategy(prop::collection::vec(prop::sample::select(STROKES), 0..=10))] after: Vec<
        &'static str,
    >,
) {
    let mut switched = engine();
    for steno in &before {
        stroke(&mut switched, steno);
    }
    switched.set_output(true);
    switched.set_system(Box::new(EnglishStenoSystem::new()), lion_dicts());
    let mut fresh = engine();
    fresh.dicts = lion_dicts();
    fresh.formatter = switched.formatter.clone();
    for steno in &after {
        prop_assert_eq!(stroke(&mut switched, steno), stroke(&mut fresh, steno));
    }
}

/// Definition of Plover's English Stenotype system, read by `testdata/plover_system_oracle.py`, or
/// `None` without Python or the Plover sources.
pub(crate) static PLOVER_ENGLISH: LazyLock<Option<Value>> = LazyLock::new(|| {
    let (Some(python), Some(_)) = (
        std::env::var_os("PLOVER_STROKE_PYTHON"),
        std::env::var_os("PLOVER_SRC"),
    ) else {
        eprintln!(
            "PLOVER_STROKE_PYTHON or PLOVER_SRC is unset: skipping the system differential tests"
        );
        return None;
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plover_system_oracle.py");
    let output = Command::new(python)
        .arg(script)
        .output()
        .expect("PLOVER_STROKE_PYTHON should run");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(serde_json::from_slice(&output.stdout).unwrap())
});

/// Plover's translator and formatter answering queries in `testdata/plover_formatter_oracle.py`.
struct PloverEngine {
    /// Queries to the script, one per line.
    stdin: ChildStdin,
    /// Answers of the script, one per line.
    stdout: BufReader<ChildStdout>,
    /// The script, kept so that it lives as long as the pipes.
    _child: Child,
}

impl PloverEngine {
    /// Runs the script with the Python of `PLOVER_STROKE_PYTHON` on the Plover sources in
    /// `PLOVER_SRC`, or returns `None` if either is unset.
    fn spawn() -> Option<Self> {
        let (Some(python), Some(_)) = (
            std::env::var_os("PLOVER_STROKE_PYTHON"),
            std::env::var_os("PLOVER_SRC"),
        ) else {
            eprintln!(
                "PLOVER_STROKE_PYTHON or PLOVER_SRC is unset: skipping the engine differential tests"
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

    /// Returns the output of each stroke in Plover, or `None` if Plover raises.
    fn query(&mut self, entries: &[(String, &str)], strokes: &[&str]) -> Option<Vec<Value>> {
        let entries = entries
            .iter()
            .map(|(k, v)| (k.clone(), Value::from(*v)))
            .collect::<serde_json::Map<_, _>>();
        let query = json!({ "entries": entries, "strokes": strokes });
        writeln!(self.stdin, "{query}").unwrap();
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

/// The one [`PloverEngine`] of the test process, or `None` without Python or Plover.
static PLOVER_ENGINE: LazyLock<Option<Mutex<PloverEngine>>> =
    LazyLock::new(|| PloverEngine::spawn().map(Mutex::new));

/// Strokes of the engine differential tests.
const MACRO_STROKES: &[&str] = &[
    "S", "T", "KAT", "HROG", "-G", "-S", "-Z", "A", "TK", "*", "S*",
];

/// Texts of the engine differential tests: words, suffixes, attachment and Plover's macros.
const MACRO_TEXTS: &[&str] = &[
    "cat",
    "log",
    "{^ing}",
    "{^s}",
    "{so^}",
    "{^}",
    "{-|}",
    "{.}",
    "=undo",
    "=repeat_last_stroke",
    "=retro_toggle_asterisk",
    "=retrospective_toggle_asterisk",
    "=retro_delete_space",
    "=retrospective_delete_space",
    "=retro_insert_space",
    "=retrospective_insert_space",
];

/// Any dictionary entries over [`MACRO_STROKES`] and [`MACRO_TEXTS`], some of them prefix
/// outlines.
fn macro_entries() -> impl Strategy<Value = Vec<(String, &'static str)>> {
    let outline = (
        any::<bool>(),
        prop::collection::vec(prop::sample::select(MACRO_STROKES), 1..=2),
    )
        .prop_map(|(prefix, strokes)| {
            let outline = strokes.join("/");
            if prefix {
                format!("/{outline}")
            } else {
                outline
            }
        });
    prop::collection::vec((outline, prop::sample::select(MACRO_TEXTS)), 0..=10)
}

#[proptest]
fn macros_and_prefix_strokes_match_plover(
    #[strategy(macro_entries())] entries: Vec<(String, &'static str)>,
    #[strategy(prop::collection::vec(prop::sample::select(MACRO_STROKES), 0..=20))] strokes: Vec<
        &'static str,
    >,
) {
    let Some(oracle) = PLOVER_ENGINE.as_ref() else {
        return Ok(());
    };
    let Some(expected) = oracle.lock().unwrap().query(&entries, &strokes) else {
        return Ok(());
    };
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
    for (steno, expected) in strokes.iter().zip(expected) {
        let stroke = engine.system.keyboard().parse_stroke(steno).unwrap();
        let (_, output) = engine.translate(stroke);
        let output = output
            .iter()
            .map(|c| match c {
                OutputCommand::Backspace(n) => json!(["b", n]),
                OutputCommand::Text(s) => json!(["s", s]),
                OutputCommand::KeyCombo(combo) => json!(["c", combo]),
                OutputCommand::Command(command) => json!(["e", command]),
            })
            .collect::<Value>();
        prop_assert_eq!(output, expected, "{}", steno);
    }
}

#[test]
fn format_options_apply_at_the_start_and_while_suspended() {
    let options = FormatOptions {
        spaces_after: true,
        start_capitalized: true,
        start_attached: false,
    };
    let text = |s: &str| vec![OutputCommand::Text(s.to_string())];
    let mut fresh = engine();
    fresh.set_format_options(options);
    assert_eq!(stroke(&mut fresh, "KAT"), text("Cat "));

    // The start options are past once a translation is made, as in Plover.
    let mut suspended = engine();
    stroke(&mut suspended, "SUS");
    suspended.set_format_options(options);
    stroke(&mut suspended, "RE");
    assert_eq!(stroke(&mut suspended, "KAT"), text(" cat "));
}

#[test]
fn quit_and_lookup_reach_the_frontend() {
    let mut engine = engine();
    let requests = |output: Vec<OutputCommand>| {
        output
            .iter()
            .filter_map(EngineRequest::of)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        requests(stroke(&mut engine, "HRUP")),
        [EngineRequest::Lookup]
    );
    stroke(&mut engine, "SUS");
    assert_eq!(requests(stroke(&mut engine, "HRUP")), []);
    assert_eq!(
        requests(stroke(&mut engine, "KWEUT")),
        [EngineRequest::Quit]
    );
}

#[test]
fn entry_fields_write_apart_from_the_text() {
    let mut engine = engine();
    let text = |s: &str| vec![OutputCommand::Text(s.to_string())];
    assert_eq!(stroke(&mut engine, "KAT"), text(" cat"));

    engine.focus_entry(Some(EntryField::Outline));
    assert_eq!(stroke(&mut engine, "KAT"), text("KAT"));
    assert_eq!(stroke(&mut engine, "TKOG"), text("/TKOG"));
    assert_eq!(stroke(&mut engine, "*"), vec![OutputCommand::Backspace(5)]);
    assert_eq!(
        stroke(&mut engine, "KP"),
        vec![OutputCommand::KeyCombo("control(c)".to_string())]
    );

    engine.focus_entry(Some(EntryField::Text));
    assert_eq!(stroke(&mut engine, "TKOG"), text("dog"));

    engine.focus_entry(None);
    assert_eq!(stroke(&mut engine, "-G"), text("ting"));
}

/// Strokes that neither switch output nor ask the frontend for anything.
const PLAIN_STROKES: &[&str] = &["KAT", "TKOG", "-G", "KP", "*"];

#[proptest]
fn entry_fields_leave_the_text_as_it_was(
    #[strategy(prop::collection::vec(prop::sample::select(PLAIN_STROKES), 0..8))] before: Vec<
        &'static str,
    >,
    #[strategy(prop::collection::vec(prop::sample::select(PLAIN_STROKES), 0..8))] during: Vec<
        &'static str,
    >,
    #[strategy(prop::collection::vec(prop::sample::select(PLAIN_STROKES), 0..8))] after: Vec<
        &'static str,
    >,
    outline: bool,
) {
    let mut with_entry = engine();
    let mut without = engine();
    for s in &before {
        stroke(&mut with_entry, s);
        stroke(&mut without, s);
    }
    let field = if outline {
        EntryField::Outline
    } else {
        EntryField::Text
    };
    with_entry.focus_entry(Some(field));
    for s in &during {
        stroke(&mut with_entry, s);
    }
    with_entry.focus_entry(None);
    for s in &after {
        prop_assert_eq!(stroke(&mut with_entry, s), stroke(&mut without, s), "{}", s);
    }
}

#[test]
fn added_entries_translate_at_once() {
    let mut engine = engine();
    assert_eq!(engine.parse_outline(" "), None);
    let outline = engine.parse_outline(" PWAT / TKOG ").unwrap();
    assert_eq!(outline, Outline(vec!["PWAT".to_owned(), "TKOG".to_owned()]));

    engine.focus_entry(Some(EntryField::Outline));
    engine.add_entry(
        0,
        Outline(vec!["PWAT".to_owned()]),
        Output::String("bat".to_owned()),
    );
    engine.focus_entry(None);
    assert_eq!(
        stroke(&mut engine, "PWAT"),
        vec![OutputCommand::Text(" bat".to_string())]
    );
}

#[proptest]
fn requests_read_plover_command_names_in_any_case(
    #[strategy(prop::sample::select(&[
        ("quit", EngineRequest::Quit),
        ("lookup", EngineRequest::Lookup),
        ("add_translation", EngineRequest::AddTranslation),
        ("reload_dictionaries", EngineRequest::ReloadDictionaries),
        ("reload_config", EngineRequest::ReloadConfig),
        ("reconnect_machine", EngineRequest::ReconnectMachine),
    ][..]))]
    request: (&'static str, EngineRequest),
    #[strategy(prop::collection::vec(any::<bool>(), 20))] upper: Vec<bool>,
    #[strategy(prop::option::of("[a-z]{0,4}"))] arg: Option<String>,
) {
    let (name, expected) = request;
    let mut command = name
        .chars()
        .zip(&upper)
        .map(|(c, &u)| if u { c.to_ascii_uppercase() } else { c })
        .collect::<String>();
    if let Some(arg) = arg {
        command = format!("{command}:{arg}");
    }
    prop_assert_eq!(
        EngineRequest::of(&OutputCommand::Command(command)),
        Some(expected)
    );
}

#[proptest]
fn reloaded_dictionaries_keep_the_translations(
    #[strategy(prop::collection::vec(prop::sample::select(PLAIN_STROKES), 0..8))] before: Vec<
        &'static str,
    >,
    #[strategy(prop::collection::vec(prop::sample::select(PLAIN_STROKES), 0..8))] after: Vec<
        &'static str,
    >,
    outline_focused: bool,
) {
    let mut reloaded = engine();
    let mut kept = engine();
    for s in &before {
        stroke(&mut reloaded, s);
        stroke(&mut kept, s);
    }
    if outline_focused {
        reloaded.focus_entry(Some(EntryField::Outline));
    }
    reloaded.set_dictionaries(engine().dicts);
    reloaded.focus_entry(None);
    for s in &after {
        prop_assert_eq!(stroke(&mut reloaded, s), stroke(&mut kept, s), "{}", s);
    }
}

#[test]
fn reloaded_dictionaries_translate_while_undo_erases_the_old_text() {
    let mut engine = engine();
    stroke(&mut engine, "KAT");
    let kitty = Dictionaries {
        stack: vec![StenoDictionary::new(FxHashMap::from_iter([(
            Outline(vec!["KAT".to_owned()]),
            Output::String("kitty".to_owned()),
        )]))],
    };
    engine.focus_entry(Some(EntryField::Outline));
    engine.set_dictionaries(kitty);
    assert_eq!(
        stroke(&mut engine, "KAT"),
        vec![OutputCommand::Text("KAT".to_string())]
    );
    engine.focus_entry(None);
    assert_eq!(stroke(&mut engine, "*"), vec![OutputCommand::Backspace(4)]);
    assert_eq!(
        stroke(&mut engine, "KAT"),
        vec![OutputCommand::Text(" kitty".to_string())]
    );
}

#[test]
fn disabled_dictionaries_stay_disabled_past_an_entry_field() {
    let mut engine = engine();
    engine.focus_entry(Some(EntryField::Outline));
    engine.set_dictionary_enabled(0, false);
    assert!(!engine.dictionaries().stack[0].enabled);
    engine.focus_entry(None);
    assert_eq!(
        stroke(&mut engine, "KAT"),
        vec![OutputCommand::Text(" KAT".to_string())]
    );
    engine.set_dictionary_enabled(0, true);
    assert_eq!(
        stroke(&mut engine, "TKOG"),
        vec![OutputCommand::Text(" dog".to_string())]
    );
}
