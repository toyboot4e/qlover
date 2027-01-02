use std::{
    collections::BTreeSet,
    fs,
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use proptest::prelude::*;
use qlover_core::spelling::Spelling;
use test_strategy::proptest;

use super::{
    CONFIG_FILE, Config, ConfigError, DEFAULT_PROFILE, DictionaryConfig, DictionarySource,
    OLD_DEFAULT_PROFILE, Profile, Setting, Setup, SpacePlacement, SystemSource,
    app::{AppSetting, AppSettings, Appearance, Language, WindowLayout},
    expand_home,
    schema::split_line,
    xdg_dir,
};
use crate::action::Action;
use crate::cli::{Args, ConfigLocation, Report};
use crate::input::{
    DeviceInfo, Machine,
    chord::{ChordMode, Repeat},
};
use crate::model::{
    board::BoardShape,
    dictionary::{Builtin, Outline, Output},
    formatting::FormatOptions,
    keymap::Keymap,
    systems::{
        StenoSystem,
        test::{ENGLISH_TOML, english},
    },
};
use crate::output::{Key, Modifiers};

/// Returns the path of a file in `testdata`.
pub(crate) fn testdata(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(name)
}

/// Writes a configuration file into a new temporary directory.
pub(crate) fn write_config(text: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, text).unwrap();
    (dir, path)
}

/// Returns the lines that are ignored in a configuration file.
fn ignored_lines(path: &Path) -> Vec<usize> {
    let problems = Config::load(Some(path)).unwrap().take_problems();
    let line = |problem: &ConfigError| match problem {
        ConfigError::Ignored { line, .. } => *line,
        problem => panic!("{problem:?}"),
    };
    problems.iter().map(|p| line(p)).collect()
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
    assert_eq!(dicts.get(&outline("KAT")).as_deref(), Some(&string("Cat")));
    assert_eq!(
        dicts.get(&outline("KAT/HROG")).as_deref(),
        Some(&string("catalog"))
    );
    assert_eq!(
        dicts.get(&outline("HRO*FR")).as_deref(),
        Some(&string("qlover"))
    );
    assert_eq!(dicts.get(&outline("STPH")), None);
    assert_eq!(dicts.get(&outline("#SH")).as_deref(), Some(&string("14")));
}

#[test]
fn missing_dictionaries_read_as_those_of_the_system() {
    let (_dir, path) = write_config("[profiles.default]\n");
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
    assert_eq!(profile.system, SystemSource("english".into()));
    assert_eq!(profile.dictionaries, None);
    assert_eq!(
        profile.dictionary_sources(&english()),
        [
            DictionarySource::System("commands.json".into()),
            DictionarySource::System("words.json".into()),
            DictionarySource::Builtin(Builtin::Numbers),
        ]
        .map(DictionaryConfig::from)
    );
}

#[test]
fn system_folder_brings_its_keys_and_dictionaries() {
    let (dir, path) = write_config("[profiles.default]\nsystem = \"mine\"\n");
    let system_dir = dir.path().join("mine");
    fs::create_dir(&system_dir).unwrap();
    let toml = ENGLISH_TOML
        .replace("name = \"Test Steno\"", "name = \"Mine\"")
        .replace(
            "default = [\"commands.json\", \"words.json\", \"builtin:numbers\"]",
            "default = [\"words.json\"]",
        );
    fs::write(system_dir.join("system.toml"), toml).unwrap();
    fs::write(system_dir.join("words.json"), r#"{"KAT": "cat"}"#).unwrap();

    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
    assert_eq!(profile.system, SystemSource("mine".into()));
    let system = config.load_system(&profile).unwrap();
    assert_eq!(system.files().dir(), system_dir);
    assert_eq!(system.name(), "Mine");
    assert_eq!(
        profile.dictionary_sources(&system),
        [DictionarySource::System("words.json".into()).into()]
    );
    let dicts = profile.load_dictionaries(&system).unwrap();
    assert_eq!(dicts.get(&outline("KAT")).as_deref(), Some(&string("cat")));
    assert!(config.check(None).is_empty());
}

#[test]
fn invalid_or_missing_system_is_an_error() {
    let (dir, path) = write_config(
        "[profiles.a]\nsystem = \"bad\"\n[profiles.b]\nsystem = \"bad\"\n[profiles.c]\nsystem = \"none\"\n",
    );
    fs::create_dir(dir.path().join("bad")).unwrap();
    fs::write(dir.path().join("bad/system.toml"), "broken = 1\n").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let problems = config.check(Some("a"));
    assert!(
        matches!(
            problems.as_slice(),
            [
                ConfigError::System { .. },
                ConfigError::UnknownSystem { .. }
            ]
        ),
        "{problems:?}"
    );
}

/// Writes a system of a name into a file.
fn write_system(path: &Path, name: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let toml = ENGLISH_TOML.replace("\"Test Steno\"", &format!("{name:?}"));
    fs::write(path, toml).unwrap();
}

/// Writes a plugin with a system `mine` into a folder, and returns the system file.
fn write_plugin(dir: &Path) -> PathBuf {
    let path = dir.join("steno/mine.toml");
    write_system(&path, "Mine");
    let toml = "[systems]\nmine = \"steno/mine.toml\"\n";
    fs::write(dir.join("plugin.toml"), toml).unwrap();
    path
}

/// Checks that the systems of the user win over those of plugins, which need the name of the plugin
/// if several have the system.
#[proptest]
fn a_system_is_found_with_the_user_first(
    next_to_file: bool,
    file: bool,
    folder: bool,
    #[strategy(0..3usize)] plugins: usize,
) {
    let (dir, path) = write_config("");
    let paths = [
        dir.path().join("mine/system.toml"),
        dir.path().join("systems/mine.toml"),
        dir.path().join("systems/mine/system.toml"),
    ];
    for (path, exists) in paths.iter().zip([next_to_file, file, folder]) {
        if exists {
            write_system(path, "Mine");
        }
    }
    let of_plugins = (0..plugins)
        .map(|i| write_plugin(&dir.path().join(format!("plugins/p{i}"))))
        .collect::<Vec<_>>();

    let config = Config::load(Some(&path)).unwrap();
    let find = |name: &str| config.find_system(&SystemSource(name.into()));
    let found = find("mine");
    match (next_to_file, file, folder) {
        (true, ..) => prop_assert_eq!(&found.unwrap().path, &paths[0]),
        (_, true, true) => {
            let is_twice = matches!(found, Err(ConfigError::SystemTwice { .. }));
            prop_assert!(is_twice);
        }
        (_, true, _) => prop_assert_eq!(&found.unwrap().path, &paths[1]),
        (_, _, true) => prop_assert_eq!(&found.unwrap().path, &paths[2]),
        _ => match (&of_plugins[..], found) {
            ([], Err(ConfigError::UnknownSystem { .. })) => {}
            ([path], Ok(found)) => {
                prop_assert_eq!(&found.path, path);
                prop_assert_eq!(found.name.to_string(), "p0/mine");
            }
            ([_, _], Err(ConfigError::AmbiguousSystem { among, .. })) => {
                prop_assert_eq!(among, ["p0/mine", "p1/mine"]);
            }
            (_, found) => prop_assert!(false, "{found:?}"),
        },
    }
    for (i, path) in of_plugins.iter().enumerate() {
        prop_assert_eq!(&find(&format!("p{i}/mine")).unwrap().path, path);
    }
}

/// Checks that the actions of the configuration win over those of the plugin of the system, and
/// that those of other plugins are not there.
#[test]
fn actions_are_those_of_the_user_and_of_the_plugin_of_the_system() {
    let elsewhere = if cfg!(windows) { "linux" } else { "windows" };
    let (dir, path) = write_config(&format!(
        "[profiles.default]\nsystem = \"p/mine\"\n\n[actions]\nb = \"Muhenkan\"\n\
         c = {{ run = [\"true\"] }}\nd = {{ macos = \"a\", windows = \"a\", linux = \"a\" }}\n\
         e = {{ run = {{ {elsewhere} = [\"true\"] }} }}\nf = \"nokey\"\n",
    ));
    write_plugin(&dir.path().join("plugins/p"));
    let plugin = dir.path().join("plugins/p/plugin.toml");
    let mut toml = fs::read_to_string(&plugin).unwrap();
    toml += "\n[actions]\na = \"Hangul\"\nb = \"Henkan\"\ne = \"Kanji\"\n";
    fs::write(&plugin, toml).unwrap();
    write_plugin(&dir.path().join("plugins/other"));
    let other = dir.path().join("plugins/other/plugin.toml");
    let mut toml = fs::read_to_string(&other).unwrap();
    toml += "\n[actions]\nz = \"Hangul\"\n";
    fs::write(&other, toml).unwrap();

    let mut config = Config::load(Some(&path)).unwrap();
    let problems = config.take_problems();
    let is_f =
        |p: &Arc<ConfigError>| matches!(&**p, ConfigError::Action { name, .. } if name == "f");
    assert!(
        matches!(problems.as_slice(), [p] if is_f(p)),
        "{problems:?}"
    );
    let actions = config.actions(&config.profile("default").unwrap());
    let keys = |key| Action::Keys(vec![(key, Modifiers::empty())]);
    let mut names = actions.keys().map(String::as_str).collect::<Vec<_>>();
    names.sort_unstable();
    // The configuration has `e` do nothing here, in place of what the plugin has it do.
    assert_eq!(names, ["a", "b", "c", "d"]);
    assert_eq!(actions["a"], keys(Key::Hangul));
    assert_eq!(actions["b"], keys(Key::Muhenkan));
    assert_eq!(actions["c"], Action::Run(vec!["true".into()]));
    assert_eq!(actions["d"], keys(Key::Char('a')));
}

#[test]
fn a_system_is_found_by_the_name_in_its_file() {
    let (dir, path) = write_config("");
    let config = Config::load(Some(&path)).unwrap();
    let name = |name: &str| config.full_name(&SystemSource(name.into())).to_string();
    assert_eq!(name("Other Steno"), "test/other");
    assert_eq!(name("Mine"), "Mine");
    write_plugin(&dir.path().join("plugins/p"));
    assert_eq!(name("Mine"), "p/mine");
    write_system(&dir.path().join("systems/a.toml"), "Mine");
    assert_eq!(name("Mine"), "a");
}

#[test]
fn systems_are_listed_by_their_full_names() {
    let (dir, path) = write_config("");
    let systems = dir.path().join("systems");
    write_system(&systems.join("english/system.toml"), "Mine");
    write_system(&systems.join("mine.toml"), "Mine");
    write_system(&systems.join("mine/system.toml"), "Mine");
    fs::create_dir(systems.join("empty")).unwrap();
    for name in ["plugin.toml", "notes.txt"] {
        fs::write(systems.join(name), "").unwrap();
    }
    write_plugin(&dir.path().join("plugins/p"));
    fs::create_dir(dir.path().join("plugins/empty")).unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let plugins = config.plugins();
    let plugins = plugins
        .iter()
        .map(|p| (p.name(), p.system_names().collect()))
        .collect::<Vec<(_, Vec<_>)>>();
    assert_eq!(
        plugins,
        [
            ("p", vec!["mine"]),
            ("test", vec!["affixes", "english", "other"])
        ]
    );
    let names = config.systems().into_iter().map(|s| s.to_string());
    assert_eq!(
        names.collect::<Vec<_>>(),
        [
            "english",
            "mine",
            "p/mine",
            "test/affixes",
            "test/english",
            "test/other"
        ]
    );
}

#[test]
fn a_plugin_of_the_user_replaces_the_installed_one() {
    let (dir, path) = write_config("");
    write_plugin(&dir.path().join("plugins/test"));
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.systems(), [SystemSource("test/mine".into())]);
}

#[test]
fn an_invalid_plugin_is_reported_once_and_leaves_the_others() {
    let (dir, path) =
        write_config("[profiles.default]\n[profiles.other]\nsystem = \"broken/mine\"\n");
    fs::create_dir_all(dir.path().join("plugins/broken")).unwrap();
    fs::write(
        dir.path().join("plugins/broken/plugin.toml"),
        "broken = 1\n",
    )
    .unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let problems = config.check(None);
    assert!(
        matches!(problems.as_slice(), [ConfigError::Plugin { .. }]),
        "{problems:?}"
    );
    assert!(Setup::load(config, None).is_ok());
}

#[test]
fn only_an_invalid_plugin_names_its_folder() {
    let (dir, path) = write_config("");
    let broken = dir.path().join("plugins/broken");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("plugin.toml"), "broken = 1\n").unwrap();
    let problems = Config::load(Some(&path)).unwrap().check(None);
    let dirs = problems.iter().filter_map(ConfigError::plugin_dir);
    assert_eq!(dirs.collect::<Vec<_>>(), [broken]);

    let missing = Config::load(Some(&dir.path().join("none.toml"))).unwrap_err();
    assert!(matches!(missing, ConfigError::Read { .. }));
    assert_eq!(missing.plugin_dir(), None);
}

#[proptest]
fn a_system_of_a_plugin_names_only_files_in_it(
    of_plugin: bool,
    #[strategy(prop::sample::select(vec!["american_english_words.txt", "words.json", "a.wasm"]))]
    from: &'static str,
    out: bool,
) {
    let (dir, path) = write_config("[profiles.default]\nsystem = \"mine\"\n");
    let system = if of_plugin {
        write_plugin(&dir.path().join("plugins/p"))
    } else {
        let path = dir.path().join("systems/mine/system.toml");
        write_system(&path, "Mine");
        path
    };
    let to = if out { "../../shared" } else { "../shared" };
    let toml = fs::read_to_string(&system).unwrap();
    let toml = if from == "a.wasm" {
        format!("program = \"a.wasm\"\n{toml}")
    } else {
        toml
    };
    fs::write(&system, toml.replace(from, to)).unwrap();

    let config = Config::load(Some(&path)).unwrap();
    let source = config.profile(OLD_DEFAULT_PROFILE).unwrap().system;
    let read = config.find_system(&source).unwrap().read();
    prop_assert_eq!(read.is_err(), of_plugin && out);
}

#[test]
fn a_system_comes_with_its_program() {
    let (dir, path) = write_config("[profiles.default]\nsystem = \"mine\"\n");
    let system = write_plugin(&dir.path().join("plugins/p"));
    let toml = fs::read_to_string(&system).unwrap();
    let toml = format!("program = \"a.wasm\"\n{toml}");
    fs::write(&system, toml).unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let load = || config.load_system(&config.profile(OLD_DEFAULT_PROFILE).unwrap());

    let module = system.with_file_name("a.wasm");
    assert!(matches!(load(), Err(ConfigError::Read { path, .. }) if path == module));
    fs::write(&module, "not a module").unwrap();
    assert!(matches!(load(), Err(ConfigError::Program { path, .. }) if path == module));
    assert_eq!(config.check(None).len(), 1);
    let program = r#"(module
        (memory (export "memory") 1)
        (func (export "qlover_abi") (result i32) (i32.const 2))
        (func (export "qlover_alloc") (param i32) (result i32) (i32.const 0))
        (func (export "qlover_translate") (param i32 i32) (result i64) (i64.const 0)))"#;
    fs::write(&module, wat::parse_str(program).unwrap()).unwrap();
    assert!(load().unwrap().program().is_some());
}

#[test]
fn a_missing_system_tells_how_to_get_the_plugin_with_the_default_one() {
    let (dir, path) = write_config("[profiles.default]\nsystem = \"none\"\n");
    let config = Config::load(Some(&path)).unwrap();
    let error = || {
        let [error] = &config.check(None)[..] else {
            panic!("one problem expected");
        };
        error.to_string()
    };
    let error_text = error();
    assert!(
        error_text.starts_with("no system none: run `"),
        "{error_text}"
    );
    let command = " plugin install https://github.com/toyboot4e/qlover-defaults`";
    assert!(error_text.ends_with(command), "{error_text}");
    write_plugin(&dir.path().join("plugins/qlover-defaults"));
    assert_eq!(error(), "no system none");
}

/// Checks that a system reads the files of a source wherever its own file is, and tells how to get
/// a missing source, once for all profiles.
#[proptest]
fn a_system_reads_the_files_of_a_source(in_folder: bool, fetched: bool, out: bool) {
    let (dir, path) = write_config(
        "[profiles.default]\nsystem = \"mine\"\n[profiles.other]\nsystem = \"p/mine\"\n",
    );
    // Windows shows the separators as they were joined.
    let plugin = dir.path().join("plugins").join("p");
    let file = if in_folder {
        "mine/system.toml"
    } else {
        "mine.toml"
    };
    write_system(&plugin.join(file), "Mine");
    let name = if out {
        "words:../cat.json"
    } else {
        "words:json/cat.json"
    };
    let toml = fs::read_to_string(plugin.join(file)).unwrap();
    fs::write(plugin.join(file), toml.replace("words.json", name)).unwrap();
    fs::write(plugin.join(file).with_file_name("commands.json"), "{}").unwrap();
    let rev = "a".repeat(40);
    let toml =
        format!("[systems]\nmine = {file:?}\n[sources.words]\ngit = \"url\"\nrev = {rev:?}\n");
    fs::write(plugin.join("plugin.toml"), toml).unwrap();
    if fetched {
        fs::create_dir_all(plugin.join("sources/words/json")).unwrap();
        let json = r#"{"KAT": "cat"}"#;
        fs::write(plugin.join("sources/words/json/cat.json"), json).unwrap();
    }

    let config = Config::load(Some(&path)).unwrap();
    let problems = config.check(None);
    if out {
        let is_outside = problems
            .iter()
            .all(|p| matches!(p, ConfigError::System { .. }));
        prop_assert!(is_outside && !problems.is_empty());
        return Ok(());
    }
    if !fetched {
        prop_assert_eq!(problems.len(), 1);
        let command = format!(" plugin fetch \"{}\"`", plugin.display());
        prop_assert!(problems[0].to_string().ends_with(&command));
        return Ok(());
    }
    prop_assert!(problems.is_empty(), "{:?}", problems);
    let setup = Setup::load(config, None).unwrap();
    let cat = setup.dicts.get(&outline("KAT"));
    prop_assert_eq!(cat.as_deref(), Some(&string("cat")));
    let source = DictionarySource::System(name.into());
    prop_assert!(DictionarySource::of_system(&setup.system).contains(&source));
    prop_assert_eq!(source.to_string(), format!("system:{name}"));
}

/// Checks that a profile names a dictionary of a plugin with the plugin, or without it if no other
/// has the name, and that its file is in the plugin or a source that is there.
#[proptest]
fn a_profile_names_a_dictionary_of_a_plugin(
    #[strategy(0..3usize)] plugins: usize,
    full: bool,
    in_source: bool,
    fetched: bool,
    out: bool,
) {
    let name = if full { "plugin:p0/cat" } else { "plugin:cat" };
    let written = name.to_owned();
    let (dir, path) = write_config(&format!("[profiles.default]\ndictionaries = [{name:?}]\n"));
    let out_of = if out { "../" } else { "" };
    let of_source = if in_source { "words:" } else { "" };
    let rev = "0".repeat(40);
    for i in 0..plugins {
        let plugin = dir.path().join(format!("plugins/p{i}"));
        let toml = format!(
            "[dictionaries]\ncat = \"{of_source}{out_of}cat.json\"\n\
             [sources.words]\ngit = \"url\"\nrev = {rev:?}\n"
        );
        fs::create_dir_all(&plugin).unwrap();
        fs::write(plugin.join("plugin.toml"), toml).unwrap();
        let json = format!(r#"{{"KAT": "cat {i}"}}"#);
        if in_source && fetched {
            fs::create_dir_all(plugin.join("sources/words")).unwrap();
            fs::write(plugin.join("sources/words/cat.json"), json).unwrap();
        } else if !in_source {
            fs::write(plugin.join("cat.json"), json).unwrap();
        }
    }

    let config = Config::load(Some(&path)).unwrap();
    let mut problems = config.check(None);
    if out && plugins > 0 {
        let outside = problems
            .iter()
            .filter(|p| matches!(p, ConfigError::Plugin { .. }));
        prop_assert_eq!(outside.count(), plugins);
        return Ok(());
    }
    let is_found = plugins == 1 || full && plugins > 0;
    if is_found && (!in_source || fetched) {
        prop_assert!(problems.is_empty(), "{:?}", problems);
        let setup = Setup::load(config, None).unwrap();
        let cat = setup.dicts.get(&outline("KAT"));
        prop_assert_eq!(cat.as_deref(), Some(&string("cat 0")));
        prop_assert_eq!(setup.profile.writable_dictionary(&setup.system), None);
        return Ok(());
    }
    prop_assert_eq!(problems.len(), 1);
    match problems.remove(0) {
        ConfigError::MissingSource { name, .. } => prop_assert!(is_found && name == "words"),
        ConfigError::UnknownDictionary(name) => {
            prop_assert_eq!(plugins, 0);
            prop_assert_eq!(format!("plugin:{name}"), written);
        }
        ConfigError::AmbiguousDictionary { among, .. } => {
            prop_assert!(!full);
            prop_assert_eq!(among, ["p0/cat", "p1/cat"]);
        }
        e => prop_assert!(false, "{e:?}"),
    }
}

/// Checks that a system and a dictionary in an optional source are listed only once it is there,
/// and that a profile that names them tells how to fetch it.
#[proptest]
fn what_needs_an_optional_source_is_listed_once_it_is_fetched(optional: bool, fetched: bool) {
    let (dir, path) = write_config(
        "[profiles.default]\nsystem = \"p/mine\"\n[profiles.other]\nsystem = \"test\"\n\
         dictionaries = [\"plugin:p/cat\"]\n",
    );
    let plugin = dir.path().join("plugins/p");
    let system = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plugins/test/english");
    fs::create_dir_all(&plugin).unwrap();
    let text = fs::read_to_string(system.join("system.toml")).unwrap();
    let mut system = text.parse::<toml_edit::DocumentMut>().unwrap();
    system["dictionaries"]["default"] =
        toml_edit::value(toml_edit::Array::from_iter(["words:cat.json"]));
    if let Some(orthography) = system.get_mut("orthography").and_then(|o| o.as_table_mut()) {
        orthography.remove("word_list");
    }
    fs::write(plugin.join("mine.toml"), system.to_string()).unwrap();
    let rev = "0".repeat(40);
    let toml = format!(
        "[systems]\nmine = \"mine.toml\"\n[dictionaries]\ncat = \"words:cat.json\"\n\
         [sources.words]\ngit = \"url\"\nrev = {rev:?}\noptional = {optional}\n"
    );
    fs::write(plugin.join("plugin.toml"), toml).unwrap();
    if fetched {
        fs::create_dir_all(plugin.join("sources/words")).unwrap();
        fs::write(plugin.join("sources/words/cat.json"), r#"{"KAT": "cat"}"#).unwrap();
    }

    let config = Config::load(Some(&path)).unwrap();
    let name = SystemSource("p/mine".into());
    prop_assert_eq!(config.systems().contains(&name), fetched || !optional);
    let plugins = config.plugins();
    let plugin = plugins.iter().find(|p| p.name() == "p").unwrap();
    let listed = plugin.dictionary_names().count() == 1;
    prop_assert_eq!(listed, fetched || !optional);
    // What the plugin has anyway stays apart from what the user fetched.
    prop_assert_eq!(config.basic_systems().contains(&name), !optional);
    prop_assert_eq!(plugin.basic_dictionary_names().count() == 1, !optional);
    let loaded = Setup::load(config, None).map(|_| ());
    match loaded {
        Ok(()) => prop_assert!(fetched),
        Err(e @ ConfigError::MissingSource { .. }) => {
            prop_assert!(!fetched);
            prop_assert_eq!(e.to_string().ends_with(" words`"), optional);
        }
        Err(e) => prop_assert!(false, "{e:?}"),
    }
}

#[test]
fn dictionaries_of_every_system_load_and_take_no_entries() {
    for name in ["english", "other", "affixes"] {
        let (_dir, path) = write_config(&format!("[profiles.default]\nsystem = \"{name}\"\n"));
        let config = Config::load(Some(&path)).unwrap();
        let setup = Setup::load(config, None).unwrap();
        for dict in &setup.dicts.stack {
            assert!(dict.longest_outline() > 0, "{name}");
        }
        assert_eq!(setup.profile.writable_dictionary(&setup.system), None);
    }
}

#[test]
fn listed_dictionaries_leave_out_unlisted_builtin_ones() {
    let (_dir, path) = write_config("[profiles.default]\ndictionaries = []\n");
    let config = Config::load(Some(&path)).unwrap();
    let dicts = config
        .profile(OLD_DEFAULT_PROFILE)
        .unwrap()
        .load_dictionaries(&english())
        .unwrap();
    assert_eq!(dicts.get(&outline("#SH")), None);
}

#[test]
fn unknown_builtin_dictionary_is_ignored() {
    let (_dir, path) = write_config("[profiles.default]\ndictionaries = [\"builtin:nope\"]\n");
    assert_eq!(ignored_lines(&path), [2]);
}

#[test]
fn empty_file_gives_an_empty_default_profile() {
    let (_dir, path) = write_config("");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.profile_name(None), DEFAULT_PROFILE);
    assert_eq!(config.profile(DEFAULT_PROFILE).unwrap(), Profile::default());
}

#[test]
fn a_file_of_an_earlier_version_keeps_its_default_profile() {
    for (text, name) in [
        ("", DEFAULT_PROFILE),
        ("[profiles.b]\n", DEFAULT_PROFILE),
        ("[profiles.default]\n", OLD_DEFAULT_PROFILE),
        ("[profiles.b]\n[profiles.default]\n", OLD_DEFAULT_PROFILE),
        ("default_profile = \"default\"\n", OLD_DEFAULT_PROFILE),
        (
            "[profiles.\"my profile\"]\n[profiles.default]\n",
            DEFAULT_PROFILE,
        ),
        (
            "[profiles.default]\n[profiles.\"my profile\"]\n",
            OLD_DEFAULT_PROFILE,
        ),
        ("default_profile = \"b\"\n[profiles.b]\n", "b"),
    ] {
        let (_dir, path) = write_config(text);
        let config = Config::load(Some(&path)).unwrap();
        assert_eq!(config.profile_name(None), name, "{text}");
        assert!(config.profile(name).is_ok(), "{text}");
    }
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
fn unknown_field_is_ignored() {
    let (_dir, path) = write_config("[profiles.a]\nchord-mode = \"first-up\"\n");
    assert_eq!(ignored_lines(&path), [2]);
}

/// Checks that another setting is saved next to a typo, which stays in the file.
#[test]
fn saving_keeps_what_is_ignored() {
    let text = "[profiles.a]\nchord-mode = \"first-up\"\n";
    let (_dir, path) = write_config(text);
    let mut config = Config::load(Some(&path)).unwrap();
    config
        .save_setting("a", Setting::ChordMode(ChordMode::AllKeysUp))
        .unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved, format!("{text}chord_mode = \"all-keys-up\"\n"));
}

/// Checks that qlover starts without a file that is not TOML, whatever profile it is to use, and
/// does not write to it.
#[test]
fn a_file_that_is_not_toml_starts_with_defaults_and_stays() {
    let text = "[profiles.a]\nundo_levels = \n";
    let (_dir, path) = write_config(text);
    for profile in [None, Some("a")] {
        let args = Args {
            config: Some(ConfigLocation::File(path.clone())),
            ..Args::default()
        };
        let (mut setup, problems) = Setup::start(args.start_config().unwrap(), profile).unwrap();
        assert!(matches!(*problems[0], ConfigError::Parse { .. }));
        assert_eq!(setup.profile_name, DEFAULT_PROFILE);
        assert!(matches!(
            setup
                .config
                .save_setting(DEFAULT_PROFILE, Setting::ChordMode(ChordMode::AllKeysUp)),
            Err(ConfigError::Edit { .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

/// Checks that a start reports the fields and the steno keys that are ignored, and keeps the
/// others.
#[test]
fn setup_starts_without_the_keys_that_do_not_fit() {
    let text = "typo = 1\n[keymap.english.keyboard]\nS- = [\"q\"]\nQ- = [\"w\"]\nT- = [\"none\"]\n";
    let (_dir, path) = write_config(text);
    let (setup, problems) = Setup::start(Config::load(Some(&path)).unwrap(), None).unwrap();
    assert!(matches!(
        problems.iter().map(|p| &**p).collect::<Vec<_>>()[..],
        [
            ConfigError::Ignored { line: 1, .. },
            ConfigError::Keymap { .. },
            ConfigError::Keymap { .. }
        ]
    ));
    assert!(!setup.system_missing);
    let keymaps = setup.config.keymaps(&setup.profile.system);
    assert_eq!(keymaps.keyboard.keys().collect::<Vec<_>>(), ["S-"]);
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
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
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
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
    assert!(matches!(
        profile.load_dictionaries(&english()),
        Err(ConfigError::Dictionary { .. })
    ));
}

#[test]
fn save_setting_keeps_the_rest_of_the_file() {
    let text = "# Comment.\ndefault_profile = \"a\"\n\n[profiles.a]\nchord_mode = \"first-up\" # Inline.\ndictionaries = [\"d.json\"]\n";
    let (_dir, path) = write_config(text);
    let mut config = Config::load(Some(&path)).unwrap();
    config
        .save_setting("a", Setting::ChordMode(ChordMode::AllKeysUp))
        .unwrap();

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
fn save_setting_creates_the_file_and_the_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("qlover").join("config.toml");
    let mut config = Config {
        path: path.clone(),
        file: Default::default(),
        problems: Vec::new(),
    };
    config
        .save_setting(
            OLD_DEFAULT_PROFILE,
            Setting::ChordMode(ChordMode::AllKeysUp),
        )
        .unwrap();

    let saved = fs::read_to_string(&path).unwrap();
    let (_, settings) = split_line(&saved);
    assert_eq!(
        settings,
        "[profiles.default]\nchord_mode = \"all-keys-up\"\n"
    );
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
fn xdg_dir_honors_only_absolute_paths(#[strategy("[a-z/]*")] dir: String) {
    let path = PathBuf::from(&dir);
    let platform = Some(PathBuf::from("platform"));
    let expected = if !cfg!(windows) && path.is_absolute() {
        Some(path)
    } else {
        platform.clone()
    };
    prop_assert_eq!(xdg_dir(Some(dir.into()), platform.clone()), expected);
    prop_assert_eq!(xdg_dir(None, platform.clone()), platform);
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
        config
            .profile(config.profile_name(None))
            .unwrap()
            .dictionaries,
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
    assert_eq!(
        setup.dicts.get(&outline("HRO*FR")).as_deref(),
        Some(&string("qlover"))
    );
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

#[cfg(not(windows))]
#[proptest]
fn a_shortened_path_is_the_same_path(
    is_in_home: bool,
    #[strategy("[a-z~]{0,4}(/[a-z~]{1,4}){0,3}")] rest: String,
) {
    let home = dirs::home_dir().unwrap();
    let base = if is_in_home { home } else { "/".into() };
    let path = base.join(rest.trim_start_matches('/'));
    let short = super::shorten_home(&path);
    prop_assert_eq!(expand_home(&short), path);
    prop_assert_eq!(short.starts_with('~'), is_in_home);
}

#[test]
fn a_failed_rename_names_both_unless_one_is_empty() {
    let message = super::rename_failure;
    assert_eq!(message("a", "b"), "failed to rename a to b");
    assert_eq!(message("a", ""), "failed to rename a");
}

#[test]
fn word_list_in_the_config_dir_confirms_the_orthography() {
    let (dir, path) = write_config("");
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(DEFAULT_PROFILE).unwrap();
    let without = config.load_system(&profile).unwrap();
    assert!(!without.orthography().has_words());
    assert_eq!(without.orthography().add_suffix("gentle", "ly"), "gently");

    fs::write(
        dir.path().join("american_english_words.txt"),
        "gentlely 1\n",
    )
    .unwrap();
    let with = config.load_system(&profile).unwrap();
    assert!(with.orthography().has_words());
    assert_eq!(with.orthography().add_suffix("gentle", "ly"), "gentlely");
    assert!(config.check(None).is_empty());
}

#[test]
fn word_list_in_the_system_folder_is_read_and_checked() {
    let (dir, path) = write_config("[profiles.default]\nsystem = \"mine\"\n");
    let system_dir = dir.path().join("mine");
    fs::create_dir(&system_dir).unwrap();
    let toml = ENGLISH_TOML.replace("american_english_words.txt", "words.txt");
    fs::write(system_dir.join("system.toml"), toml).unwrap();
    fs::write(system_dir.join("words.txt"), "gentlely 1\n").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
    let system = config.load_system(&profile).unwrap();
    assert_eq!(system.orthography().add_suffix("gentle", "ly"), "gentlely");

    fs::write(system_dir.join("words.txt"), "gentlely\n").unwrap();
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
        .profile(OLD_DEFAULT_PROFILE)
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
    assert_eq!(ignored_lines(&path).len(), 1);
}

#[test]
fn entries_go_to_the_first_dictionary_file() {
    let (dir, path) = write_config(
        "[profiles.default]\ndictionaries = [\"builtin:numbers\", \"user.json\", \"main.json\"]\n",
    );
    fs::write(dir.path().join("user.json"), "{\"KAT\": \"cat\"}").unwrap();
    let config = Config::load(Some(&path)).unwrap();
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
    let system = english();
    let (index, user) = profile.writable_dictionary(&system).unwrap();
    assert_eq!((index, user.clone()), (1, dir.path().join("user.json")));

    let changes = [(outline("TKOG"), Some(string("dog")))];
    super::edit_entries(&user, &changes, system.keyboard()).unwrap();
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
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
    let system = english();
    let dicts = profile.load_dictionaries(&system).unwrap();
    assert_eq!(dicts.stack.len(), 2);
    assert_eq!(dicts.get(&outline("KAT")).as_deref(), Some(&string("Cat")));
    assert_eq!(
        profile.writable_dictionary(&system),
        Some((1, dir.path().join("b.json")))
    );
}

#[test]
fn dictionary_table_with_unknown_fields_is_ignored() {
    let (_dir, path) =
        write_config("[profiles.default]\ndictionaries = [{ path = \"a.json\", on = true }]\n");
    assert_eq!(ignored_lines(&path), [2]);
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
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
    let mut dictionaries = profile.dictionary_sources(&english());
    dictionaries[0].enabled = false;
    config
        .save_dictionaries(OLD_DEFAULT_PROFILE, &dictionaries)
        .unwrap();

    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(
        saved,
        "[profiles.default]\ndictionaries = [{ path = \"system:commands.json\", enabled = false }, \"system:words.json\", \"builtin:numbers\"]\n"
    );
    let reloaded = Config::load(Some(&path)).unwrap();
    assert_eq!(
        reloaded.profile(OLD_DEFAULT_PROFILE).unwrap().dictionaries,
        Some(dictionaries)
    );
}

#[test]
fn reload_reads_the_edited_file_and_dictionaries() {
    let (dir, path) = write_config("[profiles.default]\ndictionaries = [\"a.json\"]\n");
    fs::write(dir.path().join("a.json"), "{\"KAT\": \"cat\"}").unwrap();
    let config = Config::load(Some(&path)).unwrap();

    fs::write(dir.path().join("a.json"), "{\"KAT\": \"kitty\"}").unwrap();
    let setup = Setup::reload(&config, OLD_DEFAULT_PROFILE).unwrap();
    assert_eq!(
        setup.dicts.get(&outline("KAT")).as_deref(),
        Some(&string("kitty"))
    );

    fs::write(&path, "[profiles.default]\nchord_mode = \"all-keys-up\"\n").unwrap();
    let setup = Setup::reload(&config, OLD_DEFAULT_PROFILE).unwrap();
    assert_eq!(setup.profile.chord_mode, ChordMode::AllKeysUp);
    assert_eq!(
        setup.dicts.get(&outline("KAT")).as_deref(),
        Some(&string("cat"))
    );

    fs::write(&path, "[profiles.default]\nchord_mode = \n").unwrap();
    assert!(matches!(
        Setup::reload(&config, OLD_DEFAULT_PROFILE),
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

#[test]
fn dictionary_of_another_type_is_an_error_naming_the_forms() {
    let (_dir, path) = write_config("[profiles.default]\ndictionaries = [1]\n");
    let report = Report::new(&Args {
        config: Some(ConfigLocation::File(path)),
        ..Args::default()
    });
    assert!(
        report
            .to_string()
            .contains("expected a dictionary path or a table of `path` and `enabled`"),
        "{report}"
    );
}

#[test]
fn default_dir_is_that_of_qlover_in_the_config_dir_of_the_user() {
    let dir = Config::default_dir().unwrap();
    assert!(dir.is_absolute());
    assert!(dir.ends_with("qlover"));
    let plugins = Config::default_plugins_dir().unwrap();
    assert!(plugins.is_absolute());
    assert!(plugins.ends_with("qlover/plugins"));
    let state = Config::default_state_path().unwrap();
    assert!(state.is_absolute());
    assert!(state.ends_with("qlover/state.toml"));
}

#[proptest]
fn saving_another_number_of_dictionaries_lists_the_new_ones(
    #[strategy(0..4usize)] before: usize,
    #[strategy(prop::collection::vec(any::<bool>(), 0..4))] after: Vec<bool>,
) {
    let entries = vec!["\"old.json\""; before].join(", ");
    let (dir, path) = write_config(&format!("[profiles.a]\ndictionaries = [{entries}]\n"));
    let mut config = Config::load(Some(&path)).unwrap();
    prop_assume!(before != after.len());
    let dictionaries = after
        .iter()
        .enumerate()
        .map(|(i, &enabled)| DictionaryConfig {
            source: DictionarySource::File(dir.path().join(format!("d{i}.json"))),
            enabled,
        })
        .collect::<Vec<_>>();
    config.save_dictionaries("a", &dictionaries).unwrap();
    let reloaded = Config::load(Some(&path)).unwrap();
    for config in [config, reloaded] {
        prop_assert_eq!(
            config.profile("a").unwrap().dictionaries,
            Some(dictionaries.clone())
        );
    }
}

#[test]
fn saving_leaves_a_file_that_cannot_be_read_alone() {
    let (_dir, path) = write_config("");
    let mut config = Config::load(Some(&path)).unwrap();
    let not_utf8 = b"# \xff\n";
    fs::write(&path, not_utf8).unwrap();
    assert!(matches!(
        config.save_setting(DEFAULT_PROFILE, Setting::ChordMode(ChordMode::AllKeysUp)),
        Err(ConfigError::Read { .. })
    ));
    assert_eq!(fs::read(&path).unwrap(), not_utf8);
}

/// Checks that the default profile is checked even if no file lists it.
#[test]
fn the_default_profile_is_checked_without_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let config = Config::load_dir(dir.path()).unwrap();
    assert!(config.check(None).is_empty());
    let plugin = dir.path().join("plugins/another");
    fs::create_dir_all(&plugin).unwrap();
    let toml = "[systems]\nenglish = \"english.toml\"\n";
    fs::write(plugin.join("plugin.toml"), toml).unwrap();
    let problems = config.check(None);
    assert!(
        matches!(problems[..], [ConfigError::AmbiguousSystem { .. }]),
        "{problems:?}"
    );
}

#[proptest]
fn saved_dictionaries_keep_their_paths_in_any_order(
    #[strategy(prop::collection::vec(any::<bool>(), 0..=4))] before: Vec<bool>,
    #[strategy(Just((0..6usize).collect::<Vec<_>>()).prop_shuffle())] order: Vec<usize>,
    #[strategy(0..=6usize)] kept: usize,
    multiline: bool,
) {
    let separator = if multiline { "\n  " } else { " " };
    let entries = before
        .iter()
        .enumerate()
        .map(|(i, &enabled)| {
            // qlover would write these paths without `./`, so a rewrite shows.
            if enabled {
                format!("{separator}\"./d{i}.json\"")
            } else {
                format!("{separator}{{ path = \"./d{i}.json\", enabled = false }}")
            }
        })
        .collect::<Vec<_>>();
    let text = format!("[profiles.a]\ndictionaries = [{}]\n", entries.join(","));
    let (dir, path) = write_config(&text);
    let mut config = Config::load(Some(&path)).unwrap();
    let written = |i: usize| {
        if i < before.len() {
            format!("./d{i}.json")
        } else {
            format!("d{i}.json")
        }
    };
    let dictionaries = order[..kept]
        .iter()
        .map(|&i| DictionarySource::File(dir.path().join(written(i))).into())
        .collect::<Vec<DictionaryConfig>>();
    config.save_dictionaries("a", &dictionaries).unwrap();

    let saved = fs::read_to_string(&path).unwrap();
    let found = saved
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let expected = order[..kept]
        .iter()
        .map(|&i| written(i))
        .collect::<Vec<_>>();
    prop_assert_eq!(found, expected, "{}", saved);
    for config in [config, Config::load(Some(&path)).unwrap()] {
        prop_assert_eq!(
            config.profile("a").unwrap().dictionaries,
            Some(dictionaries.clone())
        );
    }
}

#[proptest]
fn saving_the_same_dictionaries_leaves_the_file_as_written(
    #[strategy(prop::collection::vec(
        (prop::sample::select(vec!["", "  ", "\n    ", "\n# Comment.\n"]), any::<bool>()), 0..4,
    ))]
    entries: Vec<(&'static str, bool)>,
    #[strategy(prop::sample::select(vec!["", " ", "\n", ",\n"]))] end: &'static str,
) {
    let end = if entries.is_empty() { "" } else { end };
    let entries = entries
        .iter()
        .enumerate()
        .map(|(i, &(space, enabled))| {
            if enabled {
                format!("{space}\"d{i}.json\"")
            } else {
                format!("{space}{{ path = \"d{i}.json\", enabled = false }}")
            }
        })
        .collect::<Vec<_>>();
    let text = format!(
        "[profiles.a]\ndictionaries = [{}{end}]\n",
        entries.join(",")
    );
    let (_dir, path) = write_config(&text);
    let mut config = Config::load(Some(&path)).unwrap();
    let dictionaries = config.profile("a").unwrap().dictionaries.unwrap();
    config.save_dictionaries("a", &dictionaries).unwrap();
    prop_assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn saved_dictionaries_are_laid_out_as_the_list_was() {
    for (before, names, after) in [
        (
            r#"["a.json", "b.json"]"#,
            &["b.json", "a.json"][..],
            r#"["b.json", "a.json"]"#,
        ),
        (
            r#"["a.json"]"#,
            &["a.json", "b.json"],
            r#"["a.json", "b.json"]"#,
        ),
        (
            "[\n  \"a.json\",\n  \"b.json\",\n]",
            &["c.json", "b.json", "a.json"],
            "[\n  \"c.json\",\n  \"b.json\",\n  \"a.json\",\n]",
        ),
    ] {
        let text = |list: &str| format!("[profiles.a]\ndictionaries = {list}\n");
        let (dir, path) = write_config(&text(before));
        let mut config = Config::load(Some(&path)).unwrap();
        let dictionaries = names
            .iter()
            .map(|name| DictionarySource::File(dir.path().join(name)).into())
            .collect::<Vec<_>>();
        config.save_dictionaries("a", &dictionaries).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text(after));
    }
}

/// Any [`Setting`] of a profile.
pub(super) fn setting() -> impl Strategy<Value = Setting> {
    let ms = 0..5000u64;
    prop_oneof![
        "[a-z/]{1,9}".prop_map(|s| Setting::System(SystemSource(s.into()))),
        (prop::sample::select(&Machine::ALL), any::<bool>())
            .prop_map(|(machine, on)| Setting::Machine(machine, on)),
        any::<Option<u16>>()
            .prop_map(|n| Setting::BaudRate(n.and_then(|n| NonZeroU32::new(n.into())))),
        prop::sample::select(&BoardShape::ALL).prop_map(Setting::Board),
        prop::sample::select(&ChordMode::ALL).prop_map(Setting::ChordMode),
        prop::sample::select(&SpacePlacement::ALL).prop_map(Setting::SpacePlacement),
        any::<bool>().prop_map(Setting::StartCapitalized),
        any::<bool>().prop_map(Setting::StartAttached),
        any::<bool>().prop_map(Setting::UnicodeInput),
        any::<bool>().prop_map(Setting::DoubleTapRepeat),
        ms.clone().prop_map(Setting::RepeatDelayMs),
        ms.clone().prop_map(Setting::RepeatIntervalMs),
        (1..500usize).prop_map(|n| Setting::UndoLevels(n.try_into().unwrap())),
        ms.prop_map(Setting::KeyDelayMs),
        prop::option::of("[a-z]{2}(\\([a-z]{1,5}\\))?").prop_map(Setting::KeyboardLayout),
        any::<bool>().prop_map(Setting::LogStrokes),
        any::<bool>().prop_map(Setting::LogTranslations),
    ]
}

#[proptest]
fn the_keyboard_layouts_to_pick_have_the_one_in_use_once(
    #[strategy(prop::option::of("[a-z]{2,8}"))] current: Option<String>,
) {
    let layouts = Setting::keyboard_layouts(current.as_deref());
    prop_assert_eq!(&layouts[0], &None);
    prop_assert_eq!(layouts.iter().filter(|l| **l == current).count(), 1);
}

#[proptest]
fn saved_settings_read_back_and_leave_the_rest(
    #[strategy(prop::collection::vec(setting(), 0..8))] settings: Vec<Setting>,
) {
    let text = "# mine\n[profiles.a]\nundo_levels = 7 # few\n\n[profiles.b]\nkey_delay_ms = 3\n";
    let (_dir, path) = write_config(text);
    let mut config = Config::load(Some(&path)).unwrap();
    let mut expected = config.profile("a").unwrap();
    for setting in &settings {
        config.save_setting("a", setting.clone()).unwrap();
        setting.clone().apply(&mut expected);
        let is_shown = match setting {
            Setting::KeyboardLayout(_) | Setting::UnicodeInput(_) => {
                crate::output::layout::is_used()
            }
            _ => true,
        };
        prop_assert_eq!(expected.settings().contains(setting), is_shown);
    }
    let read = Config::load(Some(&path)).unwrap();
    prop_assert_eq!(read.profile("a").unwrap(), expected.clone());
    prop_assert_eq!(config.profile("a").unwrap(), expected);
    prop_assert_eq!(read.profile("b").unwrap().key_delay_ms, 3);
    let saved = fs::read_to_string(&path).unwrap();
    prop_assert!(
        saved.contains("# mine") && saved.contains("# few"),
        "{}",
        saved
    );
}

#[test]
fn the_default_profile_is_listed_and_can_change() {
    let (_dir, path) = write_config("[profiles.b]\n[profiles.z]\n");
    let mut config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.profile_names(), ["my profile", "b", "z"]);
    config.save_default_profile("z").unwrap();
    assert!(matches!(
        config.save_default_profile("none"),
        Err(ConfigError::UnknownProfile { .. })
    ));
    let read = Config::load(Some(&path)).unwrap();
    for config in [config, read] {
        assert_eq!(config.profile_name(None), "z");
        assert_eq!(config.profile_names(), ["b", "z"]);
    }
}

#[test]
fn modal_dictionaries_load_but_take_no_entries() {
    let (dir, path) =
        write_config("[profiles.default]\ndictionaries = [\"move.modal\", \"user.json\"]\n");
    fs::write(
        dir.path().join("move.modal"),
        r##"{"entry": {"STPH-R": "{#Left}"}, "dict": {"-R": "{#Left}"}}"##,
    )
    .unwrap();
    fs::write(dir.path().join("user.json"), "{}").unwrap();
    let setup = Setup::load(Config::load(Some(&path)).unwrap(), None).unwrap();
    assert_eq!(
        setup.dicts.get(&outline("STPH-R")).as_deref(),
        Some(&string("{#Left}"))
    );
    assert_eq!(setup.dicts.get(&outline("-R")), None);
    assert_eq!(
        setup.profile.writable_dictionary(&setup.system),
        Some((1, dir.path().join("user.json")))
    );
}

#[test]
fn a_user_interface_names_each_setting_and_its_value() {
    let shown = Profile::default().settings();
    let shown = shown.iter().map(|s| format!("{}: {s}", s.label()));
    // Whether there is a keyboard layout to set depends on the session of the tests.
    let of_layout = ["Keyboard layout: ", "Unicode input by "];
    let shown = shown.filter(|text| !of_layout.iter().any(|start| text.starts_with(start)));
    assert_eq!(
        shown.collect::<Vec<_>>(),
        [
            "System: english",
            "Chord mode: first-up",
            "Repeat a chord tapped and held: off",
            "Delay before repeating (ms): 200",
            "Time between repeats (ms): 30",
            "Use Plover HID keyboards: on",
            "Use Gemini PR keyboards: off",
            "Use TX Bolt keyboards: off",
            "Use Passport keyboards: off",
            "Use ProCAT keyboards: off",
            "Use Stentura keyboards: off",
            "Use ordinary keyboards: off",
            "Serial port speed (baud): of the protocol",
            "Keyboard display: Steno machine",
            "Spaces go: before words",
            "Capitalize the first word: off",
            "Attach the first word: off",
            "Strokes to undo: 100",
            "Delay after each key (ms): 20",
            "Log strokes to a file: off",
            "Log translations to a file: off",
        ]
    );
    let folder = Setting::System(SystemSource("systems/mine".into()));
    assert_eq!(folder.to_string(), "systems/mine");
}

#[proptest]
fn the_speeds_to_pick_from_have_the_one_in_use_once(current: Option<u32>) {
    let current = current.and_then(NonZeroU32::new);
    let speeds = Setting::baud_rates(current);
    prop_assert_eq!(speeds[0], None);
    prop_assert!(speeds.is_sorted_by(|a, b| a < b));
    for speed in [current, NonZeroU32::new(9600), NonZeroU32::new(38400)] {
        prop_assert!(speeds.contains(&speed));
    }
}

#[test]
fn a_user_interface_names_every_choice() {
    let boards = BoardShape::ALL.map(Setting::Board);
    let names = |settings: &[Setting]| {
        let names = settings.iter().map(ToString::to_string);
        names.collect::<Vec<_>>()
    };
    assert_eq!(
        names(&boards),
        [
            "Steno machine",
            "Uni v4",
            "Mejiro 31",
            "Jarne",
            "Leversteno",
            "Polyglot",
            "Asterisk / Picosteno",
            "Multisteno",
            "Ecosteno",
            "Jaffle",
            "Keyboard"
        ]
    );
}

#[test]
fn a_profile_is_copied_and_removed_without_touching_the_rest() {
    let text = "# mine\n[profiles.b]\nundo_levels = 7 # few\n\n# last\n[profiles.z]\n";
    let (_dir, path) = write_config(text);
    let mut config = Config::load(Some(&path)).unwrap();
    config.add_profile(" a b ", Some("b")).unwrap();
    let read = Config::load(Some(&path)).unwrap();
    for config in [&config, &read] {
        assert_eq!(config.profile_names(), ["my profile", "b", "z", "a b"]);
        assert_eq!(config.profile("a b").unwrap(), config.profile("b").unwrap());
    }
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.starts_with(text), "{written}");
    config.remove_profile("a b").unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap().trim_end(),
        text.trim_end()
    );

    for (name, from) in [(" ", "b"), ("b", "z"), ("my profile", "b"), ("new", "none")] {
        assert!(config.add_profile(name, Some(from)).is_err(), "{name:?}");
    }
    assert!(config.remove_profile("none").is_err());
    assert_eq!(
        fs::read_to_string(&path).unwrap().trim_end(),
        text.trim_end()
    );
}

#[test]
fn removing_the_default_profile_makes_another_one_the_default() {
    let (_dir, path) =
        write_config("default_profile = \"b\" # daily\n[profiles.b]\n[profiles.z]\n");
    let mut config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.default_without("z"), Some("b"));
    config.remove_profile("b").unwrap();
    for config in [&config, &Config::load(Some(&path)).unwrap()] {
        assert_eq!(config.profile_name(None), "z");
        assert_eq!(config.profile_names(), ["z"]);
    }
    assert!(matches!(
        config.remove_profile("z"),
        Err(ConfigError::OnlyProfile(_))
    ));
}

/// Checks that moves and new names keep the settings and comments of each profile, in the file too.
#[proptest]
fn profiles_are_moved_and_renamed_with_their_settings(
    #[strategy(prop::collection::vec((0..4usize, 0..5usize, any::<bool>()), 1..5))] edits: Vec<(
        usize,
        usize,
        bool,
    )>,
    #[strategy(0..5usize)] defined: usize,
) {
    let mut text = String::new();
    for (i, name) in ["default", "b", "c", "d"].into_iter().enumerate() {
        // One of them can be missing, but only the default profile is listed then.
        if i == defined && i == 0 {
            continue;
        }
        let header = format!("# {name}\n[profiles.{name}]\nundo_levels = {}\n", i + 1);
        text += &format!(
            "{header}[[profiles.{name}.dictionaries]]\npath = \"{}.json\"\n\n",
            i + 1
        );
        if i == 2 {
            text += "[app]\nalways_on_top = true\n\n";
        }
    }
    let (_dir, path) = write_config(&text);
    let mut config = Config::load(Some(&path)).unwrap();
    let owned = |config: &Config| {
        let names = config.profile_names().into_iter().map(str::to_owned);
        names.collect::<Vec<_>>()
    };
    let mut expected = owned(&config)
        .into_iter()
        .map(|name| (config.profile(&name).unwrap(), name))
        .collect::<Vec<_>>();
    prop_assert_eq!(expected.len(), 4);
    let mut start = 0;
    for (n, (from, to, rename)) in edits.into_iter().enumerate() {
        let name = expected[from].1.clone();
        if rename {
            let new = format!("new {n}");
            config.rename_profile(&name, &format!(" {new} ")).unwrap();
            expected[from].1 = new;
        } else {
            config.move_profile(&name, to).unwrap();
            let profile = expected.remove(from);
            let to = to.min(3);
            expected.insert(to, profile);
            start = if start == from {
                to
            } else {
                let start = start - usize::from(from < start);
                start + usize::from(to <= start)
            };
        }
        let read = Config::load(Some(&path)).unwrap();
        for config in [&config, &read] {
            let names = expected.iter().map(|e| e.1.clone()).collect::<Vec<_>>();
            prop_assert_eq!(owned(config), names);
            prop_assert_eq!(config.profile_name(None), &expected[start].1);
            for (profile, name) in &expected {
                prop_assert_eq!(&config.profile(name).unwrap(), profile);
            }
        }
        prop_assert!(read.app().always_on_top);
    }
    let written = fs::read_to_string(&path).unwrap();
    for (i, name) in ["b", "c", "d"].into_iter().enumerate() {
        let (_, below) = written.split_once(&format!("# {name}\n[")).unwrap();
        let (_, below) = below.split_once('\n').unwrap();
        prop_assert!(
            below.starts_with(&format!("undo_levels = {}\n", i + 2)),
            "{}",
            written
        );
    }
}

#[test]
fn a_moved_profile_keeps_its_comments_and_the_blank_lines_stay() {
    let text = "# b\n[profiles.b]\nundo_levels = 7 # few\n\n# z\n[profiles.z]\n";
    let (_dir, path) = write_config(&format!("default_profile = \"b\" # daily\n\n{text}"));
    let mut config = Config::load(Some(&path)).unwrap();
    config.move_profile("z", 0).unwrap();
    config.rename_profile("b", "a b").unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "default_profile = \"a b\" # daily\n\n# z\n[profiles.z]\n\n# b\n[profiles.\"a b\"]\nundo_levels = 7 # few\n"
    );
}

#[test]
fn a_profile_moved_to_the_top_takes_no_blank_line_there() {
    let text = "default_profile = \"b\"\n# b\n[profiles.b]\n\n# z\n[profiles.z]\n";
    let (_dir, path) = write_config(text);
    let mut config = Config::load(Some(&path)).unwrap();
    config.move_profile("z", 0).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "default_profile = \"b\"\n# z\n[profiles.z]\n\n# b\n[profiles.b]\n"
    );
}

#[test]
fn what_is_between_moved_profiles_stays_there() {
    let profile = |name: &str| {
        format!("[profiles.{name}]\n\n[[profiles.{name}.dictionaries]]\npath = \"{name}.json\"\n")
    };
    let (b, z) = (profile("b"), profile("z"));
    let app = "[app]\nalways_on_top = true\n";
    let (_dir, path) = write_config(&format!("default_profile = \"b\"\n\n{b}\n{app}\n{z}"));
    let mut config = Config::load(Some(&path)).unwrap();
    config.move_profile("z", 0).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("default_profile = \"b\"\n\n{z}\n{app}\n{b}")
    );
}

#[test]
fn inline_profiles_are_moved_and_renamed() {
    let (_dir, path) =
        write_config("profiles = { default = {}, b = { undo_levels = 7 }, c = {} }\n");
    let mut config = Config::load(Some(&path)).unwrap();
    config.move_profile("c", 0).unwrap();
    config.rename_profile("b", "z").unwrap();
    for config in [&config, &Config::load(Some(&path)).unwrap()] {
        assert_eq!(config.profile_names(), ["c", "default", "z"]);
        assert_eq!(config.profile("z").unwrap().undo_levels.get(), 7);
    }
}

#[test]
fn a_profile_takes_no_blank_or_taken_name() {
    let text = "[profiles.b]\n[profiles.z]\n";
    let (_dir, path) = write_config(text);
    let mut config = Config::load(Some(&path)).unwrap();
    for (name, new) in [("b", " "), ("b", "z"), ("b", "my profile"), ("none", "new")] {
        assert!(config.rename_profile(name, new).is_err(), "{name} {new}");
    }
    assert!(config.move_profile("none", 0).is_err());
    config.rename_profile("b", " b ").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn the_default_profile_stays_first_once_it_is_written() {
    let (_dir, path) = write_config("[profiles.b]\n");
    let mut config = Config::load(Some(&path)).unwrap();
    config
        .save_setting(DEFAULT_PROFILE, Setting::StartCapitalized(true))
        .unwrap();
    for config in [&config, &Config::load(Some(&path)).unwrap()] {
        assert_eq!(config.profile_names(), ["my profile", "b"]);
    }
}

#[test]
fn profiles_grow_from_a_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::load_dir(dir.path()).unwrap();
    config.add_profile("work", None).unwrap();
    assert_eq!(config.profile_names(), ["my profile", "work"]);
    config.remove_profile(DEFAULT_PROFILE).unwrap();
    let read = Config::load_dir(dir.path()).unwrap();
    assert_eq!(read.profile_names(), ["work"]);
    assert_eq!(read.profile_name(None), "work");
}

/// Checks that a kind of device is read once its setting is on, whatever the others are, but that
/// serial ports are read as one of them only, also once the file is read again.
#[proptest(cases = 32)]
fn devices_turn_on_and_off_by_their_settings(
    #[strategy(prop::collection::vec((prop::sample::select(&Machine::ALL), any::<bool>()), 0..8))]
    steps: Vec<(Machine, bool)>,
) {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::load_dir(dir.path()).unwrap();
    let mut expected = BTreeSet::from(["plover-hid"]);
    for (machine, on) in steps {
        config
            .save_setting(DEFAULT_PROFILE, Setting::Machine(machine, on))
            .unwrap();
        expected.remove(machine.name());
        if on {
            expected.retain(|name| {
                !machine.is_serial() || Machine::SERIAL.iter().all(|m| m.name() != *name)
            });
            expected.insert(machine.name());
        }
        for config in [&config, &Config::load_dir(dir.path()).unwrap()] {
            let inputs = config.profile(DEFAULT_PROFILE).unwrap().inputs();
            for machine in Machine::ALL {
                let is_on = expected.contains(machine.name());
                prop_assert_eq!(inputs.has_machine(machine), is_on);
                let port = DeviceInfo::serial_port(machine, "COM3");
                prop_assert_eq!(inputs.has(&port), is_on);
            }
        }
    }
}

#[test]
fn the_first_of_several_serial_machines_counts() {
    let text = "[profiles.default]\nstentura = true\ntx_bolt = true\n";
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("config.toml"), text).unwrap();
    let config = Config::load_dir(dir.path()).unwrap();
    let profile = config.profile(OLD_DEFAULT_PROFILE).unwrap();
    assert_eq!(profile.inputs().serial, Some(Machine::TxBolt));
    let on = profile.settings().into_iter().filter(
        |setting| matches!(setting, Setting::Machine(machine, true) if machine.is_serial()),
    );
    assert_eq!(
        on.collect::<Vec<_>>(),
        [Setting::Machine(Machine::TxBolt, true)]
    );
}

#[test]
fn a_device_shows_by_its_name() {
    let mut port = DeviceInfo::serial_port(Machine::GeminiPr, "COM3");
    assert_eq!(port.to_string(), "COM3");
    port.name = "Arduino Uno".to_owned();
    assert_eq!(port.to_string(), "Arduino Uno (COM3)");
    port.name = "USB Serial Device (COM3)".to_owned();
    assert_eq!(port.to_string(), "USB Serial Device (COM3)");
    assert_eq!(DeviceInfo::keyboard().to_string(), "Keyboard");
}

/// Any [`AppSetting`].
pub(crate) fn app_setting() -> impl Strategy<Value = AppSetting> {
    prop_oneof![
        prop::sample::select(&Language::ALL).prop_map(AppSetting::Language),
        prop::sample::select(&Appearance::ALL).prop_map(AppSetting::Appearance),
        prop::sample::select(&WindowLayout::ALL).prop_map(AppSetting::Layout),
        any::<bool>().prop_map(AppSetting::AlwaysOnTop),
        any::<bool>().prop_map(AppSetting::StartMinimized),
        any::<bool>().prop_map(AppSetting::KeepRunning),
        any::<bool>().prop_map(AppSetting::CheckUpdates),
    ]
}

#[proptest]
fn saved_app_settings_read_back_and_leave_the_rest(
    #[strategy(prop::collection::vec(app_setting(), 0..8))] settings: Vec<AppSetting>,
    written: bool,
) {
    let app = if written {
        "\n[app]\nalways_on_top = true # mine\n"
    } else {
        ""
    };
    let text = format!("[profiles.a]\nundo_levels = 7 # few\n{app}");
    let (_dir, path) = write_config(&text);
    let mut config = Config::load(Some(&path)).unwrap();
    let mut expected = AppSettings {
        always_on_top: written,
        ..AppSettings::default()
    };
    for &setting in &settings {
        config.save_app_setting(setting).unwrap();
        setting.apply(&mut expected);
    }
    let read = Config::load(Some(&path)).unwrap();
    prop_assert_eq!(config.app(), expected);
    prop_assert_eq!(read.app(), expected);
    prop_assert_eq!(read.profile("a").unwrap(), config.profile("a").unwrap());
    let saved = fs::read_to_string(&path).unwrap();
    prop_assert!(saved.contains("7 # few"), "{}", saved);
    prop_assert_eq!(saved.contains("# mine"), written, "{}", saved);
    if settings.is_empty() {
        prop_assert_eq!(saved, text);
    }
}

#[proptest]
fn an_app_setting_that_cannot_be_saved_still_holds(
    #[strategy(app_setting())] setting: AppSetting,
    not_toml: bool,
) {
    let (_dir, path) = write_config("");
    let mut config = Config::load(Some(&path)).unwrap();
    let broken = if not_toml { "not toml" } else { "app = 1\n" };
    fs::write(&path, broken).unwrap();
    let mut expected = AppSettings::default();
    setting.apply(&mut expected);
    prop_assert!(config.save_app_setting(setting).is_err());
    prop_assert_eq!(config.app(), expected);
    prop_assert_eq!(fs::read_to_string(&path).unwrap(), broken);
}

#[test]
fn a_user_interface_names_each_app_setting_and_its_value() {
    let names = [
        AppSetting::Language(Language::Japanese),
        AppSetting::Appearance(Appearance::Dark),
        AppSetting::Layout(WindowLayout::Rows),
        AppSetting::AlwaysOnTop(true),
        AppSetting::StartMinimized(false),
        AppSetting::KeepRunning(true),
        AppSetting::CheckUpdates(true),
    ]
    .map(|s| format!("{}: {s}", s.label()));
    assert_eq!(
        names,
        [
            "Language: 日本語",
            "Appearance: dark",
            "Layout: rows",
            "Keep above other windows: on",
            "Start minimized: off",
            "Keep running when the window closes: on",
            "Look for new versions at start and once a day: on"
        ]
    );
}

#[test]
fn a_table_of_a_profile_is_copied_next_to_it() {
    let text = "[profiles.a]\nundo_levels = 7\n\n[[profiles.a.dictionaries]]\npath = \"a.json\"\n\n[profiles.z]\n";
    let (_dir, path) = write_config(text);
    let mut config = Config::load(Some(&path)).unwrap();
    config.add_profile("b", Some("a")).unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    let copy = saved.strip_prefix(text).unwrap();
    let (profile, table) = ("[profiles.b]", "[[profiles.b.dictionaries]]");
    assert!(copy.find(profile).unwrap() < copy.find(table).unwrap());
    let read = Config::load(Some(&path)).unwrap();
    assert_eq!(read.profile("b").unwrap(), read.profile("a").unwrap());
}

#[test]
fn check_reports_the_keymap_of_each_system_once() {
    let bad = |name: &str| format!("[keymap.{name}.plover-hid]\n\"Q-\" = [\"T-\"]\n");
    let profile = |name: &str, system: &str| format!("[profiles.{name}]\nsystem = \"{system}\"\n");
    let profiles = profile("a", "english") + &profile("b", "test/english") + &profile("c", "other");
    let (_dir, path) = write_config(&(profiles + &bad("english") + &bad("other")));
    let problems = Config::load(Some(&path)).unwrap().check(Some("a"));
    let systems = problems.iter().map(|p| match p {
        ConfigError::Keymap { system, .. } => system.to_string(),
        p => panic!("{p:?}"),
    });
    assert_eq!(systems.collect::<Vec<_>>(), ["test/english", "test/other"]);
}

/// Checks that a system has one keymap by any of its names, and that saving it goes to the table
/// that the user wrote.
#[proptest(cases = 32)]
fn the_names_of_a_system_share_its_keymap(
    #[strategy(prop::sample::select(vec!["english", "test/english"]))] written: &'static str,
    #[strategy(prop::sample::select(vec!["english", "test/english"]))] used: &'static str,
    exists: bool,
) {
    let table = format!("[keymap.\"{written}\".keyboard]\nS- = [\"q\"]\n");
    let (_dir, path) = write_config(if exists { &table } else { "" });
    let mut config = Config::load(Some(&path)).unwrap();
    let source = |name: &str| SystemSource(name.into());
    let keymap = |key: &str| Keymap::from([("S-".to_owned(), vec![key.to_owned()])]);
    let saved = |config: &Config, name| config.keymaps(&source(name)).keyboard;
    prop_assert_eq!(
        saved(&config, used),
        if exists { keymap("q") } else { Keymap::new() }
    );
    config
        .save_keymap(&source(used), Machine::Keyboard, &keymap("a"))
        .unwrap();
    let read = Config::load(Some(&path)).unwrap();
    for config in [&config, &read] {
        for name in ["english", "test/english"] {
            prop_assert_eq!(saved(config, name), keymap("a"));
        }
        prop_assert_eq!(saved(config, "other"), Keymap::new());
    }
    let name = if exists { written } else { "test/english" };
    let text = fs::read_to_string(&path).unwrap();
    prop_assert_eq!(
        text.replace("[keymap.english.", "[keymap.\"english\"."),
        format!("[keymap.\"{name}\".keyboard]\nS- = [\"a\"]\n")
    );
}

#[proptest]
fn the_settings_of_a_section_are_listed_together(
    #[strategy(prop::collection::vec(setting(), 0..4))] settings: Vec<Setting>,
) {
    let mut profile = Profile::default();
    settings.into_iter().for_each(|s| s.apply(&mut profile));
    let settings = profile.settings();
    let mut sections = settings.iter().map(Setting::section).collect::<Vec<_>>();
    sections.dedup();
    prop_assert_eq!(sections, ["System", "Devices", "Output", "Log files"]);
}

#[proptest]
fn setup_starts_with_the_dictionaries_that_load(
    #[strategy(proptest::collection::vec((0..3_u8, any::<bool>()), 0..6))] dictionaries: Vec<(
        u8,
        bool,
    )>,
) {
    let entries = dictionaries.iter().enumerate();
    let entries = entries.map(|(i, (_, on))| format!("{{ path = \"{i}.json\", enabled = {on} }}"));
    let list = entries.collect::<Vec<_>>().join(", ");
    let (dir, path) = write_config(&format!("[profiles.default]\ndictionaries = [{list}]\n"));
    for (i, (state, _)) in dictionaries.iter().enumerate() {
        let text = match state {
            0 => continue,
            1 => "not a dictionary",
            _ => r#"{"KAT": "cat"}"#,
        };
        fs::write(dir.path().join(format!("{i}.json")), text).unwrap();
    }
    let (setup, problems) = Setup::start(Config::load(Some(&path)).unwrap(), None).unwrap();
    let broken = dictionaries.iter().filter(|d| d.0 < 2).count();
    prop_assert_eq!(problems.len(), broken);
    prop_assert_eq!(setup.dicts.stack.len(), dictionaries.len());
    for (dict, (state, enabled)) in setup.dicts.stack.iter().zip(&dictionaries) {
        prop_assert_eq!(dict.enabled, *enabled);
        prop_assert_eq!(dict.longest_outline(), usize::from(*state == 2));
    }
    prop_assert_eq!(Setup::load(setup.config, None).is_ok(), broken == 0);
}

#[test]
fn setup_starts_without_the_default_profile_but_not_without_a_given_one() {
    for (text, name) in [
        (
            "default_profile = \"none\"\n[profiles.b]\n[profiles.a]\n",
            "b",
        ),
        ("default_profile = \"none\"\n", DEFAULT_PROFILE),
    ] {
        let (_dir, path) = write_config(text);
        let config = Config::load(Some(&path)).unwrap();
        let (setup, problems) = Setup::start(config.clone(), None).unwrap();
        assert_eq!(setup.profile_name, name);
        assert!(matches!(*problems[0], ConfigError::UnknownProfile { .. }));
        assert_eq!(problems.len(), 1);
        assert!(matches!(
            Setup::start(config, Some("none")),
            Err(ConfigError::UnknownProfile { .. })
        ));
    }
}

/// Checks that renaming a dictionary keeps the rest of the file, and that what cannot be renamed
/// changes nothing.
#[test]
fn a_dictionary_is_renamed_in_every_profile() {
    let text = "[profiles.a]\ndictionaries = [\n  \"x.json\", # mine\n  \"y.json\",\n]\n\n[profiles.b]\ndictionaries = [{ path = \"./x.json\", enabled = false }, \"builtin:numbers\"]\n";
    let (dir, path) = write_config(text);
    for name in ["x.json", "y.json"] {
        fs::write(dir.path().join(name), "{}").unwrap();
    }
    let mut config = Config::load(Some(&path)).unwrap();
    let source = |name: &str| DictionarySource::File(dir.path().join(name));
    for name in [
        "",
        " ",
        ".json",
        "a/b.json",
        "../b.json",
        "a:b.json",
        "y.json",
    ] {
        assert!(
            config.rename_dictionary(&source("x.json"), name).is_err(),
            "{name}"
        );
    }
    let outside = DictionarySource::File(std::env::temp_dir().join("x.json"));
    for other in [
        outside,
        DictionarySource::Builtin(Builtin::Numbers),
        source("none.json"),
    ] {
        assert!(config.rename_dictionary(&other, "z.json").is_err());
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert!(dir.path().join("x.json").exists());

    let new = config
        .rename_dictionary(&source("x.json"), "X.json")
        .unwrap();
    let new = config.rename_dictionary(&new, "z.json").unwrap();
    assert_eq!(new, source("z.json"));
    assert!(dir.path().join("z.json").exists());
    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(
        written,
        text.replace("./x.json", "z.json")
            .replace("x.json", "z.json")
    );
}
