use std::{cell::RefCell, fs, path::Path, rc::Rc};

use proptest::prelude::*;
use qlover::{
    EngineCommand,
    config::{Config, Setting, Setup},
    output::{self, Key, Modifiers, Output},
    session::Session,
};
use test_strategy::proptest;

use super::Cli;

/// Keys that a [`Cli`] typed.
#[derive(Clone, Default)]
struct Typed(Rc<RefCell<Vec<(Key, Modifiers)>>>);

impl Output for Typed {
    fn send_keys(&mut self, strokes: &[(Key, Modifiers)]) -> output::Result<()> {
        self.0.borrow_mut().extend(strokes);
        Ok(())
    }
}

/// Copies the systems of the tests of qlover into a directory of a configuration.
fn write_systems(dir: &Path) {
    let systems = Path::new(env!("CARGO_MANIFEST_DIR")).join("../qlover/testdata/plugins/test");
    let entries = fs::read_dir(systems).unwrap().map(Result::unwrap);
    for system in entries.filter(|entry| entry.path().is_dir()) {
        let to = dir.join("systems").join(system.file_name());
        fs::create_dir_all(&to).unwrap();
        for file in fs::read_dir(system.path()).unwrap().map(Result::unwrap) {
            fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
    }
}

/// Creates a directory with a profile whose dictionary maps `KAT` to a text and `TEFT` to a
/// command.
fn directory(text: &str, command: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let config = "[profiles.default]\ndictionaries = [\"main.json\"]\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    write_dictionary(dir.path(), text, command);
    write_systems(dir.path());
    dir
}

/// Writes the dictionary of a [`directory`].
fn write_dictionary(dir: &Path, text: &str, command: &str) {
    let json = serde_json::json!({ "KAT": text, "TEFT": format!("{{PLOVER:{command}}}") });
    fs::write(dir.join("main.json"), json.to_string()).unwrap();
}

/// Starts the [`Cli`] with the configuration of a directory, and returns it with what it types.
fn start(dir: &Path) -> (Cli, Typed) {
    let setup = Setup::load(Config::load_dir(dir).unwrap(), None).unwrap();
    let (session, start) = Session::new(setup);
    let typed = Typed::default();
    let cli = Cli {
        engine: start.engine(),
        session,
        output: Box::new(typed.clone()),
        reconnect: false,
    };
    (cli, typed)
}

/// Strokes as the device would.
fn stroke(cli: &mut Cli, steno: &str) {
    let stroke = cli.engine.system.keyboard().parse_stroke(steno).unwrap();
    let command = cli.engine.report_stroke(stroke);
    cli.command(command);
}

/// Returns the keys that a stroke types.
fn keys(cli: &mut Cli, typed: &Typed, steno: &str) -> Vec<(Key, Modifiers)> {
    typed.0.borrow_mut().clear();
    stroke(cli, steno);
    typed.0.take()
}

/// Checks that a command in a dictionary changes a setting of the engine and the file, unless it is
/// not valid.
#[proptest(cases = 32)]
fn a_stroke_changes_settings(#[strategy(1..500usize)] levels: usize, valid: bool, after: bool) {
    let name = if valid { "undo_levels" } else { "undo" };
    let place = if after { "after" } else { "before" };
    let command = format!("set_config:'space_placement':'{place}','{name}':{levels}");
    let dir = directory("cat", &command);
    let (mut cli, typed) = start(dir.path());
    stroke(&mut cli, "TEFT");
    let after = after && valid;
    let undo = Setting::UndoLevels(if valid { levels } else { 100 }.try_into().unwrap());
    prop_assert!(cli.session.settings().contains(&undo));
    let (mut restarted, typed_then) = start(dir.path());
    prop_assert_eq!(restarted.session.settings(), cli.session.settings());
    let text = |text: &str| {
        let keys = text.chars().map(|c| (Key::Char(c), Modifiers::empty()));
        keys.collect::<Vec<_>>()
    };
    // As in Plover, the command came before without a space after it.
    let expected = text(if after { " cat " } else { " cat" });
    prop_assert_eq!(keys(&mut cli, &typed, "KAT"), expected);
    let expected = text(if after { "cat " } else { " cat" });
    prop_assert_eq!(keys(&mut restarted, &typed_then, "KAT"), expected);
}

/// Checks that the dictionaries are read again by the commands that do so, and only by these.
#[proptest(cases = 32)]
fn a_stroke_reads_the_files_again(
    #[strategy(prop::sample::select(vec![
        "reload_dictionaries", "reload_config", "reconnect_machine", "lookup", "configure",
    ]))]
    command: &'static str,
    broken: bool,
) {
    let dir = directory("cat", command);
    let (mut cli, typed) = start(dir.path());
    if broken {
        fs::write(dir.path().join("main.json"), "[]").unwrap();
    } else {
        write_dictionary(dir.path(), "kitty", command);
    }
    stroke(&mut cli, "TEFT");
    let reloads = command.starts_with("re") && !broken;
    let count = keys(&mut cli, &typed, "KAT").len();
    prop_assert_eq!(count, if reloads { " kitty" } else { " cat" }.len());
    prop_assert_eq!(cli.reconnect, command == "reconnect_machine");
}

#[test]
fn a_lost_device_is_connected_again() {
    let dir = directory("cat", "lookup");
    let (mut cli, _) = start(dir.path());
    cli.command(EngineCommand::NotTranslated("?".to_owned()));
    assert!(!cli.reconnect);
    cli.command(EngineCommand::Disconnected);
    assert!(cli.reconnect);
}
