use std::collections::BTreeMap;

use serde::Deserialize;

use super::*;

#[derive(Debug, Deserialize)]
struct File {
    actions: BTreeMap<String, ActionConfig>,
}

/// Reads the action `a` of a TOML value.
fn read(value: &str) -> Result<ActionConfig, String> {
    let file = toml::from_str::<File>(&format!("[actions]\na = {value}"));
    file.map(|mut file| file.actions.remove("a").unwrap())
        .map_err(|e| e.message().to_owned())
}

#[test]
fn actions_are_keys_or_programs_on_every_platform_or_each() {
    let cases = [
        (r#""Hangul""#, ActionConfig::Keys("Hangul".into())),
        (
            r#"{ linux = "Hangul", macos = "control(Eisu_toggle)" }"#,
            ActionConfig::PerPlatformKeys(PerPlatform {
                linux: Some("Hangul".into()),
                windows: None,
                macos: Some("control(Eisu_toggle)".into()),
            }),
        ),
        (
            r#"{ run = ["fcitx5-remote", "-o"] }"#,
            ActionConfig::Run(vec!["fcitx5-remote".into(), "-o".into()]),
        ),
        (
            r#"{ run = { windows = ["a.exe"] } }"#,
            ActionConfig::PerPlatformRun(PerPlatform {
                linux: None,
                windows: Some(vec!["a.exe".into()]),
                macos: None,
            }),
        ),
    ];
    for (value, expected) in cases {
        assert_eq!(read(value), Ok(expected), "{value}");
    }
}

#[test]
fn invalid_actions_tell_what_is_wrong() {
    let cases = [
        (r#"{ bsd = "a" }"#, "unknown platform \"bsd\""),
        (r#"{ linux = 1 }"#, "linux: keys are a key combination"),
        (r#"{ run = [] }"#, "a program is not an empty array"),
        (r#"{ run = "ls" }"#, "a program is an array"),
        (r#"{ run = [1] }"#, "are strings"),
        (
            r#"{ run = ["ls"], linux = "a" }"#,
            "a table with `run` has nothing else",
        ),
        (
            r#"{ run = { macos = [] } }"#,
            "macos: a program is not an empty array",
        ),
        ("1", "an action is a key combination"),
    ];
    for (value, expected) in cases {
        let error = read(value).unwrap_err();
        assert!(error.contains(expected), "{value}: {error}");
    }
}

/// Checks that the keys of every platform are checked, whichever platform runs.
#[test]
fn keys_of_every_platform_are_checked() {
    let unknown = |name: &str| Err(KeyComboError::UnknownKey(name.into()));
    assert_eq!(read(r#""Hangul""#).unwrap().check(), Ok(()));
    assert_eq!(read(r#""nokey""#).unwrap().check(), unknown("nokey"));
    let elsewhere = read(r#"{ linux = "a", windows = "a", macos = "nokey" }"#).unwrap();
    assert_eq!(elsewhere.check(), unknown("nokey"));
    assert_eq!(read(r#"{ run = ["nokey"] }"#).unwrap().check(), Ok(()));
}

#[test]
fn actions_do_what_the_running_platform_has() {
    use crate::output::{Key, Modifiers};

    let per_platform = PerPlatform {
        linux: Some("Hangul".to_owned()),
        windows: Some("Henkan".to_owned()),
        macos: Some("Hiragana".to_owned()),
    };
    let expected = if cfg!(target_os = "linux") {
        Key::Hangul
    } else if cfg!(windows) {
        Key::Henkan
    } else {
        Key::Hiragana
    };
    let action = ActionConfig::PerPlatformKeys(per_platform).action();
    assert_eq!(
        action,
        Some(Action::Keys(vec![(expected, Modifiers::empty())]))
    );

    let elsewhere = PerPlatform {
        linux: None,
        windows: None,
        macos: None,
    };
    assert_eq!(ActionConfig::PerPlatformRun(elsewhere).action(), None);
    assert_eq!(ActionConfig::Keys("nokey".into()).action(), None);
    let run = ActionConfig::Run(vec!["a".into()]);
    assert_eq!(run.action(), Some(Action::Run(vec!["a".into()])));
    assert!(run.runs());
    assert!(!ActionConfig::Keys("Hangul".into()).runs());
}
