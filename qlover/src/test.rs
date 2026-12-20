use std::{path::Path, process::Command, sync::LazyLock};

use proptest::prelude::*;
use rustc_hash::FxHashMap;
use serde_json::Value;
use test_strategy::proptest;

use crate::{
    Engine,
    input::chord::ChordMode,
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        formatting::OutputCommand,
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
