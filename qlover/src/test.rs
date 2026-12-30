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
        chord::{ChordMode, Repeat},
        plover_hid::{Bitmask, key_bit, key_name},
        {DeviceEvent, DeviceInfo, DeviceLink, Machine, MachineConfig},
    },
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        formatting::{FormatOptions, OutputCommand},
        systems::test::english,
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
            EngineCommand::Disconnected => "disconnected".to_owned(),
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
    let (events, link) = DeviceLink::new(DeviceInfo::keyboard());
    assert!(polled(&mut engine).is_empty());
    engine.attach(link);
    assert_eq!(engine.device(), Some(&DeviceInfo::keyboard()));
    events.send(DeviceEvent::Keys(keys(&["K-", "A-"])));
    assert!(polled(&mut engine).is_empty());
    events.send(DeviceEvent::Keys(keys(&["K-"])));
    events.send(DeviceEvent::Chord(keys(&["K-", "A-", "-T"])));
    events.send(DeviceEvent::Chord(keys(&["X1"])));
    assert_eq!(polled(&mut engine), ["KA", "KAT", "?"]);

    events.send(DeviceEvent::Disconnected);
    events.send(DeviceEvent::Chord(keys(&["K-"])));
    assert_eq!(polled(&mut engine), ["disconnected"]);
    assert!(polled(&mut engine).is_empty());
    assert!(!events.is_alive());
    assert_eq!(engine.device(), None);
}

#[test]
fn another_machine_drops_the_device() {
    let config = |machine| MachineConfig {
        machine,
        serial_port: None,
    };
    let mut engine = engine();
    engine.set_machine(config(Machine::Keyboard));
    assert!(polled(&mut engine).is_empty());

    let (events, link) = DeviceLink::new(DeviceInfo::keyboard());
    engine.attach(link);
    engine.set_machine(config(Machine::Keyboard));
    assert!(events.is_alive());
    assert!(polled(&mut engine).is_empty());

    engine.set_machine(config(Machine::GeminiPr));
    assert_eq!(engine.machine().machine, Machine::GeminiPr);
    assert!(!events.is_alive());
    assert_eq!(polled(&mut engine), ["disconnected"]);
    assert!(polled(&mut engine).is_empty());

    let (_events, link) = DeviceLink::new(DeviceInfo::keyboard());
    engine.attach(link);
    engine.set_machine(config(Machine::PloverHid));
    let (_events, link) = DeviceLink::new(DeviceInfo::keyboard());
    engine.attach(link);
    assert!(polled(&mut engine).is_empty());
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
