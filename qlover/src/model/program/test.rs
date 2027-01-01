use std::sync::{Arc, Mutex};

use proptest::prelude::*;
use serde_json::{Value, json};
use test_strategy::proptest;

use super::{Keys, Program, RenderReply, RenderRequest, StrokeReply, StrokeRequest};
use crate::{
    Engine, EntryField,
    input::chord::ChordMode,
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        formatting::OutputCommand,
        systems::test::{english, other},
    },
};

/// Program that writes strokes in lowercase, and rewrites its own text.
///
/// Its state is the text that it wrote in a row, and its mode is whether it types by keys. It holds
/// back a `t` at the end.
#[derive(Debug, Default)]
pub(crate) struct Fake {
    /// Requests so far.
    requests: Mutex<Vec<StrokeRequest>>,
}

impl Program for Fake {
    fn translate(&self, request: &StrokeRequest) -> Option<StrokeReply> {
        self.requests.lock().unwrap().push(request.clone());
        let before = request.state.as_str().filter(|_| request.continues);
        let before = before.unwrap_or_default();
        let output = |output: &str| {
            Some(StrokeReply {
                output: Some(output.to_owned()),
                ..StrokeReply::default()
            })
        };
        match request.stroke.as_str() {
            "-Z" => None,
            "-G" => output("=undo"),
            "-B" => output("=repeat_last_stroke"),
            "-R" => output("{#Return}"),
            "-T" => Some(StrokeReply {
                mode: Some(json!(request.mode != json!(true))),
                ..StrokeReply::default()
            }),
            "-D" => {
                let kept = before.chars().count().saturating_sub(1);
                let kept = before.chars().take(kept).collect::<String>();
                Some(StrokeReply {
                    output: Some(format!("{{:erase:{}}}{{^dd^}}", before.len().min(1))),
                    state: json!(kept + "dd"),
                    mode: None,
                })
            }
            stroke => {
                let text = stroke.replace('-', "").to_lowercase();
                Some(StrokeReply {
                    output: Some(format!("{{^{text}^}}")),
                    state: json!(format!("{before}{text}")),
                    mode: None,
                })
            }
        }
    }

    fn render(&self, request: &RenderRequest) -> Option<RenderReply> {
        if request.mode != json!(true) {
            return None;
        }
        let held = usize::from(!request.end && request.text.ends_with('t'));
        let typed = &request.text[..request.text.len() - held];
        Some(RenderReply {
            keys: vec![Keys::Type(typed.to_owned())],
            held,
        })
    }

    fn look_up(&self, text: &str) -> Vec<Outline> {
        vec![Outline(vec![text.to_uppercase()])]
    }
}

/// Strokes that the dictionary of [`engine`] translates, but the program does not get to.
const OF_DICTIONARY: &[&str] = &["KAT", "TKOG"];

/// Strokes of the program that write.
const OF_PROGRAM: &[&str] = &["A", "PHAT", "-D", "-R"];

/// Strokes that change no text by themselves.
const OTHERS: &[&str] = &["-Z", "-G", "-B", "-T", "*"];

/// Creates an [`Engine`] with a [`Fake`] program and a dictionary.
fn engine() -> (Engine, Arc<Fake>) {
    let program = Arc::new(Fake::default());
    let system = english().with_program(Arc::<Fake>::clone(&program));
    let mut engine = Engine::new(Box::new(system), ChordMode::FirstUp);
    let entries = [("KAT", "cat"), ("TKOG", "{^dog}")];
    let entries = entries.map(|(k, v)| (Outline(vec![k.to_owned()]), Output::String(v.to_owned())));
    engine.dicts = Dictionaries {
        stack: vec![StenoDictionary::new(entries.into_iter().collect())],
    };
    (engine, program)
}

/// Strokes and returns the text edits before and after the program renders them.
fn stroke(engine: &mut Engine, steno: &str) -> [Vec<OutputCommand>; 2] {
    let stroke = engine.system.keyboard().parse_stroke(steno).unwrap();
    match engine.report_stroke(stroke) {
        crate::EngineCommand::Translated {
            output,
            translation,
            ..
        } => [translation, output],
        other => panic!("{other:?}"),
    }
}

/// Applies edits to a text.
fn apply(text: &mut String, commands: &[OutputCommand]) {
    for command in commands {
        match command {
            OutputCommand::Backspace(n) => {
                let len = text.chars().count();
                assert!(*n <= len, "{n} backspaces after {text:?}");
                *text = text.chars().take(len - n).collect();
            }
            OutputCommand::Text(s) | OutputCommand::Type(s) => text.push_str(s),
            OutputCommand::KeyCombo(_) | OutputCommand::Command(_) | OutputCommand::Action(_) => {}
        }
    }
}

fn strokes() -> impl Strategy<Value = Vec<&'static str>> {
    let all = [OF_DICTIONARY, OF_PROGRAM, OTHERS].concat();
    prop::collection::vec(prop::sample::select(all), 0..=25)
}

/// Checks that the text before the cursor is that of the state when the program continues it, also
/// after an undo, and that dictionaries come first.
#[proptest]
fn the_state_describes_the_text_before_the_cursor(
    #[strategy(strokes())] strokes: Vec<&'static str>,
) {
    let (mut engine, program) = engine();
    let mut text = String::new();
    for steno in strokes {
        let before = text.clone();
        let [translation, _] = stroke(&mut engine, steno);
        apply(&mut text, &translation);
        for request in std::mem::take(&mut *program.requests.lock().unwrap()) {
            prop_assert!(!OF_DICTIONARY.contains(&request.stroke.as_str()));
            if request.continues && !request.state.is_null() {
                prop_assert!(before.ends_with(request.state.as_str().unwrap()));
            }
            prop_assert!(request.undoable || before.is_empty());
        }
    }
}

/// Checks that undo takes back a stroke of the program with its state, but not its mode.
#[proptest]
fn undo_restores_the_state(
    #[strategy(strokes())] strokes: Vec<&'static str>,
    #[strategy(prop::sample::select(&["A", "PHAT", "-D", "KAT"][..]))] undone: &'static str,
) {
    let (mut engine, program) = engine();
    let mut text = String::new();
    for steno in strokes {
        apply(&mut text, &stroke(&mut engine, steno)[0]);
    }
    let probe = |engine: &mut Engine| {
        program.requests.lock().unwrap().clear();
        stroke(engine, "-B");
        program.requests.lock().unwrap().pop().unwrap()
    };
    let (before, request) = (text.clone(), probe(&mut engine));
    for steno in [undone, "-T", "-G"] {
        apply(&mut text, &stroke(&mut engine, steno)[0]);
    }
    let after = probe(&mut engine);
    prop_assert_eq!(&text, &before);
    prop_assert_ne!(&after.mode, &request.mode);
    prop_assert_eq!(
        StrokeRequest {
            mode: request.mode.clone(),
            ..after
        },
        request
    );
}

/// Checks that what the program types is the text, but for what it holds back.
#[proptest]
fn rendered_output_types_the_text(#[strategy(strokes())] strokes: Vec<&'static str>) {
    let (mut engine, _) = engine();
    let (mut text, mut typed) = (String::new(), String::new());
    for steno in strokes {
        let [translation, output] = stroke(&mut engine, steno);
        apply(&mut text, &translation);
        apply(&mut typed, &output);
        let held = text.strip_prefix(&typed);
        prop_assert!(matches!(held, Some("" | "t")), "{text:?} {typed:?}");
        let presses = |c: &OutputCommand| matches!(c, OutputCommand::KeyCombo(_));
        if output.last().is_some_and(presses) {
            prop_assert_eq!(&typed, &text);
        }
    }
}

/// Checks that suspending output or using a field leaves what the program holds back.
#[proptest]
fn held_text_survives_other_text(of_field: bool, #[strategy(strokes())] others: Vec<&'static str>) {
    let (mut engine, _) = engine();
    let mut typed = String::new();
    for steno in ["-T", "PHAT"] {
        apply(&mut typed, &stroke(&mut engine, steno)[1]);
    }
    prop_assert_eq!(&typed, "pha");
    if of_field {
        engine.focus_entry(Some(EntryField::Text));
    } else {
        engine.set_output(false);
    }
    for steno in others {
        let [_, output] = stroke(&mut engine, steno);
        prop_assert!(of_field || output.is_empty());
    }
    engine.focus_entry(None);
    engine.set_output(true);
    apply(&mut typed, &stroke(&mut engine, "A")[1]);
    prop_assert_eq!(typed, "phata");
}

#[test]
fn an_outline_field_takes_only_undo_and_keys_of_the_program() {
    let (mut engine, _) = engine();
    engine.focus_entry(Some(EntryField::Outline));
    let mut text = String::new();
    for steno in ["A", "-T", "PHAT", "-G"] {
        apply(&mut text, &stroke(&mut engine, steno)[1]);
    }
    assert_eq!(text, "A/-T");
    assert_eq!(
        stroke(&mut engine, "-R")[1],
        [OutputCommand::KeyCombo("Return".to_owned())]
    );
}

#[test]
fn another_system_starts_without_the_mode() {
    let (mut engine, program) = engine();
    stroke(&mut engine, "-T");
    let system = other().with_program(Arc::<Fake>::clone(&program));
    engine.set_system(Box::new(system), Dictionaries::default());
    stroke(&mut engine, "A");
    assert_eq!(program.requests.lock().unwrap()[1].mode, Value::Null);
}

#[test]
fn looks_up_outlines_of_the_program() {
    let (engine, _) = engine();
    let found = engine.look_up(EntryField::Text, " ab ");
    assert_eq!(found.last().unwrap().outlines[0].to_string(), "AB");
    assert!(engine.look_up(EntryField::Text, " ").is_empty());
    assert_eq!(
        engine.describe_entry("", "cat").1,
        "cat is mapped to: KAT, CAT"
    );
}
