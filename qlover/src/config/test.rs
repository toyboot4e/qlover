use std::{fs, path::PathBuf};

use super::{Args, Config, ConfigError, DEFAULT_PROFILE, Profile};
use crate::{
    input::chord::ChordMode,
    model::{
        dictionary::{Outline, Output},
        systems::{StenoSystem, en::EnglishStenoSystem},
    },
};

/// Returns the path of a file in `testdata`.
fn testdata(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

/// Writes a configuration file into a new temporary directory.
fn write_config(text: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, text).unwrap();
    (dir, path)
}

fn outline(s: &str) -> Outline {
    Outline(s.split('/').map(str::to_owned).collect())
}

fn string(s: &str) -> Output {
    Output::String(s.to_owned())
}

#[test]
fn test_config_picks_its_default_profile() {
    let config = Config::load(Some(&testdata("config.toml"))).unwrap();
    assert_eq!(config.profile_name(None), "test");
    assert_eq!(config.profile_name(Some("all-keys-up")), "all-keys-up");
    let profile = config.profile("test").unwrap();
    assert_eq!(profile.chord_mode, ChordMode::FirstUp);
    assert_eq!(
        profile.dictionaries,
        [testdata("user.json"), testdata("main.json")]
    );
}

#[test]
fn test_dictionaries_load_with_the_first_taking_precedence() {
    let config = Config::load(Some(&testdata("config.toml"))).unwrap();
    let dicts = config
        .profile("test")
        .unwrap()
        .load_dictionaries(EnglishStenoSystem::new().keyboard())
        .unwrap();
    assert_eq!(dicts.get(&outline("KAT")), Some(&string("Cat")));
    assert_eq!(dicts.get(&outline("KAT/HROG")), Some(&string("catalog")));
    assert_eq!(dicts.get(&outline("HRO*FR")), Some(&string("qlover")));
    assert_eq!(dicts.get(&outline("STPH")), None);
    assert_eq!(dicts.get(&outline("#SH")), Some(&string("14")));
}

#[test]
fn numbers_dictionary_can_be_disabled() {
    let (_dir, path) = write_config("[profiles.default]\nnumbers = false\n");
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    assert!(!profile.numbers);
    let dicts = profile
        .load_dictionaries(EnglishStenoSystem::new().keyboard())
        .unwrap();
    assert_eq!(dicts.get(&outline("#SH")), None);
}

#[test]
fn empty_file_gives_an_empty_default_profile() {
    let (_dir, path) = write_config("");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.profile_name(None), DEFAULT_PROFILE);
    assert_eq!(config.profile(DEFAULT_PROFILE).unwrap(), Profile::default());
}

#[test]
fn unknown_profile_is_an_error() {
    let (_dir, path) = write_config("default_profile = \"work\"\n");
    let config = Config::load(Some(&path)).unwrap();
    assert!(matches!(
        config.profile(config.profile_name(None)),
        Err(ConfigError::UnknownProfile { name, .. }) if name == "work"
    ));
}

#[test]
fn unknown_field_is_an_error() {
    let (_dir, path) = write_config("[profiles.a]\nchord-mode = \"first-up\"\n");
    assert!(matches!(
        Config::load(Some(&path)),
        Err(ConfigError::Parse { .. })
    ));
}

#[test]
fn missing_given_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        Config::load(Some(&dir.path().join("none.toml"))),
        Err(ConfigError::Read { .. })
    ));
}

#[test]
fn missing_dictionary_is_an_error() {
    let (_dir, path) = write_config("[profiles.default]\ndictionaries = [\"none.json\"]\n");
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    assert!(matches!(
        profile.load_dictionaries(EnglishStenoSystem::new().keyboard()),
        Err(ConfigError::Read { .. })
    ));
}

#[test]
fn invalid_dictionary_is_an_error() {
    let (dir, path) = write_config("[profiles.default]\ndictionaries = [\"bad.json\"]\n");
    fs::write(dir.path().join("bad.json"), "[1, 2]").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    assert!(matches!(
        profile.load_dictionaries(EnglishStenoSystem::new().keyboard()),
        Err(ConfigError::Dictionary { .. })
    ));
}

#[test]
fn save_chord_mode_keeps_the_rest_of_the_file() {
    let text = "# Comment.\ndefault_profile = \"a\"\n\n[profiles.a]\nchord_mode = \"first-up\" # Inline.\ndictionaries = [\"d.json\"]\n";
    let (_dir, path) = write_config(text);
    let mut config = Config::load(Some(&path)).unwrap();
    config.save_chord_mode("a", ChordMode::AllKeysUp).unwrap();

    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved, text.replace("\"first-up\"", "\"all-keys-up\""));
    assert_eq!(
        config.profile("a").unwrap().chord_mode,
        ChordMode::AllKeysUp
    );
    let reloaded = Config::load(Some(&path)).unwrap();
    assert_eq!(
        reloaded.profile("a").unwrap().chord_mode,
        ChordMode::AllKeysUp
    );
}

#[test]
fn save_chord_mode_creates_the_file_and_the_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("qlover").join("config.toml");
    let mut config = Config {
        path: path.clone(),
        file: Default::default(),
    };
    config
        .save_chord_mode(DEFAULT_PROFILE, ChordMode::AllKeysUp)
        .unwrap();

    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved, "[profiles.default]\nchord_mode = \"all-keys-up\"\n");
}

#[test]
fn args_parse_config_and_profile() {
    let args = Args::parse(["--config", "c.toml", "--profile", "p"]).unwrap();
    assert_eq!(
        args,
        Some(Args {
            config: Some("c.toml".into()),
            profile: Some("p".to_owned()),
        })
    );
    assert_eq!(Args::parse(["--help"]).unwrap(), None);
    assert!(Args::parse(["--unknown"]).is_err());
    assert!(Args::parse(["--config"]).is_err());
}
