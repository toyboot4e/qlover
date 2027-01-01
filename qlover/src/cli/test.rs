use std::{
    fs,
    path::{Path, PathBuf},
};

use proptest::prelude::*;
use qlover_core::{spelling::Spelling, table::Table};
use test_strategy::proptest;

use super::{Args, Command, ConfigLocation, Report};
use crate::config::{
    CONFIG_FILE, Config, ConfigError,
    plugin::PluginCommand,
    test::{testdata, write_config},
};

#[test]
fn args_parse_config_and_profile() {
    let args = Args::parse(["--config", "c.toml", "--profile", "p"]).unwrap();
    assert_eq!(
        args,
        Some(Args {
            command: None,
            config: Some(ConfigLocation::File("c.toml".into())),
            profile: Some("p".to_owned()),
            no_word_list: false,
        })
    );
    assert_eq!(Args::parse(["--help"]).unwrap(), None);
    for flag in ["-V", "--version"] {
        let args = Args::parse([flag]).unwrap().unwrap();
        assert_eq!(args.command, Some(Command::Version));
    }
    assert!(Args::parse(["--unknown"]).is_err());
    assert!(Args::parse(["--config"]).is_err());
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

#[proptest]
fn args_take_at_most_one_known_command(
    #[strategy(prop::collection::vec(
        prop::sample::select(vec![
            "tui", "headless", "doctor", "config-dir", "config-file", "send-command", "check", "export", "plugin", "install", "reinstall", "update", "uninstall",
            "fetch", "unfetch",
        ]),
        0..6,
    ))]
    words: Vec<&'static str>,
) {
    let plugin = |command| Some(Some(Command::Plugin(command)));
    let expected = match words[..] {
        [] => Some(None),
        ["tui"] => Some(Some(Command::Tui)),
        ["headless"] => Some(Some(Command::Headless)),
        ["doctor"] => Some(Some(Command::Doctor)),
        ["config-dir"] => Some(Some(Command::ConfigDir)),
        ["config-file"] => Some(Some(Command::ConfigFile)),
        ["send-command", command] => Some(Some(Command::SendCommand(command.to_owned()))),
        ["export", path] => Some(Some(Command::Export(path.into()))),
        ["plugin", "install", url] => plugin(PluginCommand::Install(url.to_owned())),
        ["plugin", "reinstall", url] => plugin(PluginCommand::Reinstall(url.to_owned())),
        ["plugin", "update"] => plugin(PluginCommand::Update(None)),
        ["plugin", "update", name] => plugin(PluginCommand::Update(Some(name.to_owned()))),
        ["plugin", "uninstall", name] => plugin(PluginCommand::Uninstall(name.to_owned())),
        ["plugin", "fetch", dir, ref sources @ ..] => plugin(PluginCommand::Fetch {
            plugin: dir.into(),
            sources: sources.iter().map(|&s| s.to_owned()).collect(),
        }),
        ["plugin", "unfetch", dir, source] => plugin(PluginCommand::Unfetch {
            plugin: dir.into(),
            source: source.to_owned(),
        }),
        _ => None,
    };
    let parsed = Args::parse(&words).ok();
    prop_assert_eq!(parsed.map(|args| args.unwrap().command), expected);
}

#[test]
fn export_writes_a_table_with_or_without_the_word_list() {
    let (dir, path) = write_config("[profiles.default]\nsystem = \"test\"\ndictionaries = []\n");
    let system = dir.path().join("systems/test");
    fs::create_dir_all(&system).unwrap();
    let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plugins/test/english");
    for file in fs::read_dir(plugin).unwrap().map(Result::unwrap) {
        fs::copy(file.path(), system.join(file.file_name())).unwrap();
    }
    fs::write(system.join("american_english_words.txt"), "cat 10\n").unwrap();
    let table = dir.path().join("table.bin");
    let export = |options: &[&str]| {
        let mut args = vec![
            "--config",
            path.to_str().unwrap(),
            "export",
            table.to_str().unwrap(),
        ];
        args.extend(options);
        let args = Args::parse(&args).unwrap().unwrap();
        args.export(&table).unwrap();
        fs::read(&table).unwrap()
    };
    let [with, without] = [export(&[]), export(&["--no-word-list"])];
    let rank = |bytes: &[u8]| Table::new(bytes).unwrap().rank("cat");
    assert_eq!(rank(&with), Some(10));
    assert_eq!(rank(&without), None);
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
        format!("- Config: `{}`\n\nNo problems found.\n", path.display())
    );
}

#[test]
fn report_of_an_invalid_file_has_every_error() {
    let (_dir, path) = write_config("default_profile = 1\n[app]\ntypo = 1\n");
    let args = Args {
        config: Some(ConfigLocation::File(path.clone())),
        ..Args::default()
    };
    let report = Report::new(&args);
    assert!(matches!(
        report.problems.iter().map(|p| &**p).collect::<Vec<_>>()[..],
        [
            ConfigError::Ignored { line: 1, .. },
            ConfigError::Ignored { line: 3, .. }
        ]
    ));
    let text = report.to_string();
    assert!(text.starts_with(&format!(
        "- Config: `{}`\n\n2 problems found:\n\n```text\nerror: line 1 of {} is ignored: ",
        path.display(),
        path.display()
    )));
    assert!(text.ends_with("\n```\n"));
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

#[test]
fn report_of_a_missing_file_says_that_the_defaults_apply() {
    let dir = tempfile::tempdir().unwrap();
    let report = Report::new(&Args {
        config: Some(ConfigLocation::Dir(dir.path().to_owned())),
        ..Args::default()
    });
    assert_eq!(
        report.to_string(),
        format!(
            "- Config: `{}` (not found, using defaults)\n\nNo problems found.\n",
            dir.path().join(CONFIG_FILE).display()
        )
    );
}

#[proptest]
fn args_take_a_command_to_send(#[strategy("[a-z_]{1,9}(:[a-z':0-9]{0,9})?")] command: String) {
    let parsed = Args::parse(["send-command", &command, "--config-dir", "a"]).unwrap();
    let parsed = parsed.unwrap();
    prop_assert_eq!(parsed.command, Some(Command::SendCommand(command)));
    prop_assert!(Args::parse(["send-command"]).is_err());
}
