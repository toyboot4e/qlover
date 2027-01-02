use std::{fs, path::Path, time::Duration};

use proptest::prelude::*;
use test_strategy::proptest;

use super::{Change, EntryError, Session, shortest_end};
use crate::{
    Engine, EntryField,
    config::{
        Config, ConfigError, Setting, Setup, SpacePlacement, SystemSource,
        app::{AppSetting, AppSettings},
        test::app_setting,
    },
    input::{
        Inputs, Machine,
        chord::ChordMode,
        plover_hid::{Bitmask, key_bit},
    },
    model::{
        board::BoardShape,
        dictionary::{Outline, Output},
        entries::FoundEntry,
        formatting::OutputCommand,
        keymap::DeviceKeys,
        keys::LetterWithSide,
        systems::{
            StenoSystem,
            test::{ENGLISH_TOML, other},
        },
    },
    output::{self, Key, Modifiers, layout::LayoutChars},
};

/// Creates a directory with a configuration file and dictionaries named `d<i>.json`, which map
/// `KAT` to `d<i>` and `TKOG` to a command.
fn directory(config: &str, dictionaries: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("config.toml"), config).unwrap();
    for i in 0..dictionaries {
        write_dictionary(dir.path(), i, &format!("d{i}"));
    }
    dir
}

/// Writes the dictionary `d<i>.json` with a text for `KAT`.
fn write_dictionary(dir: &Path, i: usize, text: &str) {
    let json = format!("{{\"KAT\": \"{text}\", \"TKOG\": \"{{PLOVER:d{i}}}\"}}");
    fs::write(dir.join(format!("d{i}.json")), json).unwrap();
}

/// Starts a [`Session`] and its [`Engine`] from the configuration of a directory.
fn start(dir: &Path) -> (Session, Engine) {
    let setup = Setup::load(Config::load_dir(dir).unwrap(), None).unwrap();
    let (session, start) = Session::new(setup);
    (session, start.engine())
}

/// Strokes `steno` and returns the edits to type.
fn stroke(engine: &mut Engine, steno: &str) -> Vec<OutputCommand> {
    let stroke = engine.system.keyboard().parse_stroke(steno).unwrap();
    engine.stroke(stroke).1
}

/// Applies a [`Change`] that must have been saved.
fn apply(change: Change, engine: &mut Engine) {
    change.saved.unwrap();
    change.update.apply(engine);
}

fn text(s: &str) -> Vec<OutputCommand> {
    vec![OutputCommand::Text(s.to_owned())]
}

/// Checks that short names are ends of the full ones, and stay distinct.
#[proptest]
fn short_names_tell_dictionaries_apart(
    #[strategy(prop::collection::btree_set("(system:)?(a:)?([ab]/){0,3}[ab]", 1..8))]
    names: std::collections::BTreeSet<String>,
) {
    let short = |name: &String| {
        let others = names.iter().filter(|other| *other != name).cloned();
        shortest_end(name, &others.collect::<Vec<_>>()).to_owned()
    };
    let shortened = names.iter().map(short).collect::<Vec<_>>();
    for (name, short) in names.iter().zip(&shortened) {
        prop_assert!(name.ends_with(short.as_str()));
        prop_assert_eq!(shortened.iter().filter(|s| *s == short).count(), 1);
    }
}

#[test]
fn short_names_go_back_to_the_first_difference() {
    let name = "system:source:folder/dictionaries/base.json";
    for (other, short) in [
        (
            "system:source:folder/dictionaries/numbers.json",
            "base.json",
        ),
        ("my-base.json", "base.json"),
        ("base.json", "dictionaries/base.json"),
        (
            "system:other/dictionaries/base.json",
            "folder/dictionaries/base.json",
        ),
    ] {
        assert_eq!(shortest_end(name, &[other.to_owned()]), short);
    }
    assert_eq!(
        shortest_end("system:base.json", &["base.json".to_owned()]),
        "system:base.json"
    );
}

/// Change of the dictionaries, with indices to be taken modulo their number.
#[derive(Debug, Clone)]
enum Step {
    Enable(usize, bool),
    Insert(usize, usize),
    Remove(usize),
    Move(usize, usize),
    Focus(Option<EntryField>),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (any::<usize>(), any::<bool>()).prop_map(|(i, on)| Step::Enable(i, on)),
        (any::<usize>(), 0..5usize).prop_map(|(at, i)| Step::Insert(at, i)),
        any::<usize>().prop_map(Step::Remove),
        (any::<usize>(), any::<usize>()).prop_map(|(a, b)| Step::Move(a, b)),
        prop::sample::select(vec![
            None,
            Some(EntryField::Outline),
            Some(EntryField::Text)
        ])
        .prop_map(Step::Focus),
    ]
}

/// Checks that an engine changed step by step has the dictionaries of one started from the file.
#[proptest]
fn dictionary_changes_leave_the_engine_as_a_restart_does(
    #[strategy(prop::collection::vec(step(), 0..12))] steps: Vec<Step>,
) {
    let config = "[profiles.default]\ndictionaries = [\"d0.json\", \"d1.json\", \"d2.json\"]\n";
    let dir = directory(config, 5);
    let (mut session, mut engine) = start(dir.path());
    for step in steps {
        let len = session.dictionaries().len();
        match step {
            Step::Insert(at, i) => {
                let name = format!(" d{i}.json ");
                match session.insert_dictionary(at % (len + 1), &name) {
                    Ok(change) => apply(change, &mut engine),
                    Err(ConfigError::DictionaryTwice(_)) => {}
                    Err(e) => panic!("{e}"),
                }
            }
            Step::Focus(field) => engine.focus_entry(field),
            _ if len == 0 => {}
            Step::Enable(i, on) => apply(session.enable_dictionary(i % len, on), &mut engine),
            Step::Remove(i) => apply(session.remove_dictionary(i % len), &mut engine),
            Step::Move(a, b) => apply(session.move_dictionary(a % len, b % len), &mut engine),
        }
        let (restarted, mut fresh) = start(dir.path());
        prop_assert_eq!(restarted.dictionaries(), session.dictionaries());
        prop_assert_eq!(restarted.writable(), session.writable());
        for steno in ["KAT", "TKOG"] {
            let outline = Outline(vec![steno.to_owned()]);
            prop_assert_eq!(
                engine.dictionaries().get(&outline),
                fresh.dictionaries().get(&outline)
            );
        }
        // Commands translate in every field, by the same precedence.
        let commands = |engine: &mut Engine| {
            let mut output = stroke(engine, "TKOG");
            output.retain(|c| matches!(c, OutputCommand::Command(_)));
            output
        };
        prop_assert_eq!(commands(&mut engine), commands(&mut fresh));
    }
}

#[test]
fn a_dictionary_that_cannot_be_added_changes_nothing() {
    let dir = directory("[profiles.default]\ndictionaries = [\"d0.json\"]\n", 1);
    fs::write(dir.path().join("bad.json"), "[]").unwrap();
    let (mut session, _) = start(dir.path());
    let before = session.dictionaries().to_vec();
    assert!(matches!(
        session.add_dictionary("none.json"),
        Err(ConfigError::Read { .. })
    ));
    assert!(matches!(
        session.add_dictionary("bad.json"),
        Err(ConfigError::Dictionary { .. })
    ));
    assert!(matches!(
        session.add_dictionary("builtin:nope"),
        Err(ConfigError::UnknownBuiltin(_))
    ));
    assert_eq!(session.dictionaries(), before);
}

#[test]
fn an_unsaved_change_still_holds() {
    let dir = directory("[profiles.default]\ndictionaries = [\"d0.json\"]\n", 1);
    let (mut session, mut engine) = start(dir.path());
    fs::write(dir.path().join("config.toml"), "not toml").unwrap();
    let Change { update, saved } = session.enable_dictionary(0, false);
    assert!(saved.is_err());
    update.apply(&mut engine);
    assert!(!session.dictionaries()[0].enabled);
    assert_eq!(stroke(&mut engine, "KAT"), text(" KAT"));
}

#[proptest]
fn reloading_keeps_the_translations_unless_the_system_changed(
    dictionaries_only: bool,
    other_system: bool,
) {
    let dir = directory("[profiles.default]\ndictionaries = [\"d0.json\"]\n", 1);
    let (mut session, mut engine) = start(dir.path());
    stroke(&mut engine, "KAT");

    write_dictionary(dir.path(), 0, "new");
    let system = if other_system {
        fs::create_dir(dir.path().join("mine")).unwrap();
        fs::write(dir.path().join("mine/system.toml"), ENGLISH_TOML).unwrap();
        "system = \"mine\"\n"
    } else {
        ""
    };
    let config = format!(
        "[profiles.default]\n{system}chord_mode = \"all-keys-up\"\nspace_placement = \"after\"\ndictionaries = [\"d0.json\"]\n"
    );
    fs::write(dir.path().join("config.toml"), config).unwrap();
    let update = if dictionaries_only {
        session.reload_dictionaries()
    } else {
        session.reload()
    };
    update.unwrap().apply(&mut engine);

    let mode = if dictionaries_only {
        ChordMode::FirstUp
    } else {
        ChordMode::AllKeysUp
    };
    prop_assert_eq!(session.chord_mode(), mode);
    prop_assert_eq!(engine.chord_mode(), mode);
    let undone = stroke(&mut engine, "*");
    let kept = dictionaries_only || !other_system;
    prop_assert_eq!(undone.is_empty(), !kept, "{:?}", undone);
    let expected = if dictionaries_only { " new" } else { "new " };
    prop_assert_eq!(stroke(&mut engine, "KAT"), text(expected));
}

#[test]
fn a_file_that_fails_to_load_changes_nothing() {
    let dir = directory("[profiles.default]\ndictionaries = [\"d0.json\"]\n", 1);
    let (mut session, _) = start(dir.path());
    let before = session.dictionaries().to_vec();
    fs::write(dir.path().join("config.toml"), "not toml").unwrap();
    assert!(session.reload().is_err());
    assert!(session.switch_dir("/no/such/directory").is_err());
    fs::remove_file(dir.path().join("d0.json")).unwrap();
    assert!(session.reload_dictionaries().is_err());
    assert_eq!(session.dictionaries(), before);
}

#[test]
fn switching_directories_starts_their_default_profile() {
    let dir = directory("[profiles.default]\ndictionaries = [\"d0.json\"]\n", 1);
    let (mut session, mut engine) = start(dir.path());
    let other = directory(
        "default_profile = \"b\"\n[profiles.b]\nchord_mode = \"all-keys-up\"\ndictionaries = [\"d1.json\"]\n",
        2,
    );
    let update = session.switch_dir(&format!(" {} ", other.path().display()));
    update.unwrap().apply(&mut engine);
    assert_eq!(session.profile_name(), "b");
    assert_eq!(session.config().dir(), other.path());
    assert_eq!(engine.chord_mode(), ChordMode::AllKeysUp);
    assert_eq!(stroke(&mut engine, "KAT"), text(" d1"));

    let change = session.set(Setting::ChordMode(ChordMode::FirstUp)).unwrap();
    apply(change, &mut engine);
    assert_eq!(engine.chord_mode(), ChordMode::FirstUp);
    let (restarted, _) = start(other.path());
    assert_eq!(restarted.chord_mode(), ChordMode::FirstUp);
}

#[test]
fn entries_go_to_the_first_enabled_file_and_translate_at_once() {
    let dir = directory(
        "[profiles.default]\ndictionaries = [\"builtin:numbers\", \"d0.json\", \"d1.json\"]\n",
        2,
    );
    let (mut session, mut engine) = start(dir.path());
    apply(session.enable_dictionary(1, false), &mut engine);
    let (message, update) = session.add_entry(2, "PWAT/-S", " bats ").unwrap();
    assert_eq!(message, "added PWAT/-S → bats to d1.json");
    update.apply(&mut engine);
    let outline = Outline(vec!["PWAT".to_owned(), "-S".to_owned()]);
    let bats = Output::String("bats".to_owned());
    assert_eq!(engine.dictionaries().get(&outline).as_deref(), Some(&bats));
    assert_eq!(
        start(dir.path()).1.dictionaries().get(&outline).as_deref(),
        Some(&bats)
    );

    assert!(matches!(
        session.add_entry(2, "XYZ", "a"),
        Err(EntryError::Outline(_))
    ));
    assert!(matches!(
        session.add_entry(2, "KAT", " "),
        Err(EntryError::NoText)
    ));
    // These are builtin, disabled and missing.
    for index in [0, 1, 3] {
        assert!(matches!(
            session.add_entry(index, "KAT", "a"),
            Err(EntryError::NoDictionary)
        ));
    }
}

#[test]
fn settings_of_the_profile_reach_the_engine() {
    let config = "[profiles.default]\ndictionaries = [\"d0.json\"]\nkey_delay_ms = 7\nundo_levels = 2\nkeyboard_layout = \"de\"\n";
    let dir = directory(config, 1);
    let (mut session, mut engine) = start(dir.path());
    assert_eq!(engine.key_delay, Duration::from_millis(7));
    assert_eq!(engine.keyboard_layout.as_deref(), Some("de"));
    for _ in 0..4 {
        stroke(&mut engine, "KAT");
    }
    let undone = (0..4).filter(|_| !stroke(&mut engine, "*").is_empty());
    assert_eq!(undone.count(), 2);

    let config = "[profiles.default]\nundo_levels = 0\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    session.reload().unwrap();
    assert_eq!(session.take_problems().len(), 1);
}

#[test]
fn a_setting_applies_at_once_and_after_a_restart() {
    let dir = directory("[profiles.default]\ndictionaries = [\"d0.json\"]\n", 1);
    let (mut session, mut engine) = start(dir.path());
    let after = Setting::SpacePlacement(SpacePlacement::After);
    apply(session.set(after).unwrap(), &mut engine);
    assert_eq!(stroke(&mut engine, "KAT"), text("d0 "));
    let (restarted, mut engine) = start(dir.path());
    assert_eq!(restarted.settings(), session.settings());
    assert_eq!(stroke(&mut engine, "KAT"), text("d0 "));
}

#[test]
fn another_profile_of_the_system_keeps_the_translations() {
    let config = "[profiles.default]\ndictionaries = [\"d0.json\"]\n[profiles.b]\ndictionaries = [\"d1.json\"]\n";
    let dir = directory(config, 2);
    let (mut session, mut engine) = start(dir.path());
    stroke(&mut engine, "KAT");
    session.switch_profile("b").unwrap().apply(&mut engine);
    assert_eq!(session.profile_name(), "b");
    assert!(!stroke(&mut engine, "*").is_empty());
    assert_eq!(stroke(&mut engine, "KAT"), text(" d1"));

    assert!(session.switch_profile("none").is_err());
    assert_eq!(session.profile_name(), "b");
    assert_eq!(start(dir.path()).0.profile_name(), "default");
    session.save_default_profile().unwrap();
    assert_eq!(start(dir.path()).0.profile_name(), "b");
}

#[test]
fn devices_and_a_board_reach_the_engine_and_the_frontend() {
    let dir = directory(
        "[profiles.default]\ndictionaries = []\nserial_ports = [\"/dev/ttyS0\"]\nbaud_rate = 19200\n",
        0,
    );
    let (mut session, mut engine) = start(dir.path());
    let before = session.board();
    for setting in [
        Setting::Machine(Machine::PloverHid, false),
        Setting::Machine(Machine::GeminiPr, true),
        Setting::Machine(Machine::Keyboard, true),
        Setting::Board(BoardShape::UniV4),
    ] {
        apply(session.set(setting).unwrap(), &mut engine);
    }
    let expected = Inputs {
        plover_hid: false,
        serial: Some(Machine::GeminiPr),
        keyboard: true,
        serial_ports: vec!["/dev/ttyS0".to_owned()],
        baud_rate: std::num::NonZeroU32::new(19200),
    };
    assert_eq!(engine.inputs(), &expected);
    assert_ne!(session.board(), before);
    let (restarted, engine) = start(dir.path());
    assert_eq!(engine.inputs(), &expected);
    assert_eq!(restarted.board(), session.board());
}

#[test]
fn the_default_dictionaries_follow_the_system() {
    let config = r#"[profiles.default]
dictionaries = ["d0.json", { path = "system:words.json", enabled = false }, "builtin:numbers", "d1.json"]

[profiles.files]
dictionaries = ["d0.json"]

[profiles.listed]
dictionaries = ["system:commands.json", "system:words.json", "builtin:numbers"]

[profiles.unlisted]
"#;
    let dir = directory(config, 2);
    let (mut session, mut engine) = start(dir.path());
    let to = |system: &str| Setting::System(SystemSource(system.into()));
    let names = |session: &Session| {
        let dictionaries = session.dictionaries().iter();
        dictionaries
            .map(|d| session.config().source_name(&d.source))
            .collect::<Vec<_>>()
    };
    let defaults = [
        "system:commands.json",
        "system:words.json",
        "builtin:numbers",
    ];
    let others = ["system:words.json", "system:repeat.modal"];

    apply(session.set(to("other")).unwrap(), &mut engine);
    let expected = [&["d0.json"], &others[..], &["d1.json"]].concat();
    assert_eq!(names(&session), expected);
    assert_eq!(engine.system.name(), other().name());
    assert_eq!(engine.dictionaries().stack.len(), expected.len());
    let (restarted, _) = start(dir.path());
    assert_eq!(names(&restarted), expected);
    assert_eq!(restarted.settings(), session.settings());

    // Files alone stay before those of the system.
    let _ = session.switch_profile("files").unwrap();
    let change = session.set(to("other")).unwrap();
    change.saved.unwrap();
    assert_eq!(names(&session), [&["d0.json"], &others[..]].concat());

    // A list of nothing but the default dictionaries changes in the file too.
    let _ = session.switch_profile("listed").unwrap();
    assert_eq!(names(&session), defaults);
    let change = session.set(to("other")).unwrap();
    change.saved.unwrap();
    let _ = session.reload().unwrap();
    assert_eq!(names(&session), others);

    // A profile without a list still has none in the file.
    let _ = session.switch_profile("unlisted").unwrap();
    for (system, defaults) in [("other", &others[..]), ("english", &defaults[..])] {
        let change = session.set(to(system)).unwrap();
        change.saved.unwrap();
        assert_eq!(names(&session), defaults);
        let profile = session.config().reload().unwrap().profile("unlisted");
        assert_eq!(profile.unwrap().dictionaries, None);
    }
}

/// Checks that another system brings all of its default dictionaries in their order, whatever the
/// profile lists, and that the files of the user stay as they are.
#[proptest(cases = 48)]
fn another_system_brings_all_its_dictionaries_in_order(
    #[strategy(prop::sample::subsequence(
        vec!["d0.json", "d1.json", "system:commands.json", "system:words.json", "builtin:numbers"],
        0..=5,
    ).prop_shuffle())]
    listed: Vec<&'static str>,
) {
    let dir = directory(
        &format!("[profiles.default]\ndictionaries = {listed:?}\n"),
        2,
    );
    let (mut session, mut engine) = start(dir.path());
    let names = |session: &Session| {
        let dictionaries = session.dictionaries().iter();
        dictionaries
            .map(|d| session.config().source_name(&d.source))
            .collect::<Vec<_>>()
    };
    let is_file = |name: &&str| name.starts_with('d');
    let files = listed.iter().copied().filter(is_file).collect::<Vec<_>>();
    let defaults = [
        ("other", &["system:words.json", "system:repeat.modal"][..]),
        (
            "english",
            &[
                "system:commands.json",
                "system:words.json",
                "builtin:numbers",
            ],
        ),
    ];
    for (system, defaults) in defaults {
        let system = Setting::System(SystemSource(system.into()));
        apply(session.set(system).unwrap(), &mut engine);
        let names = names(&session);
        let first = names.iter().position(|name| name == defaults[0]).unwrap();
        prop_assert_eq!(&names[first..first + defaults.len()], defaults);
        let kept = names.iter().map(String::as_str).filter(is_file);
        prop_assert_eq!(kept.collect::<Vec<_>>(), &files[..]);
        prop_assert_eq!(names.len(), files.len() + defaults.len());
        prop_assert_eq!(engine.dictionaries().stack.len(), names.len());
        let (restarted, _) = start(dir.path());
        prop_assert_eq!(restarted.dictionaries(), session.dictionaries());
    }
}

#[test]
fn the_system_in_use_has_its_full_name() {
    let dir = directory("[profiles.default]\ndictionaries = [\"d0.json\"]\n", 1);
    let (session, _) = start(dir.path());
    let english = SystemSource("test/english".into());
    assert!(
        session
            .settings()
            .contains(&Setting::System(english.clone()))
    );
    let systems = session.systems();
    assert_eq!(systems, session.config().systems());
    assert!(systems.contains(&english));
    // The plugins are those that the systems come from.
    let of_plugins = session.plugins().iter().flat_map(|plugin| {
        let names = plugin.system_names();
        names.map(|name| SystemSource(format!("{}/{name}", plugin.name()).into()))
    });
    assert_eq!(of_plugins.collect::<Vec<_>>(), systems);
}

#[test]
fn a_system_that_cannot_be_read_changes_nothing() {
    let dir = directory("[profiles.default]\ndictionaries = [\"d0.json\"]\n", 1);
    let (mut session, _) = start(dir.path());
    let before = session.settings();
    let missing = SystemSource("none".into());
    assert!(session.set(Setting::System(missing)).is_err());
    assert_eq!(session.settings(), before);
    assert_eq!(start(dir.path()).0.settings(), before);
}

#[test]
fn unused_dictionaries_are_those_to_add() {
    let config = "[profiles.default]\ndictionaries = [\"system:words.json\", \"dict/d1.json\"]\n";
    // Those beside the configuration file are not in the folder of the dictionaries.
    let dir = directory(config, 1);
    let folder = dir.path().join("dict");
    fs::create_dir_all(folder.join("deep")).unwrap();
    for i in 0..3 {
        write_dictionary(&folder, i, "mine");
    }
    write_dictionary(&folder.join("deep"), 3, "deep");
    let (mut session, mut engine) = start(dir.path());
    let unused = session.unused_dictionaries();
    // The empty one has nothing to add.
    assert_eq!(
        unused,
        [
            "dict/d0.json",
            "dict/d2.json",
            "builtin:numbers",
            "system:commands.json",
            "system:extra.json"
        ]
    );
    for (i, name) in unused.iter().enumerate() {
        let change = session.add_dictionary(name).unwrap();
        apply(change, &mut engine);
        assert_eq!(session.unused_dictionaries(), unused[i + 1..]);
    }
}

#[test]
fn a_dictionary_of_the_user_shows_without_its_folder_unless_another_has_its_name() {
    let config = "[profiles.default]\ndictionaries = [\"dict/d0.json\"]\n";
    let dir = directory(config, 1);
    let folder = dir.path().join("dict");
    fs::create_dir(&folder).unwrap();
    write_dictionary(&folder, 0, "mine");
    let (mut session, mut engine) = start(dir.path());
    let source = session.dictionaries()[0].source.clone();
    assert_eq!(session.short_name(&source), "d0.json");
    apply(session.add_dictionary("d0.json").unwrap(), &mut engine);
    assert_eq!(session.short_name(&source), "dict/d0.json");
}

#[test]
fn a_dictionary_of_a_plugin_is_added_once_and_survives_another_system() {
    let dir = directory("[profiles.default]\ndictionaries = [\"plugin:cat\"]\n", 0);
    let plugin = dir.path().join("plugins/p");
    fs::create_dir_all(&plugin).unwrap();
    let toml = "[dictionaries]\ncat = \"cat.json\"\ndog = \"dog.json\"\n";
    fs::write(plugin.join("plugin.toml"), toml).unwrap();
    for name in ["cat", "dog"] {
        fs::write(plugin.join(format!("{name}.json")), "{}").unwrap();
    }
    let (mut session, mut engine) = start(dir.path());
    let unused = session.unused_dictionaries();
    assert!(unused.contains(&"plugin:p/dog".to_owned()));
    assert!(!unused.contains(&"plugin:p/cat".to_owned()));
    assert!(matches!(
        session.add_dictionary("plugin:p/cat"),
        Err(ConfigError::DictionaryTwice(_))
    ));
    let change = session.add_dictionary("plugin:p/dog").unwrap();
    apply(change, &mut engine);
    let sources = |session: &Session| {
        let sources = session.dictionaries().iter().map(|d| d.source.to_string());
        let sources = sources.filter(|s| s.starts_with("plugin:"));
        sources.collect::<Vec<_>>()
    };
    let before = sources(&session);
    assert_eq!(before.len(), 2);
    let change = session
        .set(Setting::System(SystemSource("other".into())))
        .unwrap();
    apply(change, &mut engine);
    assert_eq!(sources(&session), before);
    assert_eq!(sources(&start(dir.path()).0), before);
}

#[test]
fn a_renamed_profile_stays_in_use() {
    let config = "[profiles.default]\ndictionaries = []\n[profiles.b]\ndictionaries = []\n";
    let dir = directory(config, 0);
    let (mut session, _) = start(dir.path());
    session.rename_profile("b", "c").unwrap();
    assert_eq!(session.profile_name(), "default");
    session.rename_profile("default", " a ").unwrap();
    session.move_profile("a", 1).unwrap();
    assert!(session.rename_profile("a", "c").is_err());
    assert_eq!(session.profile_name(), "a");
    assert_eq!(session.config().profile_names(), ["c", "a"]);
    assert!(session.reload().is_ok());
    assert_eq!(start(dir.path()).0.profile_name(), "a");
}

#[test]
fn profiles_are_added_and_removed_while_in_use() {
    let config = "[profiles.default]\ndictionaries = [\"d0.json\"]\n[profiles.broken]\ndictionaries = [\"none.json\"]\n";
    let dir = directory(config, 1);
    let (mut session, mut engine) = start(dir.path());
    stroke(&mut engine, "KAT");
    session.copy_profile("work ").unwrap().apply(&mut engine);
    assert_eq!(session.profile_name(), "work");
    assert_eq!(session.dictionaries().len(), 1);
    assert!(session.copy_profile("work").is_err());
    assert!(session.add_profile("work").is_err());
    session.add_profile("fresh").unwrap();
    assert_eq!(session.profile_name(), "work");
    let _ = session.switch_profile("fresh").unwrap();
    assert!(
        session
            .dictionaries()
            .iter()
            .all(|d| d.source.writable().is_none())
    );
    session
        .remove_profile("fresh")
        .unwrap()
        .unwrap()
        .apply(&mut engine);
    session.switch_profile("work").unwrap().apply(&mut engine);

    // The default profile takes over, and undo still reaches the word typed before.
    let update = session.remove_profile("work").unwrap().unwrap();
    update.apply(&mut engine);
    assert_eq!(session.profile_name(), "default");
    assert_eq!(
        engine.last_entry(),
        Some((EntryField::Text, "d0".to_owned()))
    );

    // The only other profile does not load.
    assert!(session.remove_profile("default").is_err());
    assert_eq!(session.config().profile_names(), ["default", "broken"]);
    assert!(session.remove_profile("broken").unwrap().is_none());
    assert_eq!(session.config().profile_names(), ["default"]);
    assert_eq!(start(dir.path()).0.config().profile_names(), ["default"]);
}

#[test]
fn the_board_shown_is_that_of_the_profile() {
    let dir = directory("", 0);
    let (mut session, _) = start(dir.path());
    assert_eq!(session.board_shape(), BoardShape::StenoMachine);
    let change = session.set(Setting::Board(BoardShape::UniV4)).unwrap();
    change.saved.unwrap();
    assert_eq!(session.board_shape(), BoardShape::UniV4);
}

#[test]
fn entries_change_and_undo_in_the_file_and_the_engine() {
    let dir = directory(
        "[profiles.default]\ndictionaries = [\"builtin:numbers\", \"d0.json\", \"d1.json\"]\n",
        2,
    );
    let (mut session, mut engine) = start(dir.path());
    let entry = |dictionary, outline: &str, text: &str| FoundEntry {
        dictionary,
        outline: Outline(vec![outline.to_owned()]),
        text: text.to_owned(),
    };
    /// Returns the texts of outlines in `d1.json`, which must be the same in the engine.
    fn texts(dir: &Path, engine: &Engine) -> [Option<String>; 2] {
        let read = start(dir).1;
        ["KAT", "PWAT"].map(|o| {
            let outline = Outline(vec![o.to_owned()]);
            let get = |e: &Engine| e.dictionaries().stack[2].get(&outline).cloned();
            assert_eq!(get(engine), get(&read), "{o}");
            get(engine).map(|Output::String(text)| text)
        })
    }
    let some = |s: &str| Some(s.to_owned());
    assert!(!session.can_undo_entry());
    assert!(matches!(session.undo_entry(), Err(EntryError::NoUndo)));

    // A disabled dictionary can change too.
    apply(session.enable_dictionary(2, false), &mut engine);
    let replaced = session.replace_entry(&entry(2, "KAT", "d1"), "PWAT", " a\\nb ");
    replaced.unwrap().1.apply(&mut engine);
    assert_eq!(texts(dir.path(), &engine), [None, some("a\nb")]);
    let replaced = session.replace_entry(&entry(2, "PWAT", "a\\nb"), "PWAT", "bat");
    replaced.unwrap().1.apply(&mut engine);
    assert_eq!(texts(dir.path(), &engine), [None, some("bat")]);
    let removed = session.remove_entry(&entry(2, "PWAT", "bat")).unwrap();
    assert_eq!(removed.0, "removed PWAT → bat");
    removed.1.apply(&mut engine);
    assert_eq!(texts(dir.path(), &engine), [None, None]);

    // Undo finds the dictionary where it moved.
    apply(session.move_dictionary(2, 0), &mut engine);
    session.undo_entry().unwrap().1.apply(&mut engine);
    apply(session.move_dictionary(0, 2), &mut engine);
    assert_eq!(texts(dir.path(), &engine), [None, some("bat")]);
    for expected in [[None, some("a\nb")], [some("d1"), None]] {
        assert!(session.can_undo_entry());
        session.undo_entry().unwrap().1.apply(&mut engine);
        assert_eq!(texts(dir.path(), &engine), expected);
    }
    assert!(!session.can_undo_entry());
    for expected in [[None, some("a\nb")], [None, some("bat")], [None, None]] {
        assert!(session.can_redo_entry());
        session.redo_entry().unwrap().1.apply(&mut engine);
        assert_eq!(texts(dir.path(), &engine), expected);
    }
    assert!(matches!(session.redo_entry(), Err(EntryError::NoRedo)));
    session.undo_entry().unwrap().1.apply(&mut engine);
    assert!(session.can_redo_entry());

    assert!(matches!(
        session.remove_entry(&entry(0, "#S", "1")),
        Err(EntryError::ReadOnly(_))
    ));
    session
        .add_entry(1, "PWAT", "bat")
        .unwrap()
        .1
        .apply(&mut engine);
    assert!(!session.can_redo_entry());
    apply(session.remove_dictionary(1), &mut engine);
    assert!(matches!(
        session.undo_entry(),
        Err(EntryError::NoDictionary)
    ));
}

/// Checks that a keymap reaches the engine and the board, for its system alone.
#[proptest]
fn the_keymap_of_the_system_reaches_the_engine_and_the_board(
    #[strategy(prop::sample::select(vec!["S2-", "*1", "X1"]))] device_key: &'static str,
    at_start: bool,
    other_system: bool,
) {
    let config = "[profiles.default]\ndictionaries = [\"d0.json\"]\n";
    let remapped = format!("{config}[keymap.english.plover-hid]\n\"-Z\" = [{device_key:?}]\n");
    let dir = directory(if at_start { &remapped } else { config }, 1);
    let (mut session, mut engine) = start(dir.path());
    if !at_start {
        stroke(&mut engine, "KAT");
        fs::write(dir.path().join("config.toml"), &remapped).unwrap();
        session.reload().unwrap().apply(&mut engine);
        prop_assert!(stroke(&mut engine, "*").is_empty());
    }
    if other_system {
        for name in ["other", "english"] {
            let system = Setting::System(SystemSource(name.into()));
            apply(session.set(system).unwrap(), &mut engine);
            prop_assert_eq!(
                session.keymaps().is_changed(Machine::PloverHid),
                name == "english"
            );
        }
    }
    let bit = |name| 1 << key_bit(name).unwrap();
    let z = LetterWithSide::parse("-Z").unwrap();
    prop_assert_eq!(engine.system.hid_to_keys(bit(device_key)), [z]);
    prop_assert_eq!(engine.system.hid_to_keys(bit("-Z")), []);
    let (restarted, _) = start(dir.path());
    prop_assert_eq!(session.board(), restarted.board());
}

/// Any change of the keymaps, with `None` for one that resets the machine.
type KeyEdit = (Machine, Option<(usize, Option<usize>)>);

fn key_edit() -> impl Strategy<Value = KeyEdit> {
    let key = (0..64usize, prop::option::of(0..23usize));
    (
        prop::sample::select(&Machine::ALL),
        prop::option::weighted(0.9, key),
    )
}

/// Checks that each change of a key reaches the engine and the file, for the machine alone.
#[proptest(cases = 64)]
fn changed_keys_are_saved_for_their_machine(
    #[strategy(prop::collection::vec(key_edit(), 1..8))] edits: Vec<KeyEdit>,
    keyboard: bool,
) {
    let config = format!(
        "# Mine.\n[profiles.default]\nkeyboard = {keyboard} # this one\ndictionaries = [\"d0.json\"]\n\n[app]\n"
    );
    let dir = directory(&config, 1);
    let (mut session, mut engine) = start(dir.path());
    let mut expected = Machine::ALL.map(|m| DeviceKeys::of(&*engine.system, m));
    stroke(&mut engine, "KAT");
    for (edited, change) in edits {
        let keys = expected.iter_mut().find(|k| k.machine() == edited).unwrap();
        let mut keymaps = session.keymaps().clone();
        let change = match change {
            Some((bit, key)) => {
                let key = key.map(|i| session.layout().keys[i]);
                keys.set(bit, key);
                session.set_key(&mut keymaps, edited, bit, key)
            }
            None => {
                *keys = DeviceKeys::of(&*engine.system, edited);
                session.reset_keymap(&mut keymaps, edited)
            }
        };
        apply(change, &mut engine);
        let (restarted, restarted_engine) = start(dir.path());
        for keys in &expected {
            let machine = keys.machine();
            prop_assert_eq!(&session.device_keys(machine), keys);
            prop_assert_eq!(&restarted.device_keys(machine), keys);
            let changed = *keys != *session.keymaps().system_keys(machine);
            prop_assert_eq!(session.keymaps().is_changed(machine), changed);
        }
        for keys in &expected {
            prop_assert_eq!(engine.device_keys(keys.machine()), keys);
            prop_assert_eq!(restarted_engine.device_keys(keys.machine()), keys);
        }
        prop_assert_eq!(session.board(), restarted.board());
    }
    prop_assert!(!stroke(&mut engine, "*").is_empty(), "nothing to undo");
    for machine in Machine::ALL {
        let mut keymaps = session.keymaps().clone();
        apply(session.reset_keymap(&mut keymaps, machine), &mut engine);
    }
    let text = fs::read_to_string(dir.path().join("config.toml")).unwrap();
    prop_assert_eq!(text, config);
}

#[test]
fn a_changed_key_of_another_system_waits_for_it() {
    let dir = directory("[profiles.default]\ndictionaries = []\n", 0);
    let (mut session, mut engine) = start(dir.path());
    let mine = session.system_name().clone();
    let systems = session.systems();
    let other = systems.iter().find(|s| s.to_string().contains("other"));
    let other = other.unwrap();
    let mut keymaps = session.keymaps_of(other).unwrap();
    let bit = Machine::Keyboard.key_bit("space").unwrap();
    let key = Some(keymaps.layout().keys[0]);
    let before = Machine::ALL.map(|m| engine.device_keys(m).clone());
    let change = session.set_key(&mut keymaps, Machine::Keyboard, bit, key);
    apply(change, &mut engine);
    assert_eq!(keymaps.device_keys(Machine::Keyboard).get(bit), key);
    assert_eq!(Machine::ALL.map(|m| engine.device_keys(m).clone()), before);
    assert_eq!(*session.keymaps().system(), mine);
    assert!(!session.keymaps().is_changed(Machine::Keyboard));

    let read = session.keymaps_of(other).unwrap();
    assert_eq!(read.device_keys(Machine::Keyboard).get(bit), key);
    apply(
        session.set(Setting::System(other.clone())).unwrap(),
        &mut engine,
    );
    assert_eq!(engine.device_keys(Machine::Keyboard).get(bit), key);
}

#[test]
fn a_changed_key_is_written_as_one_would() {
    let config = "[profiles.default]\ndictionaries = []\n\n[profiles.other]\n";
    let dir = directory(config, 0);
    let (mut session, mut engine) = start(dir.path());
    let s = LetterWithSide::parse("S-");
    let mut set = |name: &str, key| {
        let bit = Machine::Keyboard.key_bit(name).unwrap();
        let mut keymaps = session.keymaps().clone();
        let change = session.set_key(&mut keymaps, Machine::Keyboard, bit, key);
        apply(change, &mut engine);
    };
    set("space", s);
    set("a", None);
    assert_eq!(
        fs::read_to_string(dir.path().join("config.toml")).unwrap(),
        "[profiles.default]\ndictionaries = []\n\n[profiles.other]\n\n[keymap.\"test/english\".keyboard]\nS- = [\"q\", \"space\"]\n"
    );
}

#[test]
fn a_keymap_that_does_not_fit_the_system_is_reported_once_and_changes_nothing() {
    let config = "[profiles.default]\ndictionaries = [\"d0.json\"]\n";
    let dir = directory(config, 1);
    let (mut session, _) = start(dir.path());
    let before = session.board();
    let bad = format!("{config}[keymap.english.plover-hid]\n\"Q-\" = [\"T-\"]\n");
    fs::write(dir.path().join("config.toml"), bad).unwrap();
    session.reload().unwrap();
    assert!(matches!(
        *session.take_problems()[0],
        ConfigError::Keymap { .. }
    ));
    assert!(session.take_problems().is_empty());
    assert_eq!(session.board(), before);
}

#[proptest(cases = 32)]
fn chords_are_logged_next_to_the_configuration_as_the_profile_says(
    strokes: bool,
    translations: bool,
    #[strategy("[a-z]{1,8}\\.txt")] name: String,
) {
    let config =
        format!("[profiles.default]\ndictionaries = [\"d0.json\"]\nlog_file = \"{name}\"\n");
    let dir = directory(&config, 1);
    let (mut session, mut engine) = start(dir.path());
    for setting in [
        Setting::LogStrokes(strokes),
        Setting::LogTranslations(translations),
    ] {
        apply(session.set(setting).unwrap(), &mut engine);
    }
    for bits in [1 << key_bit("K-").unwrap(), 0] {
        engine.update_keys(Bitmask(bits), Duration::ZERO);
    }
    let lines = fs::read_to_string(dir.path().join(name)).unwrap_or_default();
    prop_assert_eq!(lines.contains(" Stroke("), strokes);
    prop_assert_eq!(lines.contains(" Translation("), translations);
}

#[proptest(cases = 32)]
fn settings_of_the_application_hold_in_every_profile(
    #[strategy(app_setting())] setting: AppSetting,
) {
    let dir = directory("[profiles.default]\ndictionaries = []\n", 0);
    let (mut session, _) = start(dir.path());
    let mut expected = AppSettings::default();
    setting.apply(&mut expected);
    session.set_app(setting).unwrap();
    prop_assert_eq!(session.config().app(), expected);
    let _ = session.copy_profile("other").unwrap();
    prop_assert_eq!(session.config().app(), expected);
    prop_assert_eq!(start(dir.path()).0.config().app(), expected);
}

#[proptest(cases = 32)]
fn a_paper_tape_is_saved_where_its_message_tells(
    #[strategy(prop::collection::vec("[A-Z ]{1,9}", 1..5))] lines: Vec<String>,
) {
    let dir = directory("", 0);
    let (session, _) = start(dir.path());
    let message = session
        .save_paper_tape(lines.iter().map(String::as_str))
        .unwrap();
    let path = message.strip_prefix("saved the strokes to ").unwrap();
    prop_assert!(Path::new(path).starts_with(dir.path().join("paper-tapes")));
    prop_assert_eq!(fs::read_to_string(path).unwrap(), lines.join("\n") + "\n");
}

/// Starts a [`Session`] of a profile whose system `mine` is missing, and its [`Engine`].
fn start_without_system(dir: &Path) -> (Session, Engine) {
    let (setup, problems) = Setup::start(Config::load_dir(dir).unwrap(), None).unwrap();
    assert!(matches!(*problems[0], ConfigError::UnknownSystem { .. }));
    assert_eq!(problems.len(), 1);
    let (session, start) = Session::new(setup);
    let engine = start.engine();
    assert!(engine.system.hid_to_keys(u64::MAX).is_empty());
    (session, engine)
}

#[test]
fn a_missing_system_leaves_the_keys_in_their_places() {
    for shape in BoardShape::ALL.map(BoardShape::name) {
        let config =
            |system| format!("[profiles.default]\nsystem = \"{system}\"\nboard = \"{shape}\"\n");
        let (missing, english) = (
            directory(&config("mine"), 0),
            directory(&config("english"), 0),
        );
        let session = start_without_system(missing.path()).0;
        assert_eq!(session.board(), start(english.path()).0.board(), "{shape}");
    }
}

/// Way to read the system of a [`Session`] again.
type Reload = fn(&mut Session) -> Result<super::Update, ConfigError>;

#[test]
fn a_missing_system_is_read_once_it_is_there() {
    let config = "[profiles.default]\nsystem = \"mine\"\ndictionaries = [\"d0.json\"]\n";
    let reloads: [Reload; 3] = [Session::reload, Session::reload_dictionaries, |session| {
        let change = session.set(Setting::System(SystemSource("mine".into())))?;
        change.saved.map(|()| change.update)
    }];
    for reload in reloads {
        let dir = directory(config, 1);
        let (mut session, mut engine) = start_without_system(dir.path());
        assert!(reload(&mut session).is_err());
        fs::create_dir(dir.path().join("systems")).unwrap();
        fs::write(dir.path().join("systems/mine.toml"), ENGLISH_TOML).unwrap();
        reload(&mut session).unwrap().apply(&mut engine);
        assert!(!engine.system.hid_to_keys(u64::MAX).is_empty());
        assert_eq!(stroke(&mut engine, "KAT"), text(" d0"));
    }
}

#[test]
fn reloading_the_plugins_reads_new_and_changed_ones() {
    let config = "[profiles.default]\nsystem = \"mine/steno\"\ndictionaries = [\"d0.json\"]\n";
    let dir = directory(config, 1);
    let (mut session, mut engine) = start_without_system(dir.path());
    let install = |name: &str, system: &str| {
        let plugin = dir.path().join("plugins").join(name);
        fs::create_dir_all(&plugin).unwrap();
        let toml = "[systems]\nsteno = \"steno.toml\"\n";
        fs::write(plugin.join("plugin.toml"), toml).unwrap();
        fs::write(plugin.join("steno.toml"), system).unwrap();
    };
    let has = |session: &Session, name: &str| {
        let system = SystemSource(format!("{name}/steno").into());
        let listed = session.plugins().iter().any(|p| p.name() == name);
        assert_eq!(
            session.systems().contains(&system),
            listed || name == "mine"
        );
        listed
    };

    install("another", ENGLISH_TOML);
    let broken = dir.path().join("plugins/broken");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("plugin.toml"), "format").unwrap();
    assert!(!has(&session, "another") && session.plugin_errors().is_empty());
    assert!(session.reload_plugins().is_err());
    assert!(has(&session, "another") && !has(&session, "mine"));
    assert_eq!(session.plugin_errors().len(), 1);
    fs::remove_dir_all(&broken).unwrap();

    install("mine", ENGLISH_TOML);
    session.reload_plugins().unwrap().apply(&mut engine);
    assert!(has(&session, "another") && has(&session, "mine"));
    assert_eq!(stroke(&mut engine, "KAT"), text(" d0"));

    let name = "name = \"Test Steno\"";
    assert!(ENGLISH_TOML.contains(name));
    install("mine", &ENGLISH_TOML.replace(name, "name = \"Changed\""));
    session.reload_plugins().unwrap().apply(&mut engine);
    assert_eq!(engine.system.name(), "Changed");
}

/// Checks that the default plugin is needed only without a system and without the plugin itself.
#[proptest(cases = 16)]
fn the_default_plugin_is_needed_without_a_system(has_system: bool, has_plugin: bool) {
    let dir = directory("[profiles.default]\nsystem = \"mine\"\n", 0);
    if has_system {
        fs::create_dir(dir.path().join("systems")).unwrap();
        fs::write(dir.path().join("systems/mine.toml"), ENGLISH_TOML).unwrap();
    }
    if has_plugin {
        let plugin = dir.path().join("plugins/qlover-defaults");
        fs::create_dir_all(&plugin).unwrap();
        let toml = "[systems]\nsteno = \"steno.toml\"\n";
        fs::write(plugin.join("plugin.toml"), toml).unwrap();
        fs::write(plugin.join("steno.toml"), ENGLISH_TOML).unwrap();
    }
    let setup = Setup::start(Config::load_dir(dir.path()).unwrap(), None);
    let session = Session::new(setup.unwrap().0).0;
    prop_assert_eq!(session.has_default_plugin(), has_plugin);
    prop_assert_eq!(session.needs_default_plugin(), !has_system && !has_plugin);
}

#[test]
fn another_system_in_place_of_a_missing_one_brings_its_dictionaries() {
    let dir = directory("[profiles.default]\nsystem = \"mine\"\n", 0);
    let (mut session, mut engine) = start_without_system(dir.path());
    let english = Setting::System(SystemSource("english".into()));
    apply(session.set(english).unwrap(), &mut engine);
    assert_eq!(session.dictionaries().len(), 3);
    assert_eq!(engine.dictionaries().stack.len(), 3);
    let config = fs::read_to_string(dir.path().join("config.toml")).unwrap();
    assert!(!config.contains("dictionaries"), "{config}");
}

/// Checks that the default dictionaries come back after a system that has none.
#[test]
fn the_default_dictionaries_survive_a_system_without_any() {
    let listed =
        r#"dictionaries = ["system:commands.json", "system:words.json", "builtin:numbers"]"#;
    for list in ["", listed] {
        let dir = directory(&format!("[profiles.default]\n{list}\n"), 0);
        let plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plugins/test/other");
        let system = fs::read_to_string(plugins.join("system.toml")).unwrap();
        let (system, _) = system.split_once("[dictionaries]").unwrap();
        let bare = dir.path().join("systems/bare");
        fs::create_dir_all(&bare).unwrap();
        fs::write(bare.join("system.toml"), system).unwrap();
        let (mut session, mut engine) = start(dir.path());
        let defaults = session.dictionaries().to_vec();
        assert_eq!(defaults.len(), 3);
        let old = session.settings().into_iter();
        let old = old
            .clone()
            .find(|s| matches!(s, Setting::System(_)))
            .unwrap();

        let bare = Setting::System(SystemSource("bare".into()));
        apply(session.set(bare).unwrap(), &mut engine);
        assert_eq!(session.dictionaries(), []);
        let (mut session, mut engine) = start(dir.path());
        apply(session.set(old).unwrap(), &mut engine);
        assert_eq!(session.dictionaries(), defaults, "{list}");
        assert_eq!(engine.dictionaries().stack.len(), 3);
    }
}

/// Backend with keys for lowercase letters only, or `é` too on the layout `fr`.
#[derive(Default)]
struct Letters(Option<String>);

impl output::Output for Letters {
    fn send_keys(&mut self, _: &[(Key, Modifiers)]) -> output::Result<Vec<Key>> {
        Ok(Vec::new())
    }

    fn set_layout(&mut self, layout: Option<&str>) -> output::Result<bool> {
        if layout == Some("missing") {
            return Err(output::PlatformError::Unsupported);
        }
        let changed = self.0.as_deref() != layout;
        self.0 = layout.map(str::to_owned);
        Ok(changed)
    }

    fn layout_chars(&self) -> Option<LayoutChars> {
        let more = self.0.iter().map(|_| 'é');
        Some(LayoutChars::new(('a'..='z').chain(more)))
    }
}

#[test]
fn untypable_entries_are_counted_again_after_changes() {
    let dir = directory(
        "[profiles.default]\ndictionaries = [\"d0.json\", \"d1.json\"]\n",
        2,
    );
    let json = r#"{"KAT": "{^é}", "TKOG": "é", "HRUP": "a", "Q": "b"}"#;
    fs::write(dir.path().join("d1.json"), json).unwrap();
    let (mut session, mut engine) = start(dir.path());
    let mut backend = Letters::default();
    let mut count = |session: &mut Session, engine: &mut Engine| {
        let counts = engine.count_untypable(&mut backend)?;
        session.set_untypable(counts);
        let problems = session.dictionaries().iter().map(|d| {
            let problem = session.dictionary_problem(&d.source)?;
            assert!(!problem.is_whole);
            Some(problem.text)
        });
        Some(problems.collect::<Vec<_>>())
    };
    let skipped = "1 of 4 skipped";
    let both = Some(format!("{skipped}, 2 not typable"));
    let d0 = Some("1 not typable".to_owned());
    // The digit of `d0` is no letter.
    assert_eq!(
        count(&mut session, &mut engine),
        Some(vec![d0.clone(), both.clone()])
    );
    assert_eq!(count(&mut session, &mut engine), None);

    let source = session.dictionaries()[1].source.clone();
    let renamed = session.rename_dictionary(&source, "renamed.json").unwrap();
    assert_eq!(count(&mut session, &mut engine), None);
    let problem = session.dictionary_problem(&renamed);
    assert_eq!(problem.map(|p| p.text), both);

    let change = session
        .set(Setting::UndoLevels(7.try_into().unwrap()))
        .unwrap();
    change.update.apply(&mut engine);
    assert_eq!(count(&mut session, &mut engine), None);

    let change = session
        .set(Setting::KeyboardLayout(Some("fr".to_owned())))
        .unwrap();
    change.update.apply(&mut engine);
    let typable = Some(skipped.to_owned());
    assert_eq!(
        count(&mut session, &mut engine),
        Some(vec![d0.clone(), typable])
    );

    let change = session
        .set(Setting::KeyboardLayout(Some("missing".to_owned())))
        .unwrap();
    change.update.apply(&mut engine);
    let uncounted = vec![None, Some(skipped.to_owned())];
    assert_eq!(count(&mut session, &mut engine), Some(uncounted));

    session.reload().unwrap().apply(&mut engine);
    assert!(count(&mut session, &mut engine).is_some());
}
