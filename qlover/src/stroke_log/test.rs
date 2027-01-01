use std::{collections::BTreeSet, fs};

use proptest::prelude::*;
use test_strategy::proptest;

use super::{BACKUPS, LogOptions, StrokeLog, backup, save_paper_tape, stroke_line, translation};
use crate::{
    Engine, EngineCommand,
    input::{chord::ChordMode, plover_hid},
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        systems::{StenoSystem, test::english},
    },
};

/// Creates an engine with a dictionary entry.
fn engine(outline: &str, text: &str) -> Engine {
    let mut engine = Engine::new(Box::new(english()), ChordMode::FirstUp);
    let outline = Outline(outline.split('/').map(str::to_owned).collect());
    let entries = [(outline, Output::String(text.to_owned()))];
    engine.dicts = Dictionaries {
        stack: vec![StenoDictionary::new(entries.into_iter().collect())],
    };
    engine
}

#[test]
fn lines_are_those_of_plover() {
    let system = english();
    let layout = system.keyboard();
    let line = |steno| stroke_line(layout, layout.parse_stroke(steno).unwrap());
    // The expected lines are those of Plover's `Stroke` and `Translation`.
    assert_eq!(line("KAT"), "Stroke(KAT : ['K-', 'A-', '-T'])");
    assert_eq!(line("*"), "*Stroke(* : ['*'])");

    let mut engine = engine("KAT/KAT", "a \"b\"\n\\n c\\d");
    let stroke = layout.parse_stroke("KAT").unwrap();
    let (first, _) = engine.translate(stroke);
    assert_eq!(translation(&first.done[0]), "Translation(('KAT',) : None)");
    let (second, _) = engine.translate(stroke);
    assert_eq!(
        translation(&second.done[0]),
        r#"Translation(('KAT', 'KAT') : "a \"b\"\n\\n c\d")"#
    );
}

/// Checks that chords are logged as the options say, and that lines start with the time.
#[proptest]
fn chords_are_logged_as_the_options_say(strokes: bool, translations: bool) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("strokes.log");
    let mut engine = engine("KAT", "cat");
    engine.log.set_options(LogOptions {
        path: path.clone(),
        strokes,
        translations,
    });
    let key = |name| 1 << plover_hid::key_bit(name).unwrap();
    let mut names = Vec::new();
    for bits in [key("K-"), 0, key("-T"), 0] {
        let now = std::time::Duration::ZERO;
        let command = engine.update_keys(plover_hid::Bitmask(bits), now);
        if let Some(EngineCommand::Translated { stroke, .. }) = command {
            names.push(stroke);
        }
    }
    prop_assert!(!names.is_empty());
    let mut expected = Vec::new();
    for name in names {
        if strokes {
            expected.push(format!("Stroke({name} : "));
        }
        if translations {
            expected.push(format!("Translation(('{name}',) : None)"));
        }
    }
    if expected.is_empty() {
        prop_assert!(!path.exists());
        return Ok(());
    }
    let text = fs::read_to_string(&path).unwrap();
    prop_assert_eq!(text.lines().count(), expected.len());
    for (line, expected) in text.lines().zip(expected) {
        // Each line starts with a time such as `2026-01-31 12:34:56,789 `.
        let (time, message) = line.split_at(24);
        let shape = time.replace(|c: char| c.is_ascii_digit(), "0");
        prop_assert_eq!(shape, "0000-00-00 00:00:00,000 ");
        prop_assert!(message.starts_with(&expected), "{}", message);
    }
}

/// Checks that files stay under the limit unless a line alone exceeds it, that they are full before
/// another one starts, and that the newest lines remain in order.
#[proptest(cases = 32)]
fn full_files_make_room(
    #[strategy(1..60usize)] lines: usize,
    #[strategy(20..120usize)] max: usize,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("strokes.log");
    let mut log = StrokeLog::default();
    log.set_options(LogOptions {
        path: path.clone(),
        strokes: true,
        translations: false,
    });
    for i in 0..lines {
        log.write(&format!("line {i:02}"), max as u64).unwrap();
    }
    let mut found = Vec::new();
    let files = (1..=BACKUPS)
        .rev()
        .map(|n| backup(&path, n))
        .chain([path.clone()]);
    for file in files.filter(|f| f.exists()) {
        let text = fs::read_to_string(&file).unwrap();
        let line = "0000-00-00 00:00:00,000 line 00\n".len();
        prop_assert!(text.len() < max || text.len() == line);
        prop_assert!(!text.is_empty());
        prop_assert!(file == path || text.len() + line >= max);
        found.extend(text.lines().map(|l| l[24..].to_owned()));
    }
    let kept = found.len();
    let expected = (lines - kept..lines).map(|i| format!("line {i:02}"));
    prop_assert_eq!(found, expected.collect::<Vec<_>>());
    prop_assert!(kept == lines || fs::read_dir(dir.path()).unwrap().count() == BACKUPS + 1);
}

#[test]
fn a_log_that_cannot_be_written_stops() {
    let dir = tempfile::tempdir().unwrap();
    let options = LogOptions {
        path: dir.path().join("none/strokes.log"),
        strokes: true,
        translations: false,
    };
    let mut log = StrokeLog::default();
    log.set_options(options.clone());
    let system = english();
    let layout = system.keyboard();
    let stroke = layout.parse_stroke("KAT").unwrap();
    let mut write = || log.log(layout, stroke, &crate::model::translation::Diff::default());
    write();
    fs::create_dir(dir.path().join("none")).unwrap();
    write();
    assert!(!options.path.exists());
    let error = log.take_error().unwrap();
    assert!(error.starts_with("cannot log to "), "{error}");
    assert_eq!(log.take_error(), None);
    log.set_options(LogOptions {
        translations: true,
        ..options.clone()
    });
    log.log(layout, stroke, &crate::model::translation::Diff::default());
    assert!(options.path.exists());
}

#[test]
fn an_engine_tells_once_why_it_cannot_log() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("none/strokes.log");
    let mut engine = engine("KAT", "cat");
    engine.log.set_options(LogOptions {
        path: path.clone(),
        strokes: true,
        translations: false,
    });
    assert_eq!(engine.take_log_error(), None);
    for bits in [1 << plover_hid::key_bit("K-").unwrap(), 0] {
        engine.update_keys(plover_hid::Bitmask(bits), std::time::Duration::ZERO);
    }
    let error = engine.take_log_error().unwrap();
    assert!(error.contains(&path.display().to_string()), "{error}");
    assert_eq!(engine.take_log_error(), None);
}

#[test]
fn paper_tapes_are_saved_line_by_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = save_paper_tape(dir.path(), ["  K", "T  "]).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "  K\nT  \n");
    let name = path.file_name().unwrap().display().to_string();
    let characters = name.chars().collect::<BTreeSet<_>>();
    assert!(name.starts_with("steno-notes-") && !characters.contains(&':'));
}
