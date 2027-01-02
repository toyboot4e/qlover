use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
    time::Duration,
};

use proptest::prelude::*;
use rustc_hash::FxHashMap;
use serde_json::{Value, json};
use test_strategy::proptest;

use crate::{
    Engine, EngineCommand, EngineRequest, EntryField,
    input::{
        chord::{ChordDetector, ChordMode, Repeat},
        link::EventSender,
        plover_hid::{Bitmask, key_bit, key_name},
        {ConnectError, DeviceEvent, DeviceInfo, DeviceLink, DeviceState, Inputs, Machine},
    },
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        formatting::{FormatOptions, OutputCommand},
        systems::test::english,
    },
    output::{self, Key, Modifiers},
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
pub(crate) fn engine() -> Engine {
    let map = ENTRIES
        .iter()
        .map(|&(k, v)| (Outline(vec![k.to_string()]), Output::String(v.to_string())))
        .collect::<FxHashMap<_, _>>();
    let mut engine = Engine::new(Box::new(english()), ChordMode::FirstUp);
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

/// Backend that records the keys with the layout that types them, and knows only the layout `de`.
#[derive(Default)]
struct LayoutRecorder {
    layout: Option<String>,
    keys: Vec<(Option<String>, Key)>,
}

impl output::Output for LayoutRecorder {
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> output::Result<Vec<Key>> {
        let keys = strokes.iter().map(|&(key, _)| (self.layout.clone(), key));
        self.keys.extend(keys);
        let missing = strokes.iter().map(|&(key, _)| key);
        Ok(missing.filter(|&key| key != Key::Char('a')).collect())
    }

    fn set_layout(&mut self, layout: Option<&str>) -> output::Result<bool> {
        if layout.is_some_and(|layout| layout != "de") {
            return Err(output::PlatformError::Unsupported);
        }
        let changed = self.layout.as_deref() != layout;
        self.layout = layout.map(str::to_owned);
        Ok(changed)
    }
}

#[proptest]
fn types_edits_by_the_layout_of_the_settings(
    #[strategy("[a-z]{1,8}")] text: String,
    #[strategy(prop::sample::select(vec![None, Some("de"), Some("missing")]))] layout: Option<
        &'static str,
    >,
) {
    let mut engine = engine();
    engine.keyboard_layout = layout.map(str::to_owned);
    let mut backend = LayoutRecorder::default();
    let sent = engine.send(&mut backend, &[OutputCommand::Text(text.clone())]);
    let known = layout != Some("missing");
    prop_assert_eq!(sent.is_ok(), known);
    let typed = if known { text.as_str() } else { "" };
    let expected = typed
        .chars()
        .map(|c| (engine.keyboard_layout.clone(), Key::Char(c)))
        .collect::<Vec<_>>();
    prop_assert_eq!(backend.keys, expected);
}

/// Checks that actions tap their keys between the other edits, and that those not defined are
/// skipped.
#[test]
fn actions_tap_their_keys_in_turn() {
    let mut engine = engine();
    let none = Modifiers::empty();
    engine.set_actions(
        [
            ("on", crate::action::Action::Keys(vec![(Key::Hangul, none)])),
            (
                "off",
                crate::action::Action::Keys(vec![(Key::HangulHanja, Modifiers::CTRL)]),
            ),
        ]
        .into_iter()
        .map(|(name, action)| (name.to_owned(), action))
        .collect(),
    );
    let mut backend = LayoutRecorder::default();
    let action = |name: &str| OutputCommand::Action(name.to_owned());
    let edits = [
        OutputCommand::Text("a".to_owned()),
        action("on"),
        OutputCommand::Text("a".to_owned()),
        action("missing"),
        action("off"),
    ];
    let missing = engine.send(&mut backend, &edits).unwrap();
    let keys = backend.keys.drain(..).map(|(_, key)| key);
    let expected = [
        Key::Char('a'),
        Key::Hangul,
        Key::Char('a'),
        Key::HangulHanja,
    ];
    assert_eq!(keys.collect::<Vec<_>>(), expected);
    assert_eq!(missing.actions, ["missing"]);
    let message = "cannot type Hangul HangulHanja: not in the keyboard layout; \
                   cannot do {@missing}: no such action here";
    assert_eq!(missing.describe().as_deref(), Some(message));
    // Each is told once, until the actions change.
    let again = engine.send(&mut backend, &[action("missing")]).unwrap();
    assert_eq!(again, crate::Missing::default());
    assert_eq!(again.describe(), None);
    engine.set_actions(crate::action::Actions::new());
    let after = engine.send(&mut backend, &[action("missing")]).unwrap();
    assert_eq!(after.actions, ["missing"]);
}

/// Checks that each missing key is told once until the layout changes, whatever the edits.
#[proptest]
fn tells_missing_keys_once_for_each_layout(#[strategy("[a-d]{0,8}")] text: String) {
    let mut engine = engine();
    let mut backend = LayoutRecorder::default();
    let half = text.len() / 2;
    let distinct = text.chars().filter(|&c| c != 'a');
    let distinct = distinct.collect::<std::collections::BTreeSet<_>>();
    for layout in [None, Some("de"), None] {
        engine.keyboard_layout = layout.map(str::to_owned);
        let mut told = Vec::new();
        for part in [&text[..half], &text[half..], &text] {
            let edits = [
                OutputCommand::Text(part.to_owned()),
                OutputCommand::Type(part.replace('a', "")),
            ];
            told.extend(engine.send(&mut backend, &edits).unwrap().keys);
        }
        let mut chars = told
            .iter()
            .map(|key| match key {
                Key::Char(c) => *c,
                key => panic!("told {key:?}"),
            })
            .collect::<Vec<_>>();
        chars.sort_unstable();
        prop_assert_eq!(&chars, &distinct.iter().copied().collect::<Vec<_>>());
    }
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
    switched.set_system(Box::new(english()), lion_dicts());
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
    "{*}",
    "{*!}",
    "{*?}",
    "{*+}",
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
    let mut engine = Engine::new(Box::new(english()), ChordMode::FirstUp);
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
                OutputCommand::Text(s) | OutputCommand::Type(s) => json!(["s", s]),
                OutputCommand::KeyCombo(combo) => json!(["c", combo]),
                OutputCommand::Command(command) => json!(["e", command]),
                OutputCommand::Action(name) => json!(["a", name]),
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
    #[strategy(prop::sample::select(vec![
        ("quit", EngineRequest::Quit),
        ("lookup", EngineRequest::Lookup),
        ("add_translation", EngineRequest::AddTranslation),
        ("suggestions", EngineRequest::Suggestions),
        ("configure", EngineRequest::Configure),
        ("focus", EngineRequest::Focus),
        ("reload_dictionaries", EngineRequest::ReloadDictionaries),
        ("reload_config", EngineRequest::ReloadConfig),
        ("reconnect_machine", EngineRequest::ReconnectMachine),
        ("set_config", EngineRequest::SetConfig(String::new())),
    ]))]
    request: (&'static str, EngineRequest),
    #[strategy(prop::collection::vec(any::<bool>(), 20))] upper: Vec<bool>,
    #[strategy(prop::option::of("[a-z]{0,4}"))] arg: Option<String>,
) {
    let (name, mut expected) = request;
    if let (EngineRequest::SetConfig(options), Some(arg)) = (&mut expected, &arg) {
        options.clone_from(arg);
    }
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

#[proptest]
fn toggled_output_switches_each_time(toggles: u8) {
    let mut engine = engine();
    for i in 0..toggles % 8 {
        engine.toggle_output();
        prop_assert_eq!(engine.output_enabled(), i % 2 == 1);
        prop_assert_eq!(stroke(&mut engine, "KAT").is_empty(), i % 2 == 0);
    }
}

/// Returns the device keys of a chord, by their names in [`KEY_NAMES`](plover_hid::KEY_NAMES).
fn held(keys: &[&str]) -> Bitmask {
    Bitmask(
        (0..64)
            .filter(|&bit| key_name(bit).is_some_and(|key| keys.contains(&key)))
            .map(|bit| 1 << bit)
            .sum(),
    )
}

/// Returns the notation and the output of a chord that formed a stroke.
fn translated(command: Option<EngineCommand>) -> Option<(String, Vec<OutputCommand>)> {
    match command? {
        EngineCommand::Translated { stroke, output, .. } => Some((stroke, output)),
        command => panic!("unexpected event: {command:?}"),
    }
}

#[proptest]
fn chord_mode_decides_when_held_keys_translate(
    #[strategy(prop::sample::select(ChordMode::ALL.to_vec()))] before: ChordMode,
    #[strategy(prop::sample::select(ChordMode::ALL.to_vec()))] mode: ChordMode,
) {
    let mut engine = engine();
    engine.set_chord_mode(before);
    engine.set_chord_mode(mode);
    prop_assert_eq!(engine.chord_mode(), mode);

    let cat = Some((
        "KAT".to_string(),
        vec![OutputCommand::Text(" cat".to_string())],
    ));
    let mut update = |keys: &[&str]| translated(engine.update_keys(held(keys), Duration::ZERO));
    prop_assert_eq!(update(&["K-", "A-", "-T"]), None);
    let at_first_release = update(&["K-"]);
    let at_last_release = update(&[]);
    let expected = match mode {
        ChordMode::FirstUp => (cat, None),
        ChordMode::AllKeysUp | ChordMode::Arpeggiate => (None, cat),
    };
    prop_assert_eq!((at_first_release, at_last_release), expected);
}

#[proptest]
fn double_tapped_chords_type_again_only_with_repeat(on: bool) {
    let ms = Duration::from_millis;
    let mut engine = engine();
    engine.set_repeat(on.then_some(Repeat {
        delay: ms(200),
        interval: ms(30),
    }));
    let keys = held(&["K-", "A-", "-T"]);
    engine.update_keys(keys, ms(0));
    engine.update_keys(held(&[]), ms(10));
    engine.update_keys(keys, ms(20));
    let expected = on.then(|| {
        (
            "KAT".to_string(),
            vec![OutputCommand::Text(" cat".to_string())],
        )
    });
    prop_assert_eq!(translated(engine.update_repeat(ms(1000))), expected);
}

#[test]
fn chords_without_steno_keys_do_not_translate() {
    let mut engine = engine();
    engine.update_keys(Bitmask(1), Duration::ZERO);
    assert!(matches!(
        engine.update_keys(Bitmask(0), Duration::ZERO),
        Some(EngineCommand::NotTranslated(_))
    ));
}

#[proptest]
fn entry_fields_leave_the_dictionaries_as_loaded(
    #[strategy(prop::sample::select(vec![None, Some(EntryField::Outline), Some(EntryField::Text)]))]
    field: Option<EntryField>,
) {
    let mut engine = engine();
    engine.focus_entry(field);
    for &(steno, text) in ENTRIES {
        let outline = Outline(vec![steno.to_string()]);
        prop_assert_eq!(
            engine.dictionaries().get(&outline).map(|o| o.into_owned()),
            Some(Output::String(text.to_string()))
        );
    }
}

#[test]
fn disconnecting_drops_the_chord_in_progress() {
    let mut engine = engine();
    engine.set_chord_mode(ChordMode::AllKeysUp);
    engine.update_keys(held(&["K-", "A-", "-T"]), Duration::ZERO);
    engine.disconnect();
    assert!(engine.update_keys(held(&[]), Duration::ZERO).is_none());
}

#[test]
fn commands_after_a_suspend_in_the_same_stroke_stay_silent() {
    let mut engine = engine();
    engine.add_entry(
        0,
        Outline(vec!["PWAT".to_owned()]),
        Output::String(
            "{PLOVER:lookup}{PLOVER:suspend}{PLOVER:add_translation}{PLOVER:quit}".to_owned(),
        ),
    );
    let requests = stroke(&mut engine, "PWAT")
        .iter()
        .filter_map(EngineRequest::of)
        .collect::<Vec<_>>();
    assert_eq!(requests, [EngineRequest::Lookup, EngineRequest::Quit]);
    assert!(!engine.output_enabled());
}

#[test]
fn suggestions_list_the_longest_phrase_first() {
    let mut engine = engine();
    for (steno, text) in [
        ("KAT/TKOG", "cat dog"),
        ("TKO*G", "dog"),
        ("KA*T", "{^cat}"),
    ] {
        engine.add_entry(
            0,
            Outline(steno.split('/').map(str::to_owned).collect()),
            Output::String(text.to_owned()),
        );
    }
    assert!(engine.suggest().is_empty());
    stroke(&mut engine, "KA*T");
    stroke(&mut engine, "TKOG");
    let found = engine
        .suggest()
        .into_iter()
        .map(|s| {
            let outlines = s.outlines.iter().map(ToString::to_string);
            (s.text, outlines.collect::<Vec<_>>().join(" "))
        })
        .collect::<Vec<_>>();
    let expected = [("cat dog", "KAT/TKOG"), ("dog", "TKOG TKO*G")];
    assert_eq!(found, expected.map(|(t, o)| (t.to_owned(), o.to_owned())));

    stroke(&mut engine, "PWAT");
    let unknown = &engine.suggest()[0];
    assert_eq!((unknown.text.as_str(), unknown.outlines.len()), ("PWAT", 0));
}

#[test]
fn new_entries_start_with_the_last_stroke_or_word() {
    let mut engine = engine();
    assert_eq!(engine.last_entry(), None);
    stroke(&mut engine, "TKOG");
    let dog = Some((EntryField::Text, "dog".to_owned()));
    assert_eq!(engine.last_entry(), dog);
    stroke(&mut engine, "PWAT");
    let raw = Some((EntryField::Outline, "PWAT".to_owned()));
    assert_eq!(engine.last_entry(), raw);
    stroke(&mut engine, "*");
    assert_eq!(engine.last_entry(), dog);
}

/// Checks that a lookup finds an outline by its text just when it finds the text by its outline.
#[proptest]
fn lookups_by_outline_and_by_text_agree(
    #[strategy(prop::sample::select(ENTRIES))] entry: (&'static str, &'static str),
    field: bool,
) {
    let mut engine = engine();
    // The focus filters the dictionaries for strokes, not for lookups.
    engine.focus_entry(field.then_some(EntryField::Outline));
    let by_outline = engine.look_up(EntryField::Outline, entry.0);
    prop_assert_eq!(by_outline.len(), 1);
    prop_assert_eq!(&by_outline[0].text, entry.1);
    let by_text = engine.look_up(EntryField::Text, &by_outline[0].text);
    let mut outlines = by_text.iter().flat_map(|s| &s.outlines);
    prop_assert!(outlines.any(|o| *o == by_outline[0].outlines[0]));
    for nothing in ["", "?", "STKPWHR/STKPWHR"] {
        prop_assert_eq!(engine.look_up(EntryField::Outline, nothing), []);
    }
}

#[test]
fn a_field_in_focus_leaves_format_options_to_the_text() {
    let text = |s: &str| OutputCommand::Text(s.to_owned());
    let mut engine = engine();
    engine.focus_entry(Some(EntryField::Outline));
    engine.set_format_options(FormatOptions {
        spaces_after: true,
        ..FormatOptions::default()
    });
    assert_eq!(stroke(&mut engine, "PWAT"), [text("PWAT")]);
    assert_eq!(stroke(&mut engine, "PWAT"), [text("/PWAT")]);
    engine.focus_entry(None);
    assert_eq!(stroke(&mut engine, "TKOG"), [text("dog ")]);
}

#[proptest]
fn entries_are_described_by_what_the_dictionaries_map(
    #[strategy(prop::option::of(Just(EntryField::Outline)))] field: Option<EntryField>,
) {
    let mut engine = engine();
    engine.add_entry(
        0,
        Outline(vec!["TKO*G".to_owned()]),
        Output::String("dog".to_owned()),
    );
    engine.focus_entry(field);
    for ((outline, text), (outline_info, text_info)) in [
        (("", " "), ("", "")),
        (("XYZ", ""), ("", "")),
        (
            (" TKOG ", " dog "),
            ("TKOG maps to dog", "dog is mapped to: TKO*G, TKOG"),
        ),
        (
            ("PWAT KAT", "bat"),
            (
                "PWAT/KAT is not mapped in any dictionary",
                "bat is not in the dictionary",
            ),
        ),
    ] {
        prop_assert_eq!(
            engine.describe_entry(outline, text),
            (outline_info.to_owned(), text_info.to_owned())
        );
    }
}

#[proptest]
fn undo_levels_hold_in_fields_and_in_the_text(
    #[strategy(1..5usize)] levels: usize,
    #[strategy(prop::sample::select(vec![None, Some(EntryField::Outline), Some(EntryField::Text)]))]
    field: Option<EntryField>,
    set_in_field: bool,
) {
    let mut engine = engine();
    if set_in_field {
        engine.focus_entry(field);
    }
    engine.set_undo_levels(levels);
    engine.focus_entry(field);
    for field in [field, None] {
        for _ in 0..8 {
            stroke(&mut engine, "KAT");
        }
        let undone = (0..8).filter(|_| !stroke(&mut engine, "*").is_empty());
        prop_assert_eq!(undone.count(), levels, "{:?}", field);
        engine.focus_entry(None);
    }
}

/// Returns the strokes and disconnections that [`Engine::poll`] reports.
fn polled(engine: &mut Engine) -> Vec<String> {
    engine
        .poll()
        .into_iter()
        .map(|command| match command {
            EngineCommand::Translated { stroke, .. } => stroke,
            EngineCommand::NotTranslated(_) => "?".to_owned(),
            EngineCommand::Disconnected(device) => format!("disconnected {}", device.path),
        })
        .collect()
}

/// Returns the keys of a device by their names.
fn keys(names: &[&str]) -> Bitmask {
    Bitmask(names.iter().map(|n| 1 << key_bit(n).unwrap()).sum())
}

#[test]
fn polls_key_states_and_whole_chords() {
    let mut engine = engine();
    let (events, link) = DeviceLink::new(hid("a"));
    assert!(polled(&mut engine).is_empty());
    engine.attach(link);
    events.send(DeviceEvent::Keys(keys(&["K-", "A-"])));
    assert!(polled(&mut engine).is_empty());
    events.send(DeviceEvent::Keys(keys(&["K-"])));
    events.send(DeviceEvent::Chord(keys(&["K-", "A-", "-T"])));
    events.send(DeviceEvent::Chord(keys(&["X1"])));
    assert_eq!(polled(&mut engine), ["KA", "KAT", "?"]);

    events.send(DeviceEvent::Disconnected);
    events.send(DeviceEvent::Chord(keys(&["K-"])));
    assert_eq!(polled(&mut engine), ["disconnected a"]);
    assert!(polled(&mut engine).is_empty());
    assert!(!events.is_alive());
}

/// Returns a Plover HID device by its path.
fn hid(path: &str) -> DeviceInfo {
    DeviceInfo {
        machine: Machine::PloverHid,
        name: "same name".to_owned(),
        path: path.to_owned(),
    }
}

/// Checks that chords in progress on several devices do not mix, whatever the order of their
/// events.
#[proptest]
fn each_device_has_its_own_chords(
    #[strategy(prop::sample::select(&ChordMode::ALL))] mode: ChordMode,
    #[strategy(prop::collection::vec((0..3usize, 0..64u64), 0..40))] steps: Vec<(usize, u64)>,
) {
    let mut engine = engine();
    engine.set_chord_mode(mode);
    let senders = [hid("a"), hid("b"), DeviceInfo::keyboard()].map(|device| {
        let (events, link) = DeviceLink::new(device.clone());
        engine.attach(link);
        (device.machine, events)
    });
    let mut alone = [(); 3].map(|()| ChordDetector::new(mode));
    for (i, bits) in steps {
        let (machine, events) = &senders[i];
        let held = (0..64)
            .filter(|&bit| engine.device_keys(*machine).get(bit).is_some())
            .enumerate()
            .filter(|(n, _)| *n < 6 && bits & (1 << n) != 0)
            .fold(0, |held, (_, bit)| held | 1 << bit);
        events.send(DeviceEvent::Keys(Bitmask(held)));
        let chord = alone[i].update(held, Duration::ZERO);
        prop_assert_eq!(polled(&mut engine).len(), usize::from(chord.is_some()));
        if let Some(chord) = chord {
            prop_assert_eq!(engine.last_keys(), Some((*machine, chord)));
        }
    }
}

/// Something that happens to the devices of [`every_device_to_read_is_connected`].
#[derive(Debug, Clone)]
enum DeviceStep {
    /// A device is plugged in, or unplugged.
    Plug(usize),
    /// A device cannot be opened anymore, or can again.
    Break(usize),
    /// The user picks which devices to read: Plover HID, a serial [`Machine`], the keyboard, and
    /// each serial port.
    Pick((bool, bool, bool), [bool; 2]),
    /// The engine looks for devices.
    Connect,
    /// The engine drops its devices.
    Disconnect,
}

/// Checks that the engine reads the devices that are plugged in and to be read, each once, and that
/// it reports each change once.
#[proptest]
fn every_device_to_read_is_connected(
    #[strategy(prop::collection::vec(prop_oneof![
        (0..5usize).prop_map(DeviceStep::Plug),
        (0..5usize).prop_map(DeviceStep::Break),
        any::<((bool, bool, bool), [bool; 2])>().prop_map(|(kinds, ports)| DeviceStep::Pick(kinds, ports)),
        Just(DeviceStep::Connect),
        Just(DeviceStep::Connect),
        Just(DeviceStep::Disconnect),
    ], 0..40))]
    steps: Vec<DeviceStep>,
) {
    let all = [
        hid("a"),
        hid("b"),
        DeviceInfo::keyboard(),
        DeviceInfo::serial_port(Machine::GeminiPr, "c"),
        DeviceInfo::serial_port(Machine::GeminiPr, "d"),
    ];
    let mut engine = engine();
    let mut plugged = [false, false, true, false, false];
    let mut broken = [false; 5];
    let mut senders = [(); 5].map(|()| None::<EventSender>);
    for step in steps.into_iter().chain([DeviceStep::Connect]) {
        let read = |engine: &Engine, i: usize| engine.inputs().has(&all[i]);
        match step {
            // The keyboard is always there.
            DeviceStep::Plug(2) => {}
            DeviceStep::Plug(i) => {
                plugged[i] = !plugged[i];
                if !plugged[i]
                    && let Some(events) = senders[i].take()
                {
                    events.send(DeviceEvent::Disconnected);
                    let gone = format!("disconnected {}", all[i].path);
                    prop_assert_eq!(polled(&mut engine), [gone]);
                }
            }
            DeviceStep::Break(i) => broken[i] = !broken[i],
            DeviceStep::Pick((plover_hid, gemini_pr, keyboard), ports) => {
                let ports = ["c", "d"].into_iter().zip(ports).filter(|(_, on)| *on);
                engine.set_inputs(Inputs {
                    plover_hid,
                    serial: gemini_pr.then_some(Machine::GeminiPr),
                    keyboard,
                    serial_ports: ports.map(|(port, _)| port.to_owned()).collect(),
                    baud_rate: None,
                });
                let mut gone = Vec::new();
                for (i, sender) in senders.iter_mut().enumerate() {
                    if sender.is_some() && !read(&engine, i) {
                        *sender = None;
                        gone.push(format!("disconnected {}", all[i].path));
                    }
                }
                let mut reported = polled(&mut engine);
                reported.sort_unstable();
                gone.sort_unstable();
                prop_assert_eq!(reported, gone);
            }
            DeviceStep::Connect => {
                let index = |device: &DeviceInfo| all.iter().position(|d| d == device).unwrap();
                let refused = |device: &DeviceInfo| match index(device) {
                    i if !plugged[i] => Some(ConnectError::NotFound),
                    i if broken[i] => Some(ConnectError::Failed(device.path.clone())),
                    _ => None,
                };
                let found = || {
                    let found = (0..5).filter(|&i| plugged[i]).map(|i| all[i].clone());
                    found.collect::<Vec<_>>()
                };
                let mut opened = Vec::new();
                let news = engine.connect_among(found(), |device| {
                    if let Some(e) = refused(device) {
                        return Err(e);
                    }
                    let (events, link) = DeviceLink::new(device.clone());
                    let sender = senders[index(device)].replace(events);
                    assert!(sender.is_none(), "{device} opened twice");
                    opened.push(device.clone());
                    Ok(link)
                });
                let connected = news.into_iter().filter_map(Result::ok).collect::<Vec<_>>();
                prop_assert_eq!(connected, opened);
                for (i, device) in all.iter().enumerate() {
                    let mut states = engine.devices().iter().filter(|d| d.device == *device);
                    let state = states.next().map(|d| &d.state);
                    prop_assert!(states.next().is_none(), "listed twice");
                    let expected = match (read(&engine, i), senders[i].is_some()) {
                        (_, true) if i > 2 => Some(DeviceState::Silent),
                        (_, true) => Some(DeviceState::Connected),
                        (false, false) => plugged[i].then_some(DeviceState::Off),
                        (true, false) if plugged[i] => Some(DeviceState::Failed(
                            ConnectError::Failed(device.path.clone()),
                        )),
                        (true, false) => {
                            let named = engine.inputs().serial_ports.contains(&device.path);
                            (i > 2 && named).then_some(DeviceState::Missing)
                        }
                    };
                    prop_assert_eq!(state, expected.as_ref(), "{}", device);
                }
                let again = engine.connect_among(found(), |device| match refused(device) {
                    Some(e) => Err(e),
                    None => panic!("{device} opened twice"),
                });
                prop_assert_eq!(again, [], "reported twice");
            }
            DeviceStep::Disconnect => {
                engine.disconnect();
                let gone = senders.iter_mut().filter_map(Option::take).count();
                prop_assert_eq!(polled(&mut engine).len(), gone);
                prop_assert_eq!(engine.devices(), []);
            }
        }
    }
}

#[test]
fn a_new_speed_opens_only_the_serial_ports_again() {
    let mut engine = engine();
    let inputs = |baud_rate| Inputs {
        serial: Some(Machine::TxBolt),
        baud_rate: std::num::NonZeroU32::new(baud_rate),
        ..Inputs::default()
    };
    engine.set_inputs(inputs(9600));
    let port = DeviceInfo::serial_port(Machine::TxBolt, "b");
    let senders = [hid("a"), port].map(|device| {
        let (events, link) = DeviceLink::new(device);
        engine.attach(link);
        events
    });
    engine.set_inputs(inputs(9600));
    assert!(polled(&mut engine).is_empty());
    engine.set_inputs(inputs(19200));
    assert_eq!(polled(&mut engine), ["disconnected b"]);
    assert_eq!(senders.map(|events| events.is_alive()), [true, false]);
}

#[test]
fn a_serial_port_counts_as_a_keyboard_once_it_strokes() {
    let mut engine = engine();
    let port = DeviceInfo::serial_port(Machine::GeminiPr, "a");
    engine.set_inputs(Inputs {
        serial: Some(Machine::GeminiPr),
        ..Inputs::default()
    });
    let (events, link) = DeviceLink::new(port.clone());
    let mut link = Some(link);
    let news = engine.connect_among(vec![port.clone()], |_| Ok(link.take().unwrap()));
    assert_eq!(news, [Ok(port)]);
    let state = |engine: &Engine| engine.devices().last().unwrap().state.clone();
    assert_eq!(state(&engine), DeviceState::Silent);
    let k = Machine::GeminiPr.key_bit("K-").unwrap();
    events.send(DeviceEvent::Chord(Bitmask(1 << k)));
    assert_eq!(polled(&mut engine), ["K"]);
    assert_eq!(state(&engine), DeviceState::Connected);
}

#[test]
fn a_device_that_connects_leaves_the_text_and_the_other_devices() {
    let mut engine = engine();
    let connect = |engine: &mut Engine, path| {
        let (events, link) = DeviceLink::new(hid(path));
        engine.attach(link);
        events
    };
    let a = connect(&mut engine, "a");
    a.send(DeviceEvent::Chord(keys(&["K-", "A-", "-T"])));
    a.send(DeviceEvent::Keys(keys(&["K-"])));
    assert_eq!(polled(&mut engine), ["KAT"]);
    let b = connect(&mut engine, "b");
    b.send(DeviceEvent::Chord(keys(&["*1"])));
    b.send(DeviceEvent::Disconnected);
    a.send(DeviceEvent::Keys(keys(&[])));
    assert_eq!(polled(&mut engine), ["K", "*", "disconnected b"]);
    let undone = engine.translator.translations().len();
    assert_eq!(undone, 1, "`*` erased `K` and left `KAT`");
}

#[test]
fn keys_reach_other_applications_only_while_output_is_suspended() {
    let mut engine = engine();
    let suppressed = |engine: &Engine| {
        engine
            .keyboard
            .suppress
            .load(std::sync::atomic::Ordering::Relaxed)
    };
    let arpeggiates = |engine: &Engine| {
        engine
            .keyboard
            .arpeggiate
            .load(std::sync::atomic::Ordering::Relaxed)
    };
    for mode in ChordMode::ALL {
        engine.set_chord_mode(mode);
        assert_eq!(arpeggiates(&engine), mode == ChordMode::Arpeggiate);
    }
    assert!(suppressed(&engine));
    stroke(&mut engine, "SUS");
    assert!(!suppressed(&engine));
    stroke(&mut engine, "RE");
    assert!(suppressed(&engine));
}

#[test]
fn commands_from_outside_run_while_output_is_suspended() {
    let mut engine = engine();
    assert_eq!(engine.run_command("SUSPEND"), None);
    assert!(!engine.output_enabled());
    assert_eq!(engine.run_command("lookup"), Some(EngineRequest::Lookup));
    assert_eq!(engine.run_command("toggle"), None);
    assert!(engine.output_enabled());
    engine.set_output(false);
    assert_eq!(engine.run_command("resume"), None);
    assert!(engine.output_enabled());
    assert_eq!(engine.run_command("none:1"), None);
}

#[test]
fn a_keyboard_types_as_usual_without_a_system() {
    let suppressed = |engine: &Engine| {
        let suppress = &engine.keyboard.suppress;
        suppress.load(std::sync::atomic::Ordering::Relaxed)
    };
    let placeholder = || Box::new(crate::model::systems::data::DataSystem::placeholder());
    let mut engine = Engine::new(placeholder(), ChordMode::default());
    assert!(!suppressed(&engine));
    engine.toggle_output();
    engine.toggle_output();
    assert!(!suppressed(&engine));
    engine.set_system(self::engine().system, Dictionaries::default());
    assert!(suppressed(&engine));
    engine.set_system(placeholder(), Dictionaries::default());
    assert!(!suppressed(&engine));
}
