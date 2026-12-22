use std::{fs, path::PathBuf, time::Duration};

use proptest::prelude::*;
use test_strategy::proptest;

use super::{
    Args, CONFIG_FILE, Command, Config, ConfigError, ConfigLocation, DEFAULT_PROFILE,
    DictionarySource, Profile, Report, Setup, SpacePlacement, SystemSource, config_dir,
    expand_home,
};
use crate::input::chord::{ChordMode, Repeat};
use crate::model::{
    dictionary::{Builtin, Outline, Output},
    formatting::FormatOptions,
    systems::{BuiltinSystem, StenoSystem, data::DataSystem, en::SYSTEM_TOML},
};

/// Returns the builtin English system.
fn english() -> DataSystem {
    BuiltinSystem::English.load()
}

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
        profile.dictionaries.as_deref(),
        Some(
            &[
                DictionarySource::File(testdata("user.json")).into(),
                DictionarySource::File(testdata("main.json")).into(),
                DictionarySource::Builtin(Builtin::Numbers).into(),
            ][..]
        )
    );
}

#[test]
fn test_dictionaries_load_with_the_first_taking_precedence() {
    let config = Config::load(Some(&testdata("config.toml"))).unwrap();
    let dicts = config
        .profile("test")
        .unwrap()
        .load_dictionaries(&english())
        .unwrap();
    assert_eq!(dicts.get(&outline("KAT")), Some(&string("Cat")));
    assert_eq!(dicts.get(&outline("KAT/HROG")), Some(&string("catalog")));
    assert_eq!(dicts.get(&outline("HRO*FR")), Some(&string("qlover")));
    assert_eq!(dicts.get(&outline("STPH")), None);
    assert_eq!(dicts.get(&outline("#SH")), Some(&string("14")));
}

#[test]
fn missing_dictionaries_read_as_those_of_the_system() {
    let (_dir, path) = write_config("[profiles.default]\n");
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    assert_eq!(
        profile.system,
        SystemSource::Builtin(BuiltinSystem::English)
    );
    assert_eq!(profile.dictionaries, None);
    assert_eq!(
        profile.dictionary_sources(&english()),
        [DictionarySource::Builtin(Builtin::Numbers).into()]
    );
}

#[test]
fn system_folder_brings_its_keys_and_dictionaries() {
    let (dir, path) = write_config("[profiles.default]\nsystem = \"mine\"\n");
    let system_dir = dir.path().join("mine");
    fs::create_dir(&system_dir).unwrap();
    let toml = SYSTEM_TOML
        .replace("name = \"English Stenotype\"", "name = \"Mine\"")
        .replace(
            "default = [\"builtin:numbers\"]",
            "default = [\"words.json\"]",
        );
    fs::write(system_dir.join("system.toml"), toml).unwrap();
    fs::write(system_dir.join("words.json"), r#"{"KAT": "cat"}"#).unwrap();

    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    assert_eq!(profile.system, SystemSource::Dir(system_dir.clone()));
    let system = profile.load_system().unwrap();
    assert_eq!(system.name(), "Mine");
    assert_eq!(
        profile.dictionary_sources(&system),
        [DictionarySource::File(system_dir.join("words.json")).into()]
    );
    let dicts = profile.load_dictionaries(&system).unwrap();
    assert_eq!(dicts.get(&outline("KAT")), Some(&string("cat")));
    assert!(config.check(None).is_empty());
}

#[test]
fn invalid_or_missing_system_is_an_error() {
    let (dir, path) = write_config(
        "[profiles.a]\nsystem = \"bad\"\n[profiles.b]\nsystem = \"bad\"\n[profiles.c]\nsystem = \"none\"\n",
    );
    fs::create_dir(dir.path().join("bad")).unwrap();
    fs::write(dir.path().join("bad/system.toml"), "format = 2\n").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let problems = config.check(Some("a"));
    assert!(
        matches!(
            problems.as_slice(),
            [ConfigError::System { .. }, ConfigError::Read { .. }]
        ),
        "{problems:?}"
    );
}

#[test]
fn unknown_builtin_system_is_an_error() {
    let (_dir, path) = write_config("[profiles.default]\nsystem = \"builtin:nope\"\n");
    assert!(matches!(
        Config::load(Some(&path)),
        Err(ConfigError::Parse { .. })
    ));
}

#[test]
fn listed_dictionaries_leave_out_unlisted_builtin_ones() {
    let (_dir, path) = write_config("[profiles.default]\ndictionaries = []\n");
    let config = Config::load(Some(&path)).unwrap();
    let dicts = config
        .profile(DEFAULT_PROFILE)
        .unwrap()
        .load_dictionaries(&english())
        .unwrap();
    assert_eq!(dicts.get(&outline("#SH")), None);
}

#[test]
fn unknown_builtin_dictionary_is_an_error() {
    let (_dir, path) = write_config("[profiles.default]\ndictionaries = [\"builtin:nope\"]\n");
    assert!(matches!(
        Config::load(Some(&path)),
        Err(ConfigError::Parse { .. })
    ));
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
        profile.load_dictionaries(&english()),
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
        profile.load_dictionaries(&english()),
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
            command: None,
            config: Some(ConfigLocation::File("c.toml".into())),
            profile: Some("p".to_owned()),
        })
    );
    assert_eq!(Args::parse(["--help"]).unwrap(), None);
    assert!(Args::parse(["--unknown"]).is_err());
    assert!(Args::parse(["--config"]).is_err());
}

#[proptest]
fn dictionary_source_reads_paths_and_builtin_names(
    #[strategy("[^:]*")] path: String,
    #[strategy(prop::sample::select(Builtin::ALL.to_vec()))] builtin: Builtin,
) {
    prop_assert_eq!(
        DictionarySource::try_from(path.clone()),
        Ok(DictionarySource::File(PathBuf::from(path)))
    );
    prop_assert_eq!(
        DictionarySource::try_from(format!("builtin:{}", builtin.name())),
        Ok(DictionarySource::Builtin(builtin))
    );
}

#[proptest]
fn config_dir_honors_only_absolute_xdg_config_home(#[strategy("[a-z/]*")] dir: String) {
    let path = PathBuf::from(&dir);
    let expected = if !cfg!(windows) && path.is_absolute() {
        Some(path)
    } else {
        dirs::config_dir()
    };
    prop_assert_eq!(config_dir(Some(dir.into())), expected);
    prop_assert_eq!(config_dir(None), dirs::config_dir());
}

#[proptest]
fn args_parse_doctor_among_the_options(#[strategy(0..=2usize)] at: usize, profile: bool) {
    let mut args = vec!["--config", "c.toml"];
    if profile {
        args.extend(["--profile", "p"]);
    }
    args.insert((at * 2).min(args.len()), "doctor");
    let parsed = Args::parse(&args).unwrap().unwrap();
    prop_assert_eq!(parsed.command, Some(Command::Doctor));
    prop_assert_eq!(parsed.config, Some(ConfigLocation::File("c.toml".into())));
    prop_assert_eq!(parsed.profile, profile.then(|| "p".to_owned()));
}

#[test]
fn args_reject_unknown_and_repeated_commands() {
    assert!(Args::parse(["check"]).is_err());
    assert!(Args::parse(["doctor", "doctor"]).is_err());
}

#[proptest]
fn check_reports_each_missing_dictionary_of_every_profile_once(
    #[strategy(prop::collection::vec(prop::collection::vec(0..6usize, 0..4), 1..4))] profiles: Vec<
        Vec<usize>,
    >,
    #[strategy(prop::collection::btree_set(0..6usize, 0..6))] existing: std::collections::BTreeSet<
        usize,
    >,
) {
    let toml: String = profiles
        .iter()
        .enumerate()
        .map(|(i, dicts)| {
            let dicts: Vec<String> = dicts.iter().map(|d| format!("\"{d}.json\"")).collect();
            format!("[profiles.p{i}]\ndictionaries = [{}]\n", dicts.join(", "))
        })
        .collect();
    let (dir, path) = write_config(&format!("default_profile = \"p0\"\n{toml}"));
    for d in &existing {
        fs::write(dir.path().join(format!("{d}.json")), "{}").unwrap();
    }
    let config = Config::load(Some(&path)).unwrap();

    let mut reported: Vec<PathBuf> = config
        .check(None)
        .into_iter()
        .map(|e| match e {
            ConfigError::Read { path, .. } => path,
            e => panic!("unexpected problem: {e}"),
        })
        .collect();
    let mut missing: Vec<PathBuf> = profiles
        .iter()
        .flatten()
        .filter(|d| !existing.contains(d))
        .map(|d| dir.path().join(format!("{d}.json")))
        .collect();
    missing.sort();
    missing.dedup();
    reported.sort();
    prop_assert_eq!(reported, missing);
}

#[test]
fn check_reports_an_unknown_profile_with_the_dictionary_problems() {
    let (dir, path) = write_config(
        "default_profile = \"work\"\n[profiles.a]\ndictionaries = [\"bad.json\", \"builtin:numbers\"]\n",
    );
    fs::write(dir.path().join("bad.json"), "[1, 2]").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let problems = config.check(None);
    assert!(matches!(
        problems.as_slice(),
        [ConfigError::UnknownProfile { name, .. }, ConfigError::Dictionary { .. }] if name == "work"
    ));
    assert!(
        config
            .check(Some("a"))
            .iter()
            .all(|e| matches!(e, ConfigError::Dictionary { .. }))
    );
}

#[test]
fn report_of_a_valid_config_has_no_problems() {
    let path = testdata("config.toml");
    let args = Args {
        config: Some(ConfigLocation::File(path.clone())),
        ..Args::default()
    };
    let report = Report::new(&args);
    assert!(report.is_ok());
    assert_eq!(
        report.to_string(),
        format!("config: {}\nno problems found\n", path.display())
    );
}

#[test]
fn report_of_an_invalid_file_has_the_parse_error() {
    let (_dir, path) = write_config("default_profile = 1\n");
    let args = Args {
        config: Some(ConfigLocation::File(path.clone())),
        ..Args::default()
    };
    let report = Report::new(&args);
    assert!(matches!(
        report.problems.as_slice(),
        [ConfigError::Parse { .. }]
    ));
    let text = report.to_string();
    assert!(text.starts_with(&format!(
        "config: {}\nerror: invalid configuration",
        path.display()
    )));
    assert!(text.contains("\n  caused by: "));
    assert!(text.ends_with("\n1 problem found\n"));
}

#[proptest]
fn args_take_one_config_file_or_dir(
    #[strategy("[a-z]{1,8}")] path: String,
    dir: bool,
    #[strategy(prop::option::of(any::<bool>()))] second: Option<bool>,
) {
    let flag = |dir: bool| if dir { "--config-dir" } else { "--config" };
    let mut args = vec![flag(dir), path.as_str()];
    if let Some(second) = second {
        args.extend([flag(second), "x"]);
        prop_assert!(Args::parse(&args).is_err());
        return Ok(());
    }
    let parsed = Args::parse(&args).unwrap().unwrap();
    let path = PathBuf::from(path);
    prop_assert_eq!(
        parsed.config_path(),
        Some(if dir {
            path.join(CONFIG_FILE)
        } else {
            path.clone()
        })
    );
    prop_assert_eq!(
        parsed.config,
        Some(if dir {
            ConfigLocation::Dir(path)
        } else {
            ConfigLocation::File(path)
        })
    );
}

#[test]
fn args_without_a_location_read_the_default_path() {
    let args = Args::default();
    assert_eq!(args.config_path(), Config::default_path());
    assert_eq!(
        Config::default_path(),
        Config::default_dir().map(|dir| dir.join(CONFIG_FILE))
    );
}

#[proptest]
fn load_dir_reads_its_config_file_and_resolves_paths_against_it(exists: bool) {
    let dir = tempfile::tempdir().unwrap();
    let text = "[profiles.default]\ndictionaries = [\"d.json\"]\n";
    if exists {
        fs::write(dir.path().join(CONFIG_FILE), text).unwrap();
    }
    let config = Config::load_dir(dir.path()).unwrap();
    prop_assert_eq!(config.path(), dir.path().join(CONFIG_FILE));
    prop_assert_eq!(config.dir(), dir.path());
    let expected = exists.then(|| vec![DictionarySource::File(dir.path().join("d.json")).into()]);
    prop_assert_eq!(
        config.profile(DEFAULT_PROFILE).unwrap().dictionaries,
        expected
    );
}

#[test]
fn load_dir_of_a_missing_dir_or_a_file_is_an_error() {
    let (dir, path) = write_config("");
    for path in [dir.path().join("none"), path] {
        assert!(matches!(
            Config::load_dir(&path),
            Err(ConfigError::Read { path: p, .. }) if p == path
        ));
    }
}

#[test]
fn setup_reads_the_default_profile_with_its_dictionaries() {
    let config = Config::load_dir(&testdata("")).unwrap();
    let setup = Setup::load(config, None).unwrap();
    assert_eq!(setup.profile_name, "test");
    assert_eq!(setup.profile.chord_mode, ChordMode::FirstUp);
    assert_eq!(setup.dicts.get(&outline("HRO*FR")), Some(&string("qlover")));
    let config = Config::load_dir(&testdata("")).unwrap();
    assert!(matches!(
        Setup::load(config, Some("none")),
        Err(ConfigError::UnknownProfile { .. })
    ));
}

#[proptest]
fn expand_home_reads_only_a_leading_tilde_component(#[strategy("[a-z~/]{0,8}")] path: String) {
    let home = dirs::home_dir().unwrap();
    let expected = match path.strip_prefix('~') {
        Some("") => home,
        Some(rest) if rest.starts_with('/') => home.join(&rest[1..]),
        _ => PathBuf::from(&path),
    };
    prop_assert_eq!(expand_home(&path), expected);
}

#[test]
fn word_list_in_the_config_dir_confirms_the_english_orthography() {
    let (dir, path) = write_config("");
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    let without = config.load_system(&profile).unwrap();
    assert!(!without.orthography().has_words());
    assert_eq!(without.orthography().add_suffix("humble", "ly"), "humbly");

    fs::write(
        dir.path().join("american_english_words.txt"),
        "humblely 1\n",
    )
    .unwrap();
    let with = config.load_system(&profile).unwrap();
    assert!(with.orthography().has_words());
    assert_eq!(with.orthography().add_suffix("humble", "ly"), "humblely");
    assert!(config.check(None).is_empty());
}

#[test]
fn word_list_in_the_system_folder_is_read_and_checked() {
    let (dir, path) = write_config("[profiles.default]\nsystem = \"mine\"\n");
    let system_dir = dir.path().join("mine");
    fs::create_dir(&system_dir).unwrap();
    let toml = SYSTEM_TOML.replace("american_english_words.txt", "words.txt");
    fs::write(system_dir.join("system.toml"), toml).unwrap();
    fs::write(system_dir.join("words.txt"), "humblely 1\n").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    let system = config.load_system(&profile).unwrap();
    assert_eq!(system.orthography().add_suffix("humble", "ly"), "humblely");

    fs::write(system_dir.join("words.txt"), "humblely\n").unwrap();
    assert!(matches!(
        config.check(None).as_slice(),
        [ConfigError::WordList { .. }]
    ));
}

#[test]
fn profile_reads_the_output_settings() {
    let text = "[profiles.default]\nspace_placement = \"after\"\nstart_capitalized = true\n";
    let (_dir, path) = write_config(text);
    let profile = Config::load(Some(&path))
        .unwrap()
        .profile(DEFAULT_PROFILE)
        .unwrap();
    assert_eq!(profile.space_placement, SpacePlacement::After);
    assert_eq!(
        profile.format_options(),
        FormatOptions {
            spaces_after: true,
            start_capitalized: true,
            start_attached: false,
        }
    );
    assert_eq!(
        Profile::default().format_options(),
        FormatOptions::default()
    );

    let (_dir, path) = write_config("[profiles.default]\nspace_placement = \"middle\"\n");
    assert!(Config::load(Some(&path)).is_err());
}

#[test]
fn entries_go_to_the_first_dictionary_file() {
    let (dir, path) = write_config(
        "[profiles.default]\ndictionaries = [\"builtin:numbers\", \"user.json\", \"main.json\"]\n",
    );
    fs::write(dir.path().join("user.json"), "{\"KAT\": \"cat\"}").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    let system = english();
    let (index, user) = profile.writable_dictionary(&system).unwrap();
    assert_eq!((index, user.clone()), (1, dir.path().join("user.json")));

    super::add_entry(&user, &outline("TKOG"), &string("dog"), system.keyboard()).unwrap();
    assert_eq!(
        fs::read_to_string(&user).unwrap(),
        "{\n\"KAT\": \"cat\",\n\"TKOG\": \"dog\"\n}\n"
    );
    let builtin_only = Profile {
        dictionaries: Some(vec![DictionarySource::Builtin(Builtin::Numbers).into()]),
        ..Profile::default()
    };
    assert_eq!(builtin_only.writable_dictionary(&system), None);
}

#[test]
fn disabled_dictionaries_load_without_translating() {
    let (dir, path) = write_config(
        "[profiles.default]\ndictionaries = [{ path = \"a.json\", enabled = false }, { path = \"b.json\" }]\n",
    );
    fs::write(dir.path().join("a.json"), "{\"KAT\": \"cat\"}").unwrap();
    fs::write(dir.path().join("b.json"), "{\"KAT\": \"Cat\"}").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    let system = english();
    let dicts = profile.load_dictionaries(&system).unwrap();
    assert_eq!(dicts.stack.len(), 2);
    assert_eq!(dicts.get(&outline("KAT")), Some(&string("Cat")));
    assert_eq!(
        profile.writable_dictionary(&system),
        Some((1, dir.path().join("b.json")))
    );
}

#[test]
fn dictionary_table_rejects_unknown_fields() {
    let (_dir, path) =
        write_config("[profiles.default]\ndictionaries = [{ path = \"a.json\", on = true }]\n");
    assert!(matches!(
        Config::load(Some(&path)),
        Err(ConfigError::Parse { .. })
    ));
}

#[proptest]
fn saved_dictionaries_read_back_keeping_the_paths_as_written(
    #[strategy(prop::collection::vec(any::<bool>(), 1..=4))] before: Vec<bool>,
    #[strategy(prop::collection::vec(any::<bool>(), 4))] after: Vec<bool>,
) {
    let after = &after[..before.len()];
    let entries = before
        .iter()
        .enumerate()
        .map(|(i, &enabled)| {
            if enabled {
                format!("\"d{i}.json\"")
            } else {
                format!("{{ path = \"d{i}.json\", enabled = false }}")
            }
        })
        .collect::<Vec<_>>();
    let text = format!(
        "# Comment.\n[profiles.a]\nchord_mode = \"first-up\"\ndictionaries = [{}] # Inline.\n",
        entries.join(", ")
    );
    let (dir, path) = write_config(&text);
    let mut config = Config::load(Some(&path)).unwrap();
    let mut dictionaries = config.profile("a").unwrap().dictionaries.unwrap();
    for (d, &enabled) in dictionaries.iter_mut().zip(after) {
        d.enabled = enabled;
    }
    config.save_dictionaries("a", &dictionaries).unwrap();

    let saved = fs::read_to_string(&path).unwrap();
    prop_assert!(saved.starts_with("# Comment.\n[profiles.a]\nchord_mode = \"first-up\"\n"));
    prop_assert!(saved.ends_with("] # Inline.\n"));
    prop_assert!(!saved.contains(&dir.path().display().to_string()));
    prop_assert_eq!(
        config.profile("a").unwrap().dictionaries,
        Some(dictionaries.clone())
    );
    let reloaded = Config::load(Some(&path)).unwrap();
    prop_assert_eq!(
        reloaded.profile("a").unwrap().dictionaries,
        Some(dictionaries)
    );
}

#[test]
fn saving_default_dictionaries_lists_them() {
    let (_dir, path) = write_config("[profiles.default]\n");
    let mut config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    let mut dictionaries = profile.dictionary_sources(&english());
    dictionaries[0].enabled = false;
    config
        .save_dictionaries(DEFAULT_PROFILE, &dictionaries)
        .unwrap();

    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(
        saved,
        "[profiles.default]\ndictionaries = [{ path = \"builtin:numbers\", enabled = false }]\n"
    );
    let reloaded = Config::load(Some(&path)).unwrap();
    assert_eq!(
        reloaded.profile(DEFAULT_PROFILE).unwrap().dictionaries,
        Some(dictionaries)
    );
}

#[test]
fn reload_reads_the_edited_file_and_dictionaries() {
    let (dir, path) = write_config("[profiles.default]\ndictionaries = [\"a.json\"]\n");
    fs::write(dir.path().join("a.json"), "{\"KAT\": \"cat\"}").unwrap();
    let config = Config::load(Some(&path)).unwrap();

    fs::write(dir.path().join("a.json"), "{\"KAT\": \"kitty\"}").unwrap();
    let (dictionaries, dicts) = config.load_dictionaries(DEFAULT_PROFILE).unwrap();
    assert_eq!(
        dictionaries,
        [DictionarySource::File(dir.path().join("a.json")).into()]
    );
    assert_eq!(dicts.get(&outline("KAT")), Some(&string("kitty")));

    fs::write(&path, "[profiles.default]\nchord_mode = \"all-keys-up\"\n").unwrap();
    let setup = Setup::reload(&config, DEFAULT_PROFILE).unwrap();
    assert_eq!(setup.profile.chord_mode, ChordMode::AllKeysUp);
    assert_eq!(setup.dicts.get(&outline("KAT")), None);

    fs::write(&path, "[profiles.default]\nchord_mode = 1\n").unwrap();
    assert!(matches!(
        Setup::reload(&config, DEFAULT_PROFILE),
        Err(ConfigError::Parse { .. })
    ));
}

#[test]
fn profile_reads_double_tap_repeat() {
    let (_dir, path) = write_config(
        "[profiles.on]\ndouble_tap_repeat = true\nrepeat_delay_ms = 150\n\n[profiles.off]\nrepeat_interval_ms = 10\n",
    );
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(
        config.profile("on").unwrap().repeat(),
        Some(Repeat {
            delay: Duration::from_millis(150),
            interval: Duration::from_millis(30),
        })
    );
    assert_eq!(config.profile("off").unwrap().repeat(), None);
}
