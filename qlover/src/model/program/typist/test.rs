use proptest::prelude::*;
use serde_json::json;
use test_strategy::proptest;

use crate::model::{
    formatting::OutputCommand,
    program::{Typist, test::Fake},
};

/// Returns the text that commands leave after a text.
fn apply(text: &str, commands: &[OutputCommand]) -> String {
    let mut chars = text.chars().collect::<Vec<_>>();
    for command in commands {
        match command {
            OutputCommand::Backspace(n) => chars.truncate(chars.len().checked_sub(*n).unwrap()),
            OutputCommand::Text(s) | OutputCommand::Type(s) => chars.extend(s.chars()),
            OutputCommand::KeyCombo(_) | OutputCommand::Command(_) | OutputCommand::Action(_) => {
                chars.push('|');
            }
        }
    }
    chars.into_iter().collect()
}

/// Checks that the typed text is the text without what is held back, whatever the mode.
#[proptest]
fn only_the_held_text_is_missing(
    #[strategy(prop::collection::vec((any::<bool>(), 0..3usize, "[at]{0,3}", any::<bool>()), 0..12))]
    strokes: Vec<(bool, usize, String, bool)>,
) {
    let program = Fake::default();
    let mut typist = Typist::default();
    let (mut text, mut typed) = (String::new(), String::new());
    for (mode, erased, added, press) in strokes {
        // A key ends the text that can be erased.
        let since_key = text.rsplit('|').next().unwrap().len();
        let mut commands = vec![
            OutputCommand::Backspace(erased.min(since_key)),
            OutputCommand::Text(added),
        ];
        if press {
            commands.push(OutputCommand::KeyCombo("Return".to_owned()));
        }
        text = apply(&text, &commands);
        typed = apply(&typed, &typist.render(&program, &json!(mode), commands));
        prop_assert_eq!(format!("{typed}{}", typist.held()), text.clone());
        prop_assert!(matches!(typist.held(), "" | "t"));
    }
}
