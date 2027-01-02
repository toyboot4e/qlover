use proptest::prelude::*;
use test_strategy::proptest;

use super::CommandError;
use crate::{
    config::{Setting, SpacePlacement, SystemSource, test::setting},
    input::Machine,
};

/// Writes a setting as an option of a command, or `None` for one without a value, or with a list,
/// which commands cannot write.
fn option(setting: &Setting) -> Option<String> {
    let value = match setting.to_toml()? {
        toml_edit::Value::String(s) => {
            let text = s.value().replace('\\', "\\\\").replace('\'', "\\'");
            format!("'{text}'")
        }
        toml_edit::Value::Boolean(b) if *b.value() => "True".to_owned(),
        toml_edit::Value::Boolean(_) => "False".to_owned(),
        toml_edit::Value::Integer(n) => n.value().to_string(),
        toml_edit::Value::Array(_) => return None,
        value => unreachable!("{value}"),
    };
    Some(format!("'{}':{value}", setting.key()))
}

#[proptest]
fn commands_set_what_the_file_would(
    #[strategy(prop::collection::vec(setting(), 1..6))] settings: Vec<Setting>,
    #[strategy(prop::sample::select(&[",", " , ", ",\n"][..]))] comma: &'static str,
    trailing: bool,
) {
    let settings = settings
        .into_iter()
        .filter(|s| option(s).is_some())
        .collect::<Vec<_>>();
    prop_assume!(!settings.is_empty());
    let options = settings.iter().filter_map(option).collect::<Vec<_>>();
    let mut text = options.join(comma);
    if trailing {
        text.push(',');
    }
    prop_assert_eq!(Setting::from_command(&text), Ok(settings));
}

#[proptest]
fn any_text_is_read_or_refused(#[strategy("['a-z:,0-9TF\\\\ ]{0,24}")] text: String) {
    let _ = Setting::from_command(&text);
}

#[test]
fn options_of_plover_have_their_names_and_values() {
    let read = |text| Setting::from_command(text).unwrap();
    // The examples of Plover's `set_config`, but for the options that qlover lacks.
    assert_eq!(
        read("'start_attached':True,'start_capitalized':True"),
        [
            Setting::StartAttached(true),
            Setting::StartCapitalized(true)
        ]
    );
    assert_eq!(
        read(
            "'space_placement':'After Output','space_placement':'Before Output', \"time_between_key_presses\": 5"
        ),
        [
            Setting::SpacePlacement(SpacePlacement::After),
            Setting::SpacePlacement(SpacePlacement::Before),
            Setting::KeyDelayMs(5)
        ]
    );
    assert_eq!(
        read("'machine_type':'Gemini PR','machine_type':'Keyboard','machine_type':'Plover HID'"),
        [false, true, false].map(|on| Setting::Machine(Machine::Keyboard, on))
    );
    assert_eq!(
        read("'system_name':'Test Steno','system':'mine'"),
        ["Test Steno", "mine"].map(|s| Setting::System(SystemSource(s.into())))
    );
    assert_eq!(
        read("'enable_stroke_logging':True,'enable_translation_logging':False"),
        [Setting::LogStrokes(true), Setting::LogTranslations(false)]
    );
}

#[test]
fn invalid_commands_tell_why() {
    for text in [
        "",
        "start_attached:True",
        "'start_attached'",
        "'start_attached':yes",
        "'start_attached':True 'undo_levels':1",
        "'start_attached:True",
        "1:2",
    ] {
        let read = Setting::from_command(text);
        assert!(matches!(read, Err(CommandError::Syntax(_))), "{text}");
    }
    for text in [
        "'translation_frame_opacity':100",
        "'undo_levels':0",
        "'undo_levels':'many'",
        "'machine_type':'Treal'",
        "'log_file':'other.log'",
    ] {
        let read = Setting::from_command(text);
        assert!(
            matches!(read, Err(CommandError::Invalid { .. })),
            "{text}: {read:?}"
        );
    }
}
