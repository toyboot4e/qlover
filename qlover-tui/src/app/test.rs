use std::{
    collections::BTreeMap,
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

use proptest::prelude::*;
use qlover::{
    EntryField,
    config::{Config, DictionarySource, Setting, Setup, SystemSource},
    input::{
        ConnectError, DeviceInfo, DeviceState, DeviceStatus, Health, Machine, chord::ChordMode,
    },
    model::dictionary::{Outline, Output},
    output,
    permission::Permission,
    remote::{self, Remote},
    state::AppState,
};
use ratatui::{
    Terminal,
    backend::TestBackend,
    crossterm::event::{
        Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
};
use test_strategy::proptest;

use super::{App, Entry, Input, LogTab, Target, Window, step};
use crate::view;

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

/// Creates a directory with a profile of two dictionaries.
pub(crate) fn directory() -> tempfile::TempDir {
    Config::take_plugins_beside();
    let dir = tempfile::tempdir().unwrap();
    let config = "[profiles.default]\ndictionaries = [\"user.json\", \"main.json\"]\n\n[profiles.quiet]\ndictionaries = [\"user.json\"]\n";
    let main = r##"{
        "KAT": "cat", "TKOG": "dog", "KAT/TKOG": "cat dog", "-S": "{^s}",
        "HRUP": "{PLOVER:lookup}", "TRA": "{PLOVER:add_translation}", "KWEUT": "{PLOVER:quit}"
    }"##;
    fs::write(dir.path().join("config.toml"), config).unwrap();
    fs::write(dir.path().join("user.json"), "{}").unwrap();
    fs::write(dir.path().join("main.json"), main).unwrap();
    write_systems(dir.path());
    dir
}

/// Starts an [`App`] of a directory, with no device and nothing to type with.
pub(crate) fn app(dir: &Path) -> App {
    App::new(Setup::load(Config::load_dir(dir).unwrap(), None).unwrap())
}

/// Strokes as the device would.
pub(crate) fn stroke(app: &mut App, steno: &str) {
    let layout = app.engine.system.keyboard();
    let stroke = layout.parse_stroke(steno).unwrap();
    let command = app.engine.report_stroke(stroke);
    app.command(command);
}

/// Presses a key.
pub(crate) fn press(app: &mut App, code: KeyCode) {
    app.key(KeyEvent::new(code, KeyModifiers::NONE));
}

/// Types a text into the open window.
pub(crate) fn type_text(app: &mut App, text: &str) {
    text.chars().for_each(|c| press(app, KeyCode::Char(c)));
}

/// Returns the messages and errors, oldest first.
fn messages(app: &App) -> Vec<&Entry> {
    app.messages.iter().map(|m| &m.1).collect()
}

/// Returns the last message or error.
fn last(app: &App) -> Option<&Entry> {
    app.messages.back().map(|m| &m.1)
}

/// Returns the names of the dictionary files in use, with whether each is enabled.
fn names(app: &App) -> Vec<(String, bool)> {
    let dictionaries = app.session.dictionaries().iter();
    dictionaries
        .map(|d| match &d.source {
            DictionarySource::File(path) => {
                (path.file_name().unwrap().display().to_string(), d.enabled)
            }
            source => (source.to_string(), d.enabled),
        })
        .collect()
}

fn named(names: &[(&str, bool)]) -> Vec<(String, bool)> {
    names.iter().map(|&(n, on)| (n.to_owned(), on)).collect()
}

#[test]
fn dictionaries_change_by_keys_and_stay_changed() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(
        names(&app),
        named(&[("user.json", false), ("main.json", true)])
    );

    press(&mut app, KeyCode::Char('J'));
    assert_eq!(
        names(&app),
        named(&[("main.json", true), ("user.json", false)])
    );
    // The selection follows the dictionary.
    assert_eq!(app.window, Some(Window::Dictionaries { selected: 1 }));
    app.key(KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT));
    assert_eq!(
        names(&app),
        named(&[("user.json", false), ("main.json", true)])
    );

    press(&mut app, KeyCode::Char('x'));
    assert_eq!(names(&app), named(&[("main.json", true)]));
    assert!(dir.path().join("user.json").exists());

    press(&mut app, KeyCode::Char('a'));
    type_text(&mut app, "builtin:numbers");
    press(&mut app, KeyCode::Enter);
    let expected = named(&[("builtin:numbers", true), ("main.json", true)]);
    assert_eq!(names(&app), expected);
    assert_eq!(names(&self::app(dir.path())), expected);

    press(&mut app, KeyCode::Char('a'));
    type_text(&mut app, "none.json");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(last(&app), Some(Entry::Error(_))));
    assert_eq!(names(&app), expected);
}

/// Checks that no key breaks the dictionary list, and that the engine and the file follow it.
#[proptest]
fn any_keys_keep_the_dictionaries_in_step(
    #[strategy(prop::collection::vec(prop::sample::select("jkJKx adnv".chars().collect::<Vec<_>>()), 0..20))]
    keys: Vec<char>,
) {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('d'));
    for key in keys {
        press(&mut app, KeyCode::Char(key));
        if let Some(Window::Dictionaries { selected }) = app.window {
            let len = app.session.dictionaries().len();
            prop_assert!(selected < len.max(1), "{} of {}", selected, len);
        }
        prop_assert_eq!(names(&app), names(&self::app(dir.path())));
        let stack = &app.engine.dictionaries().stack;
        let enabled = stack.iter().map(|d| d.enabled).collect::<Vec<_>>();
        let expected = names(&app).into_iter().map(|n| n.1).collect::<Vec<_>>();
        prop_assert_eq!(enabled, expected);
    }
}

#[test]
fn an_entry_starts_from_the_last_stroke_and_goes_to_the_dictionary_picked() {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "PWAT");
    stroke(&mut app, "TRA");
    let Some(Window::AddTranslation { outline, .. }) = &app.window else {
        panic!("{:?}", app.window);
    };
    assert_eq!(*outline, Input::selected("PWAT".to_owned()));
    type_text(&mut app, "ban");
    press(&mut app, KeyCode::Tab);
    // Typing replaces what was filled in.
    type_text(&mut app, "PWAPB");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.window, None);

    let entry = Outline(vec!["PWAPB".to_owned()]);
    let ban = Output::String("ban".to_owned());
    assert_eq!(app.engine.dictionaries().stack[1].get(&entry), Some(&ban));
    let main = fs::read_to_string(dir.path().join("main.json")).unwrap();
    assert!(main.contains("PWAPB"), "{main}");
    let user = fs::read_to_string(dir.path().join("user.json")).unwrap();
    assert_eq!(user, "{}");
}

/// Presses a letter with control.
fn control(app: &mut App, c: char) {
    app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}

/// Returns every entry of the dictionaries, sorted.
fn entries(app: &App) -> Vec<String> {
    let stack = app.engine.dictionaries().stack.iter().enumerate();
    let entries = stack.flat_map(|(i, d)| d.iter().map(move |(o, t)| format!("{i} {o} {t:?}")));
    let mut entries = entries.collect::<Vec<_>>();
    entries.sort();
    entries
}

/// Returns the outlines of the open list of entries.
fn listed(app: &App) -> Vec<String> {
    let Some(Window::Entries(list)) = &app.window else {
        panic!("{:?}", app.window);
    };
    list.found.iter().map(|e| e.outline.to_string()).collect()
}

#[test]
fn an_entry_is_found_changed_removed_and_restored() {
    let dir = directory();
    let mut app = app(dir.path());
    let file = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
    let before = entries(&app);
    press(&mut app, KeyCode::Char('f'));
    assert!(listed(&app).is_empty());
    type_text(&mut app, "CAT");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "TK");
    assert!(listed(&app).is_empty());
    for _ in 0..2 {
        press(&mut app, KeyCode::Backspace);
    }
    assert_eq!(listed(&app), ["KAT", "KAT/TKOG"]);

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    type_text(&mut app, "s");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "/-S");
    press(&mut app, KeyCode::Enter);
    assert_eq!(listed(&app), ["KAT", "KAT/TKOG/-S"]);
    assert!(file("main.json").contains("\"KAT/TKOG/-S\": \"cat dogs\""));

    control(&mut app, 'x');
    assert_eq!(listed(&app), ["KAT"]);
    let kept = Outline(vec!["KAT".to_owned(), "TKOG".to_owned(), "-S".to_owned()]);
    assert_eq!(app.engine.dictionaries().stack[1].get(&kept), None);
    control(&mut app, 'z');
    assert_eq!(listed(&app), ["KAT", "KAT/TKOG/-S"]);
    control(&mut app, 'z');
    assert_eq!(listed(&app), ["KAT", "KAT/TKOG"]);
    assert_eq!(entries(&self::app(dir.path())), before);

    control(&mut app, 'z');
    assert!(matches!(app.window, Some(Window::Entries(_))));
    assert_eq!(app.problem.as_deref(), Some("not undone: nothing to undo"));
}

#[test]
fn an_entry_that_cannot_be_saved_stays_open() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('f'));
    type_text(&mut app, "dog");
    press(&mut app, KeyCode::Enter);
    let edited = app.window.clone();
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "?");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.window, Some(Window::EditEntry { .. })) && app.problem.is_some());
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.window, edited);
    press(&mut app, KeyCode::Esc);
    assert_eq!(listed(&app), ["TKOG"]);
}

#[test]
fn reloading_closes_the_list_of_entries() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('f'));
    type_text(&mut app, "KAT");
    press(&mut app, KeyCode::Enter);
    app.request(qlover::EngineRequest::ReloadConfig);
    assert_eq!(app.window, None);
}

/// Checks that undoing gives back the dictionaries, their names and their entries, and that redoing
/// gives the changed ones again.
///
/// Only the first change creates a file: it stays when that is undone, and could have the name that
/// another one is to get back.
#[proptest]
fn undoing_and_redoing_any_changes_restores_them(
    #[strategy(prop::collection::vec((0..7usize, 0..3usize), 1..8))] changes: Vec<(usize, usize)>,
) {
    let dir = directory();
    let mut app = app(dir.path());
    let state = |app: &App| {
        let files = names(app).into_iter().map(|(name, _)| {
            let paths = [
                dir.path().join(&name),
                dir.path().join("dictionaries").join(&name),
            ];
            let text = paths.iter().find_map(|path| fs::read_to_string(path).ok());
            text.map(|text| serde_json::from_str::<BTreeMap<String, String>>(&text).unwrap())
        });
        (names(app), files.collect::<Vec<_>>())
    };
    let before = state(&app);
    for (i, (change, down)) in changes.into_iter().enumerate() {
        press(&mut app, KeyCode::Char('d'));
        (0..down).for_each(|_| press(&mut app, KeyCode::Down));
        match change {
            0 => press(&mut app, KeyCode::Char(' ')),
            1 => press(&mut app, KeyCode::Char('x')),
            2 => press(&mut app, KeyCode::Char('J')),
            3 if i == 0 => press(&mut app, KeyCode::Char('n')),
            3 | 4 => {
                press(&mut app, KeyCode::Char('r'));
                type_text(&mut app, &i.to_string());
                press(&mut app, KeyCode::Enter);
            }
            _ => {
                press(&mut app, KeyCode::Char('v'));
                if change == 5 {
                    control(&mut app, 'x');
                } else {
                    press(&mut app, KeyCode::Enter);
                    type_text(&mut app, "s");
                    press(&mut app, KeyCode::Enter);
                }
            }
        }
        while app.window.is_some() {
            press(&mut app, KeyCode::Esc);
        }
    }
    let after = state(&app);
    let step = |app: &mut App, c| {
        let count = app.messages.len();
        control(app, c);
        app.messages.len() > count && matches!(last(app), Some(Entry::Message(_)))
    };
    while step(&mut app, 'z') {}
    prop_assert_eq!(state(&app), before);
    while step(&mut app, 'y') {}
    prop_assert_eq!(state(&app), after);
}

#[test]
fn a_dictionary_goes_where_the_user_inserts_it() {
    let dir = directory();
    fs::write(dir.path().join("other.json"), "{}").unwrap();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('i'));
    type_text(&mut app, "other.jso");
    press(&mut app, KeyCode::Enter);
    assert!(app.problem.is_some());
    type_text(&mut app, "n");
    assert_eq!(app.problem, None);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.window, Some(Window::Dictionaries { selected: 1 }));
    assert_eq!(names(&app)[1], ("other.json".to_owned(), true));
}

#[test]
fn a_dictionary_is_renamed_unless_the_name_is_taken() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char('r'));
    (0..4).for_each(|_| press(&mut app, KeyCode::Backspace));
    type_text(&mut app, "main");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.window, Some(Window::RenameDictionary { .. })));
    assert!(app.problem.is_some());
    type_text(&mut app, "2");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.window, Some(Window::Dictionaries { selected: 0 }));
    assert_eq!(names(&app)[0].0, "main2.json");
    assert_eq!(names(&self::app(dir.path())), names(&app));
}

#[test]
fn the_entries_of_a_dictionary_show_a_page_at_a_time() {
    let dir = directory();
    let entries = (0..25).map(|i| format!("\"KAT/{}\": \"a{i}\"", vec!["TKOG"; i + 1].join("/")));
    let text = format!("{{{}}}", entries.collect::<Vec<_>>().join(", "));
    fs::write(dir.path().join("user.json"), text).unwrap();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char('v'));
    let shown = |app: &mut App| {
        draw(app, 100, 40);
        let targets = app.targets.iter();
        targets.filter(|t| matches!(t.1, Target::Row(_))).count()
    };
    assert_eq!(listed(&app).len(), 25);
    assert_eq!(shown(&mut app), 10);
    press(&mut app, KeyCode::PageDown);
    press(&mut app, KeyCode::PageDown);
    assert_eq!((app.selected(), shown(&mut app)), (Some(20), 5));
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.selected(), Some(24));
    type_text(&mut app, "a1");
    assert_eq!(listed(&app).len(), 11);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.window, Some(Window::Dictionaries { selected: 0 }));
}

/// Checks that no keys select an entry that is not there, nor leave the file behind the engine.
#[proptest]
fn any_keys_keep_the_entries_in_step(
    #[strategy(prop::collection::vec(0..9usize, 0..25))] keys: Vec<usize>,
) {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('f'));
    type_text(&mut app, "c");
    for key in keys {
        match key {
            0 => press(&mut app, KeyCode::Up),
            1 | 2 => press(&mut app, KeyCode::Down),
            3 => press(&mut app, KeyCode::Tab),
            4 => press(&mut app, KeyCode::Enter),
            5 => press(&mut app, KeyCode::Backspace),
            6 => press(&mut app, KeyCode::Char('T')),
            7 => control(&mut app, 'x'),
            _ => control(&mut app, 'z'),
        }
        if let Some(Window::Entries(list) | Window::EditEntry { list, .. }) = &app.window {
            prop_assert!(list.selected < list.found.len().max(1));
        }
        prop_assert_eq!(entries(&app), entries(&self::app(dir.path())));
    }
}

#[test]
fn a_known_word_fills_in_the_text() {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "KAT");
    press(&mut app, KeyCode::Char('a'));
    let Some(Window::AddTranslation { outline, text, .. }) = &app.window else {
        panic!("{:?}", app.window);
    };
    assert_eq!(*outline, Input::default());
    assert_eq!(*text, Input::selected("cat".to_owned()));
}

#[test]
fn strokes_in_a_window_leave_the_text_and_its_suggestions_alone() {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "KAT");
    let suggestions = app.suggestions.clone();
    assert_eq!(suggestions[0].text, "cat");
    stroke(&mut app, "HRUP");
    assert!(matches!(app.window, Some(Window::Lookup { .. })));
    stroke(&mut app, "TKOG");
    assert_eq!(app.suggestions, suggestions);
    press(&mut app, KeyCode::Esc);
    stroke(&mut app, "TKOG");
    let texts = app.suggestions.iter().map(|s| s.text.as_str());
    assert_eq!(texts.collect::<Vec<_>>(), ["cat dog", "dog"]);
}

#[test]
fn another_directory_replaces_the_profile_or_leaves_it() {
    let (dir, other) = (directory(), directory());
    let config = "[profiles.default]\nchord_mode = \"all-keys-up\"\ndictionaries = []\n";
    fs::write(other.path().join("config.toml"), config).unwrap();
    let mut app = app(dir.path());
    for path in [other.path(), Path::new("/no/such/folder")] {
        press(&mut app, KeyCode::Char('c'));
        app.window = Some(Window::ConfigDir(Input::default()));
        type_text(&mut app, &path.display().to_string());
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.session.config().dir(), other.path());
        assert_eq!(app.engine.chord_mode(), ChordMode::AllKeysUp);
    }
    assert!(matches!(last(&app), Some(Entry::Error(_))));
}

#[test]
fn single_keys_switch_what_they_name() {
    let dir = directory();
    let mut app = app(dir.path());
    let states = |app: &App| {
        [
            app.engine.output_enabled(),
            app.paper_tape,
            app.show_suggestions,
            app.engine.chord_mode() == ChordMode::FirstUp,
        ]
    };
    let mut expected = states(&app);
    for (i, key) in ['o', 't', 's', 'm'].into_iter().enumerate() {
        press(&mut app, KeyCode::Char(key));
        expected[i] = !expected[i];
        assert_eq!(states(&app), expected, "{key}");
    }
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(app.window, Some(Window::Help));
    press(&mut app, KeyCode::Char('q'));
    assert_eq!((&app.window, app.quit), (&None, false));
    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit);
}

#[test]
fn quits_by_stroke_and_control_c_in_a_window() {
    let dir = directory();
    let mut stroked = app(dir.path());
    stroke(&mut stroked, "KWEUT");
    assert!(stroked.quit);
    let mut typed = app(dir.path());
    press(&mut typed, KeyCode::Char('l'));
    typed.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(typed.quit);
}

/// Backend that fails to type.
struct Broken;

impl output::Output for Broken {
    fn send_keys(
        &mut self,
        _: &[(output::Key, output::Modifiers)],
    ) -> output::Result<Vec<output::Key>> {
        Err(output::PlatformError::Unsupported)
    }
}

/// Backend whose keyboard layout lacks every key.
struct Keyless;

impl output::Output for Keyless {
    fn send_keys(
        &mut self,
        strokes: &[(output::Key, output::Modifiers)],
    ) -> output::Result<Vec<output::Key>> {
        Ok(strokes.iter().map(|&(key, _)| key).collect())
    }
}

#[test]
fn missing_keys_show_in_the_log_once() {
    let dir = directory();
    let mut app = app(dir.path());
    app.output = Some(Box::new(Keyless));
    stroke(&mut app, "KAT");
    stroke(&mut app, "KAT");
    let messages = messages(&app);
    let told = messages
        .iter()
        .filter(|e| matches!(e, Entry::Error(e) if e.contains("cannot type")));
    assert_eq!(told.count(), 1);
}

#[test]
fn a_failure_to_type_shows_in_the_log() {
    let dir = directory();
    let mut app = app(dir.path());
    app.output = Some(Box::new(Broken));
    stroke(&mut app, "KAT");
    assert!(matches!(messages(&app)[0], Entry::Error(e) if e.contains("failed to type")));
    assert!(matches!(&app.chords[0], Entry::Stroke { stroke, .. } if stroke == "KAT"));
}

/// Checks that settings step to values that the file takes, and back.
#[proptest]
fn any_keys_keep_the_settings_in_the_file(
    #[strategy(prop::collection::vec(prop::sample::select("jk+-".chars().collect::<Vec<_>>()), 0..30))]
    keys: Vec<char>,
) {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('e'));
    for key in keys {
        press(&mut app, KeyCode::Char(key));
        prop_assert!(!matches!(last(&app), Some(Entry::Error(_))));
        prop_assert_eq!(
            app.session.settings(),
            self::app(dir.path()).session.settings()
        );
    }
}

#[test]
fn settings_step_between_round_numbers() {
    let undo = |n: usize| Setting::UndoLevels(n.try_into().unwrap());
    for (from, up, to) in [
        (undo(100), true, undo(110)),
        (undo(100), false, undo(90)),
        (undo(7), true, undo(10)),
        (undo(7), false, undo(1)),
        (undo(1), false, undo(1)),
        (Setting::KeyDelayMs(0), false, Setting::KeyDelayMs(0)),
        (Setting::KeyDelayMs(0), true, Setting::KeyDelayMs(1)),
    ] {
        assert_eq!(step(from.clone(), up, &[]), to);
    }
    let systems = ["a", "b"].map(|s| SystemSource(s.into()));
    let [a, b] = systems.clone().map(Setting::System);
    assert_eq!(step(a.clone(), true, &systems), b);
    assert_eq!(step(b, true, &systems), a);
}

#[test]
fn profiles_switch_and_can_become_the_default() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(app.window, Some(Window::Profiles { selected: 0 }));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.session.profile_name(), &app.window), ("quiet", &None));
    assert_eq!(names(&app), named(&[("user.json", true)]));
    assert_eq!(app.engine.dictionaries().stack.len(), 1);
    assert_eq!(self::app(dir.path()).session.profile_name(), "default");
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(self::app(dir.path()).session.profile_name(), "quiet");
}

#[test]
fn a_directory_is_asked_for_starting_from_the_current_one() {
    let dir = directory();
    let mut app = app(dir.path());
    let current = dir.path().display().to_string();
    let asked = |text: String| {
        let selected = false;
        Some(Window::ConfigDir(Input { text, selected }))
    };
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(app.window, asked(current.clone()));
    type_text(&mut app, "/a");
    assert_eq!(app.window, asked(format!("{current}/a")));
    press(&mut app, KeyCode::Backspace);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.window, asked(current));
}

#[test]
fn erasing_a_selected_text_erases_all_of_it() {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "PWAT");
    press(&mut app, KeyCode::Char('a'));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Backspace);
    let Some(Window::AddTranslation { outline, .. }) = &app.window else {
        panic!("{:?}", app.window);
    };
    assert_eq!(*outline, Input::default());
}

#[test]
fn strokes_write_into_the_field_in_focus() {
    let dir = directory();
    let mut app = app(dir.path());
    let typed = |app: &mut App| {
        let stroke = app.engine.system.keyboard().parse_stroke("KAT").unwrap();
        output::summary(&app.engine.stroke(stroke).1)
    };
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(typed(&mut app), "\"cat\"");
    press(&mut app, KeyCode::Tab);
    assert_eq!(typed(&mut app), "\"KAT\"");
    press(&mut app, KeyCode::Esc);
    assert_eq!(typed(&mut app), "\" cat\"");
}

#[test]
fn enter_and_escape_close_one_window() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.window, None);
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char('a'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.window, Some(Window::Dictionaries { selected: 0 }));
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.window, None);
}

/// Checks that the arrows go around the dictionaries that take entries, if there are any.
#[proptest]
fn arrows_pick_the_dictionary_of_an_entry(
    #[strategy(0..4usize)] files: usize,
    #[strategy(prop::collection::vec(any::<bool>(), 0..10))] downs: Vec<bool>,
) {
    let dir = directory();
    let listed = (0..files).map(|i| format!("\"d{i}.json\""));
    let listed = listed.collect::<Vec<_>>().join(", ");
    let config = format!("[profiles.default]\ndictionaries = [{listed}]\n");
    fs::write(dir.path().join("config.toml"), config).unwrap();
    for i in 0..files {
        fs::write(dir.path().join(format!("d{i}.json")), "{}").unwrap();
    }
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('a'));
    let mut position = 0i64;
    for down in downs {
        press(&mut app, if down { KeyCode::Down } else { KeyCode::Up });
        position += if down { 1 } else { -1 };
    }
    type_text(&mut app, "bat");
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "PWAT");
    press(&mut app, KeyCode::Enter);
    let entry = Outline(vec!["PWAT".to_owned()]);
    let stack = app.engine.dictionaries().stack.iter();
    let added = stack.map(|d| d.get(&entry).is_some()).collect::<Vec<_>>();
    let picked = position.checked_rem_euclid(files as i64);
    let expected = (0..files as i64)
        .map(|i| Some(i) == picked)
        .collect::<Vec<_>>();
    prop_assert_eq!(added, expected);
    prop_assert_eq!(
        matches!(last(&app), Some(Entry::Error(_))),
        picked.is_none()
    );
}

/// Checks that keys select dictionaries, and move them when shifted, in both notations.
#[proptest]
fn arrows_and_letters_select_and_move_alike(
    #[strategy(prop::collection::vec(any::<(bool, bool)>(), 0..8))] steps: Vec<(bool, bool)>,
) {
    let (arrows_dir, letters_dir) = (directory(), directory());
    let mut arrows = app(arrows_dir.path());
    let mut letters = app(letters_dir.path());
    press(&mut arrows, KeyCode::Char('d'));
    press(&mut letters, KeyCode::Char('d'));
    let mut order = ["user.json", "main.json"];
    let mut selected = 0;
    for (down, shift) in steps {
        let (arrow, letter) = match (down, shift) {
            (false, false) => (KeyCode::Up, 'k'),
            (false, true) => (KeyCode::Up, 'K'),
            (true, false) => (KeyCode::Down, 'j'),
            (true, true) => (KeyCode::Down, 'J'),
        };
        let modifiers = if shift {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };
        arrows.key(KeyEvent::new(arrow, modifiers));
        press(&mut letters, KeyCode::Char(letter));
        let next = usize::from(down);
        if shift && next != selected {
            order.swap(0, 1);
        }
        selected = next;
        for app in [&arrows, &letters] {
            prop_assert_eq!(&app.window, &Some(Window::Dictionaries { selected }));
            prop_assert_eq!(names(app), named(&order.map(|name| (name, true))));
        }
    }
}

#[test]
fn selections_stop_at_both_ends_of_a_list() {
    let dir = directory();
    let mut app = app(dir.path());
    for (key, len) in [('e', app.session.settings().len()), ('p', 2)] {
        press(&mut app, KeyCode::Char(key));
        let selected = |app: &App| match app.window {
            Some(Window::Settings { selected } | Window::Profiles { selected }) => selected,
            _ => panic!("{:?}", app.window),
        };
        for i in 1..len + 2 {
            press(&mut app, KeyCode::Down);
            assert_eq!(selected(&app), i.min(len - 1));
        }
        for i in (0..len + 1).rev() {
            press(&mut app, KeyCode::Up);
            assert_eq!(selected(&app), i.saturating_sub(2));
        }
        press(&mut app, KeyCode::Esc);
    }
}

#[test]
fn every_setting_steps_there_and_back_by_each_key() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('e'));
    let before = app.session.settings();
    let systems = app.session.systems();
    for i in 0..before.len() {
        if !super::choices(&before[i], &systems).is_empty() {
            for key in [KeyCode::Left, KeyCode::Right] {
                press(&mut app, key);
                assert!(matches!(app.window, Some(Window::Choices { .. })));
                press(&mut app, KeyCode::Esc);
                assert_eq!(app.session.settings(), before);
            }
            press(&mut app, KeyCode::Down);
            continue;
        }
        for (up, down) in [
            (KeyCode::Right, KeyCode::Left),
            (KeyCode::Char('+'), KeyCode::Char('-')),
        ] {
            press(&mut app, up);
            assert_ne!(app.session.settings()[i], before[i]);
            press(&mut app, down);
            assert_eq!(app.session.settings(), before);
        }
        // A switch goes around either way.
        let values = match before[i] {
            Setting::Machine(..)
            | Setting::SpacePlacement(_)
            | Setting::StartCapitalized(_)
            | Setting::StartAttached(_)
            | Setting::UnicodeInput(_)
            | Setting::DoubleTapRepeat(_)
            | Setting::LogStrokes(_)
            | Setting::LogTranslations(_) => 2,
            _ => 0,
        };
        for step in 1..=values {
            press(&mut app, KeyCode::Left);
            assert_eq!(app.session.settings() == before, step == values);
        }
        press(&mut app, KeyCode::Down);
    }
}

#[test]
fn the_key_that_opens_a_list_closes_it() {
    let dir = directory();
    let mut app = app(dir.path());
    for key in ['e', 'p', 'd', 'i'] {
        for close in [key, 'q'] {
            press(&mut app, KeyCode::Char(key));
            assert!(app.window.is_some());
            press(&mut app, KeyCode::Char(close));
            assert_eq!((&app.window, app.quit), (&None, false));
        }
    }
}

#[test]
fn a_board_and_a_system_show_at_once() {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "KAT");
    let before = app.board.clone();
    press(&mut app, KeyCode::Char('e'));
    let settings = app.session.settings();
    let is_board = |setting: &Setting| matches!(setting, Setting::Board(_));
    let steps = settings.iter().position(is_board).unwrap();
    let pick_next = |app: &mut App, to: KeyCode| {
        for _ in 0..steps {
            press(app, to);
        }
        for key in [KeyCode::Enter, KeyCode::Down, KeyCode::Enter] {
            press(app, key);
        }
    };
    pick_next(&mut app, KeyCode::Down);
    assert_ne!(app.board, before);
    assert_ne!(app.paper, "");

    let english = app.board.clone();
    pick_next(&mut app, KeyCode::Up);
    assert_ne!(app.board, english);
    assert_eq!(app.paper, "");
    assert_eq!(app.window, Some(Window::Settings { selected: 0 }));
}

#[test]
fn arrows_fill_in_the_builtin_dictionaries() {
    let dir = directory();
    let mut app = app(dir.path());
    let builtins = app.session.unused_dictionaries();
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char('a'));
    for name in builtins.iter().chain(&builtins[..1]) {
        press(&mut app, KeyCode::Down);
        let input = Input::selected(name.clone());
        assert_eq!(
            app.window,
            Some(Window::AddDictionary {
                source: input,
                at: 0
            })
        );
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(names(&app)[0], (builtins[0].clone(), true));
}

#[test]
fn a_captured_keyboard_leaves_the_shifted_keys() {
    let dir = directory();
    let mut app = app(dir.path());
    app.key(KeyEvent::new(KeyCode::Char('T'), KeyModifiers::SHIFT));
    assert!(app.paper_tape);
    press(&mut app, KeyCode::Char('l'));
    app.key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
    assert!(!app.engine.output_enabled());
    assert!(matches!(app.window, Some(Window::Lookup { .. })));
}

#[test]
fn devices_that_connect_or_fail_are_logged() {
    let dir = directory();
    let mut app = app(dir.path());
    assert_eq!(app.connection().1, Health::Waiting);
    let failed = ConnectError::Failed("no permission".to_owned());
    let device = devices().remove(0);
    let mut change = |state: DeviceState, news| {
        let device = device.device.clone();
        app.devices_changed(vec![DeviceStatus { device, state }], vec![news]);
        (app.connection().1, last(&app).cloned().unwrap())
    };
    assert_eq!(
        change(DeviceState::Failed(failed.clone()), Err(failed)),
        (Health::Failed, Entry::Error("no permission".to_owned()))
    );
    let connected = Entry::Message("connected to Uni v4 (Plover HID)".to_owned());
    assert_eq!(
        change(DeviceState::Connected, Ok(device.device.clone())),
        (Health::Connected, connected)
    );
}

#[test]
fn a_permission_that_a_device_lacks_is_missing_until_it_connects() {
    let dir = directory();
    let mut app = app(dir.path());
    assert_eq!(app.missing_permissions(), []);
    let mut devices = devices();
    let denied = ConnectError::Denied(Permission::InputDevices);
    devices[1].state = DeviceState::Failed(denied.clone());
    app.devices_changed(devices.clone(), vec![Err(denied)]);
    assert_eq!(app.missing_permissions(), [Permission::InputDevices]);
    let reason = Permission::InputDevices.to_string();
    assert_eq!(messages(&app), [&Entry::Error(reason)]);
    devices[1].state = DeviceState::Connected;
    app.devices_changed(devices, Vec::new());
    assert_eq!(app.missing_permissions(), []);
}

#[test]
fn profiles_are_copied_and_removed_by_keys() {
    let dir = directory();
    let mut app = app(dir.path());
    let names = || {
        let config = Config::load_dir(dir.path()).unwrap();
        let names = config.profile_names().into_iter().map(str::to_owned);
        names.collect::<Vec<_>>()
    };
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('c'));
    type_text(&mut app, "work");
    press(&mut app, KeyCode::Enter);
    assert_eq!((app.session.profile_name(), &app.window), ("work", &None));
    assert_eq!(app.engine.dictionaries().stack.len(), 2);
    assert_eq!(names(), ["default", "quiet", "work"]);

    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.window, Some(Window::RemoveProfile("work".to_owned())));
    press(&mut app, KeyCode::Char('q'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.window, Some(Window::Profiles { selected: 2 }));
    press(&mut app, KeyCode::Delete);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.session.profile_name(), "default");
    assert_eq!(names(), ["default", "quiet"]);

    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "quiet");
    press(&mut app, KeyCode::Enter);
    assert!(matches!(last(&app), Some(Entry::Error(_))));
    assert_eq!(app.session.profile_name(), "default");
}

#[test]
fn profiles_are_renamed_and_moved_by_keys() {
    let dir = directory();
    let mut app = app(dir.path());
    let names = || {
        let config = Config::load_dir(dir.path()).unwrap();
        let names = config.profile_names().into_iter().map(str::to_owned);
        names.collect::<Vec<_>>()
    };
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('K'));
    assert_eq!(app.window, Some(Window::Profiles { selected: 0 }));
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(names(), ["quiet", "default"]);
    press(&mut app, KeyCode::Char('J'));
    assert_eq!(app.window, Some(Window::Profiles { selected: 1 }));
    app.key(KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT));
    assert_eq!(names(), ["default", "quiet"]);
    assert_eq!(app.window, Some(Window::Profiles { selected: 0 }));

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('r'));
    type_text(&mut app, "er");
    press(&mut app, KeyCode::Enter);
    assert_eq!(names(), ["default", "quieter"]);
    assert_eq!(app.window, Some(Window::Profiles { selected: 1 }));
    assert_eq!(app.session.profile_name(), "default");

    press(&mut app, KeyCode::Char('r'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.window, Some(Window::Profiles { selected: 0 }));

    press(&mut app, KeyCode::Char('r'));
    for _ in 0.."default".len() {
        press(&mut app, KeyCode::Backspace);
    }
    press(&mut app, KeyCode::Enter);
    assert!(matches!(last(&app), Some(Entry::Error(_))));
    assert_eq!(names(), ["default", "quieter"]);
}

/// Checks that the keys turn on and off the kinds of devices that they select, but not a single
/// device, and that the devices show while their kind is on.
#[proptest(cases = 32)]
fn devices_turn_on_and_off_in_their_window(
    #[strategy(prop::collection::vec(prop::sample::select(vec![
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Enter,
        KeyCode::Char(' '),
    ]), 0..12))]
    keys: Vec<KeyCode>,
) {
    let dir = directory();
    let mut app = app(dir.path());
    app.devices = devices();
    press(&mut app, KeyCode::Char('i'));
    // The kinds are those of `Machine::ALL`, with a device of the first, the second and the last.
    let (mut row, mut on) = (0, [true, false, false, false, false, false, false]);
    for key in keys {
        press(&mut app, key);
        match key {
            KeyCode::Up => row = usize::saturating_sub(row, 1),
            KeyCode::Down => {
                let last = 6 + usize::from(on[0]) + usize::from(on[1]);
                row = (row + 1).min(last);
            }
            _ => {
                let rows = (0..7).flat_map(|i| {
                    let has_device = i < 2 && on[i];
                    [Some(Some(i)), has_device.then_some(None)]
                });
                if let Some(Some(i)) = rows.flatten().nth(row) {
                    let was_on = on[i];
                    if (1..6).contains(&i) {
                        on[1..6].fill(false);
                    }
                    on[i] = !was_on;
                }
            }
        }
        prop_assert_eq!(&app.window, &Some(Window::Devices { selected: row }));
        for inputs in [&app.session.inputs(), app.engine.inputs()] {
            prop_assert_eq!(Machine::ALL.map(|m| inputs.has_machine(m)), on);
        }
    }
}

/// Returns a device of each kind.
pub(crate) fn devices() -> Vec<DeviceStatus> {
    let hid = DeviceInfo {
        machine: Machine::PloverHid,
        name: "Uni v4".to_owned(),
        path: "a".to_owned(),
    };
    [
        (hid, DeviceState::Connected),
        (DeviceInfo::keyboard(), DeviceState::Off),
        (
            DeviceInfo::serial_port(Machine::GeminiPr, "/dev/ttyACM0"),
            DeviceState::Off,
        ),
    ]
    .map(|(device, state)| DeviceStatus { device, state })
    .to_vec()
}

#[test]
fn the_paper_tape_saves_as_it_shows() {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "KAT");
    press(&mut app, KeyCode::Char('t'));
    let paper = app.paper.clone();
    press(&mut app, KeyCode::Char('w'));
    assert!(matches!(last(&app), Some(Entry::Message(_))));
    let notes = fs::read_dir(dir.path().join("paper-tapes"))
        .unwrap()
        .map(|entry| entry.unwrap())
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("steno-notes")
        })
        .unwrap();
    assert_eq!(
        fs::read_to_string(notes.path()).unwrap(),
        format!("{paper}\n")
    );
}

#[test]
fn a_stroke_changes_settings() {
    let dir = directory();
    let mut app = app(dir.path());
    let mut set = |text: &str| {
        let outline = Outline(vec!["SET".to_owned()]);
        app.engine
            .add_entry(0, outline, Output::String(text.to_owned()));
        stroke(&mut app, "SET");
        (app.session.settings(), last(&app).cloned())
    };
    let (settings, _) = set("{PLOVER:SET_CONFIG:'undo_levels':7,'start_attached':True}");
    assert!(settings.contains(&Setting::UndoLevels(7.try_into().unwrap())));
    assert!(settings.contains(&Setting::StartAttached(true)));
    let (after, last) = set("{PLOVER:set_config:'undo_levels':8,'none':True}");
    assert_eq!(after, settings);
    assert!(matches!(last, Some(Entry::Error(_))));
    assert_eq!(self::app(dir.path()).session.settings(), settings);
}

#[test]
fn commands_sent_from_outside_open_windows() {
    let dir = directory();
    let mut app = app(dir.path());
    app.remote = Some(Remote::listen(dir.path()).unwrap());
    remote::send(dir.path(), "lookup").unwrap();
    let start = Instant::now();
    while app.window.is_none() && start.elapsed() < Duration::from_secs(10) {
        app.run_remote_commands();
    }
    assert!(matches!(app.window, Some(Window::Lookup { .. })));
}

#[test]
fn a_new_profile_starts_from_the_defaults() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "fresh");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.session.profile_name(), "fresh");
    let defaults = [
        ("system:commands.json", true),
        ("system:words.json", true),
        ("builtin:numbers", true),
    ];
    assert_eq!(names(&app), named(&defaults));
}

#[test]
fn a_blank_path_adds_nothing() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char('a'));
    type_text(&mut app, " ");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.window, Some(Window::Dictionaries { selected: 0 }));
    assert!(app.messages.is_empty());
}

/// Draws the screen for the targets on it.
fn draw(app: &mut App, width: u16, height: u16) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut targets = Vec::new();
    terminal
        .draw(|frame| targets = view::draw(app, frame))
        .unwrap();
    app.targets = targets;
}

/// Clicks what is for a target.
fn click(app: &mut App, target: Target) {
    draw(app, 140, 50);
    let (area, _) = *app.targets.iter().rfind(|t| t.1 == target).unwrap();
    click_at(app, area.right() - 1, area.y);
}

/// Clicks a cell of the screen.
fn click_at(app: &mut App, column: u16, row: u16) {
    app.event(&Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }));
}

#[test]
fn a_click_acts_on_what_it_hits() {
    let dir = directory();
    let mut app = app(dir.path());
    click(&mut app, Target::Steno);
    assert!(!app.engine.output_enabled());
    click(&mut app, Target::PaperTape);
    assert!(app.paper_tape);
    click(&mut app, Target::Log(LogTab::Messages));
    assert_eq!(app.log_tab, LogTab::Messages);

    click(&mut app, Target::ToggleDictionary(1));
    let expected = named(&[("user.json", true), ("main.json", false)]);
    assert_eq!((names(&app), &app.window), (expected, &None));
    click(&mut app, Target::Dictionary(1));
    assert_eq!(app.window, Some(Window::Dictionaries { selected: 1 }));
    // The first click selects a row and the second one acts on it.
    click(&mut app, Target::Row(0));
    assert_eq!(app.window, Some(Window::Dictionaries { selected: 0 }));
    click(&mut app, Target::Row(0));
    let expected = named(&[("user.json", false), ("main.json", false)]);
    assert_eq!(names(&app), expected);

    // The bottom lines work over an open window.
    click(&mut app, Target::Command('f'));
    type_text(&mut app, "cat");
    click(&mut app, Target::Field(EntryField::Outline));
    type_text(&mut app, "KAT/T");
    assert_eq!(listed(&app), ["KAT/TKOG"]);
    click(&mut app, Target::Key(KeyCode::Esc));
    assert_eq!(app.window, None);
    click(&mut app, Target::Command('?'));
    click(&mut app, Target::Command('t'));
    assert_eq!((&app.window, app.paper_tape), (&None, false));
}

#[test]
fn a_builtin_dictionary_is_added_by_clicks() {
    let dir = directory();
    let mut app = app(dir.path());
    let name = app.session.unused_dictionaries()[1].clone();
    click(&mut app, Target::Command('d'));
    click(&mut app, Target::Key(KeyCode::Char('a')));
    click(&mut app, Target::Row(1));
    click(&mut app, Target::Row(1));
    assert_eq!(names(&app)[0], (name, true));
}

#[test]
fn the_wheel_moves_the_selection_of_a_list() {
    let dir = directory();
    let mut app = app(dir.path());
    let mut scroll = |kind| {
        let modifiers = KeyModifiers::NONE;
        let changed = app.event(&Event::Mouse(MouseEvent {
            kind,
            column: 0,
            row: 0,
            modifiers,
        }));
        let selected = app.selected();
        app.open(Window::Settings {
            selected: selected.unwrap_or(0),
        });
        (changed, selected)
    };
    assert_eq!(scroll(MouseEventKind::ScrollDown), (false, None));
    assert_eq!(scroll(MouseEventKind::ScrollDown), (true, Some(1)));
    assert_eq!(scroll(MouseEventKind::ScrollUp), (true, Some(0)));
    assert_eq!(scroll(MouseEventKind::Moved), (false, Some(0)));
}

/// Checks that tab goes through everything on the screen in turn, and that the arrows go to the
/// side that they point to.
#[proptest(cases = 48)]
fn keys_select_what_is_on_the_screen(
    #[strategy(20..140u16)] width: u16,
    #[strategy(8..50u16)] height: u16,
    #[strategy(prop::collection::vec(0..5usize, 0..20))] keys: Vec<usize>,
) {
    let dir = directory();
    let mut app = app(dir.path());
    draw(&mut app, width, height);
    let targets = app.targets.clone();
    for (i, (_, target)) in targets.iter().enumerate() {
        prop_assert!(!targets[..i].iter().any(|t| t.1 == *target), "{:?}", target);
        press(&mut app, KeyCode::Tab);
        prop_assert_eq!(app.focus, Some(*target));
    }
    press(&mut app, KeyCode::Tab);
    prop_assert_eq!(app.focus, Some(targets[0].1));
    press(&mut app, KeyCode::BackTab);
    prop_assert_eq!(app.focus, targets.last().map(|t| t.1));

    let place = |app: &App| targets.iter().find(|t| Some(t.1) == app.focus).unwrap().0;
    for key in keys {
        let from = place(&app);
        let code = [
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Tab,
        ][key];
        press(&mut app, code);
        let to = place(&app);
        let moved = match code {
            KeyCode::Up => to.y < from.y || targets.iter().all(|t| t.0.y >= from.y),
            KeyCode::Down => to.y > from.y || targets.iter().all(|t| t.0.y <= from.y),
            KeyCode::Left => to.y == from.y && to.x <= from.x,
            KeyCode::Right => to.y == from.y && to.x >= from.x,
            _ => true,
        };
        prop_assert!(moved);
    }
    press(&mut app, KeyCode::Esc);
    prop_assert_eq!((app.focus, app.quit), (None, false));
}

#[test]
fn enter_acts_on_the_selection() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.window, None);
    app.focus = Some(Target::Dictionary(5));
    draw(&mut app, 100, 30);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.window, None);
    app.focus = Some(Target::Profile);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.window, Some(Window::Profiles { selected: 0 }));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.focus, Some(Target::Profile));
    app.focus = Some(Target::Steno);
    press(&mut app, KeyCode::Char(' '));
    assert!(!app.engine.output_enabled());
}

/// Checks that no clicks break the state, and that what they change is saved.
#[proptest]
fn any_clicks_keep_the_dictionaries_in_step(
    #[strategy(20..140u16)] width: u16,
    #[strategy(8..50u16)] height: u16,
    #[strategy(prop::collection::vec(any::<prop::sample::Index>(), 0..25))] clicks: Vec<
        prop::sample::Index,
    >,
) {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "KAT");
    for index in clicks {
        draw(&mut app, width, height);
        let (area, target) = app.targets[index.index(app.targets.len())];
        prop_assert!(area.right() <= width && area.bottom() <= height);
        click_at(&mut app, area.x, area.y);
        prop_assert!(!app.quit || target == Target::Command('q'));
        app.quit = false;
        prop_assert_eq!(names(&app), names(&app_of(dir.path(), &app)));
    }
}

/// Starts another [`App`] of a directory with the profile that one uses.
fn app_of(dir: &Path, app: &App) -> App {
    let config = Config::load_dir(dir).unwrap();
    App::new(Setup::load(config, Some(app.session.profile_name())).unwrap())
}

#[test]
fn a_disabled_steno_still_shows_the_translation() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('o'));
    stroke(&mut app, "KAT");
    let expected = Some(("KAT".to_owned(), "\" cat\"".to_owned()));
    assert_eq!(app.last_stroke, expected);
}

#[test]
fn errors_are_counted_until_the_messages_show() {
    let dir = directory();
    let mut app = app(dir.path());
    app.error("one".to_owned());
    app.error("two".to_owned());
    assert_eq!(app.unread_errors, 2);
    press(&mut app, KeyCode::Char('v'));
    app.error("three".to_owned());
    assert_eq!((app.log_tab, app.unread_errors), (LogTab::Messages, 0));
}

/// Checks that each setting with a list takes the value picked, and goes back to its row.
#[proptest(cases = 48)]
fn any_choice_is_set_from_the_settings(
    #[strategy(any::<prop::sample::Index>())] row: prop::sample::Index,
    #[strategy(any::<prop::sample::Index>())] choice: prop::sample::Index,
    cancel: bool,
) {
    let dir = directory();
    let mut app = app(dir.path());
    let before = app.session.settings();
    let row = row.index(before.len());
    app.open(Window::Settings { selected: row });
    press(&mut app, KeyCode::Enter);
    let Some(Window::Choices { choices, .. }) = app.window.clone() else {
        prop_assert_eq!(app.window, Some(Window::Settings { selected: row }));
        prop_assert_ne!(app.session.settings(), before);
        return Ok(());
    };
    let choice = choice.index(choices.len());
    app.select(choice);
    press(&mut app, if cancel { KeyCode::Esc } else { KeyCode::Enter });
    prop_assert_eq!(&app.window, &Some(Window::Settings { selected: row }));
    let expected = if cancel {
        &before[row]
    } else {
        &choices[choice]
    };
    prop_assert_eq!(&app.session.settings()[row], expected);
}

#[test]
fn problems_of_the_profile_show_at_the_start() {
    let dir = directory();
    fs::remove_file(dir.path().join("main.json")).unwrap();
    let config = Config::load_dir(dir.path()).unwrap();
    let (setup, problems) = Setup::start(config, None).unwrap();
    let mut app = App::new(setup);
    app.report(problems);
    assert_eq!(app.log_tab, LogTab::Messages);
    assert!(matches!(&app.messages[0].1, Entry::Error(e) if e.contains("main.json")));
}

#[test]
fn steno_stays_as_it_was_in_the_next_run() {
    let dir = directory();
    let path = dir.path().join("state.toml");
    for enabled in [false, true] {
        let mut app = app(dir.path());
        app.restore(AppState::load(&path));
        assert_eq!(app.engine.output_enabled(), !enabled);
        // Only a run that starts disabled needs to tell.
        assert_eq!(app.messages.is_empty(), !enabled);
        press(&mut app, KeyCode::Char('o'));
        app.save_state();
        assert_eq!(AppState::load(&path).steno(), enabled);
    }
}

#[test]
fn a_field_ignored_by_a_reload_shows() {
    let dir = directory();
    let mut app = app(dir.path());
    let path = dir.path().join("config.toml");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("typo = 1\n{text}")).unwrap();
    let update = app.session.reload();
    app.reload(update, "configuration");
    let is_told = |e: &Entry| matches!(e, Entry::Error(e) if e.contains("line 1 of "));
    assert_eq!(app.messages.iter().filter(|m| is_told(&m.1)).count(), 1);
}

/// Checks that keys change what the keys of a device press in the engine and the file alike, and
/// that a reset gives back what the system has.
#[proptest(cases = 48)]
fn any_keys_keep_the_keymaps_in_step(
    #[strategy(prop::collection::vec(0..10usize, 0..30))] keys: Vec<usize>,
) {
    let dir = directory();
    let mut app = app(dir.path());
    let in_use = |app: &App| Machine::ALL.map(|machine| app.session.device_keys(machine));
    let of_system = in_use(&app);
    press(&mut app, KeyCode::Char('k'));
    for key in keys {
        press(
            &mut app,
            match key {
                0 | 1 => KeyCode::Down,
                2 => KeyCode::Up,
                3 => KeyCode::Tab,
                4 => KeyCode::Char('s'),
                5 => KeyCode::Char('x'),
                6 => KeyCode::Char('r'),
                7 => KeyCode::Esc,
                _ => KeyCode::Enter,
            },
        );
        if app.window.is_none() {
            press(&mut app, KeyCode::Char('k'));
        }
        let read = self::app(dir.path());
        prop_assert_eq!(in_use(&app), in_use(&read));
        if let Some(Window::Keymap(list)) = &app.window {
            prop_assert!(list.selected < list.keys().len());
            let system = list.keymaps.system();
            prop_assert_eq!(&list.keymaps, &read.session.keymaps_of(system).unwrap());
        }
    }
    while app.window.is_some() {
        press(&mut app, KeyCode::Esc);
    }
    press(&mut app, KeyCode::Char('k'));
    for _ in Machine::ALL {
        if let Some(Window::Keymap(list)) = &app.window
            && list.keymaps.is_changed(list.machine)
        {
            press(&mut app, KeyCode::Char('r'));
            press(&mut app, KeyCode::Enter);
        }
        press(&mut app, KeyCode::Tab);
    }
    prop_assert_eq!(in_use(&app), of_system);
}

#[test]
fn a_key_presses_the_steno_key_picked_for_it() {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('k'));
    let Some(Window::Keymap(list)) = &app.window else {
        panic!("{:?}", app.window);
    };
    let (bit, _) = list.keys()[0];
    let steno_key = *app.session.layout().keys.last().unwrap();
    press(&mut app, KeyCode::Enter);
    (0..40).for_each(|_| press(&mut app, KeyCode::Down));
    press(&mut app, KeyCode::Enter);
    let keys = app.session.device_keys(Machine::PloverHid);
    assert_eq!(keys.get(bit), Some(steno_key));
}

/// Adds a plugin with an optional source, which is there or not, and one that is not valid.
pub(crate) fn write_plugins(dir: &Path, fetched: bool) {
    let mine = dir.join("plugins/mine");
    let files = mine.join("sources/words");
    fs::create_dir_all(if fetched { &files } else { &mine }).unwrap();
    let rev = "0".repeat(40);
    let toml = format!(
        "[sources.words]\ngit = \"url\"\nrev = {rev:?}\noptional = true\ndescription = \"More words\"\n"
    );
    fs::write(mine.join("plugin.toml"), toml).unwrap();
    fs::create_dir_all(dir.join("plugins/typo")).unwrap();
    fs::write(dir.join("plugins/typo/plugin.toml"), "system = 1\n").unwrap();
}

/// Waits for the command on plugins to end.
fn wait_for_plugins(app: &mut App) {
    let start = Instant::now();
    while app.plugin_command().is_some() {
        assert!(start.elapsed() < Duration::from_secs(10));
        app.follow_plugins();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Checks that each key runs its command on the plugin of the selected row, and that the list stays
/// open and tells of a failure only.
#[proptest(cases = 32)]
fn a_key_runs_its_command_on_the_selected_plugin(
    #[strategy(0..3usize)] row: usize,
    #[strategy(prop::sample::select("uUrx ".chars().collect::<Vec<_>>()))] key: char,
    fetched: bool,
    fails: bool,
) {
    let dir = directory();
    write_plugins(dir.path(), fetched);
    let mut app = app(dir.path());
    app.run_plugin_command = if fails {
        |_, _, _, _| Err(io::Error::other("offline").into())
    } else {
        |_, _, _, print| {
            print("a line".to_owned());
            Ok(())
        }
    };
    press(&mut app, KeyCode::Char('u'));
    (0..row).for_each(|_| press(&mut app, KeyCode::Down));
    press(&mut app, KeyCode::Char(key));
    if key == 'r' || key == 'x' {
        prop_assert_eq!(app.plugin_command(), None);
        press(&mut app, KeyCode::Enter);
    }
    let name = if row == 0 { "typo" } else { "mine" };
    let source = if fetched { "unfetch" } else { "fetch" };
    let expected = match key {
        'u' => Some(("update", name)),
        'U' => Some(("update", "all plugins")),
        'r' => Some(("reinstall", name)),
        'x' => Some(("uninstall", name)),
        _ => (row == 2).then_some((source, "words")),
    };
    prop_assert_eq!(app.plugin_command(), expected);
    wait_for_plugins(&mut app);
    prop_assert!(
        matches!(app.window, Some(Window::Plugins { .. })),
        "{:?}",
        app.window
    );
    prop_assert_eq!(app.problem.is_some(), fails && expected.is_some());
    let line = Entry::Message("a line".to_owned());
    prop_assert_eq!(
        messages(&app).contains(&&line),
        !fails && expected.is_some()
    );
}

#[test]
fn a_plugin_that_is_there_is_replaced_only_if_the_user_agrees() {
    let dir = directory();
    let mut app = app(dir.path());
    app.run_plugin_command = |_, _, _, _| Ok(());
    app.taken_dir = |url| (url == "host/taken").then(|| "plugins/taken".into());
    for (url, command) in [("host/taken", "reinstall"), ("host/new", "install")] {
        press(&mut app, KeyCode::Char('u'));
        press(&mut app, KeyCode::Char('a'));
        // The default URL is selected, so that typing replaces it.
        type_text(&mut app, url);
        press(&mut app, KeyCode::Enter);
        if command == "reinstall" {
            assert!(matches!(app.window, Some(Window::ReplacePlugin { .. })));
            press(&mut app, KeyCode::Enter);
        }
        assert_eq!(app.plugin_command().unwrap().0, command);
        wait_for_plugins(&mut app);
        press(&mut app, KeyCode::Esc);
    }
}

#[test]
fn the_welcome_installs_the_first_system_until_it_is_dismissed() {
    let dir = directory();
    let config = "[profiles.default]\nsystem = \"qlover-defaults/lapwing\"\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    let start = || {
        let config = Config::load_dir(dir.path()).unwrap();
        let mut app = App::new(Setup::start(config, None).unwrap().0);
        app.restore(AppState::load(&dir.path().join("state.toml")));
        app.fail("profile not fully loaded", io::Error::other("no system"));
        app.welcome();
        assert_eq!(app.problem, None);
        app
    };
    let mut app = start();
    assert_eq!(app.window, Some(Window::Welcome));
    app.run_plugin_command = |_, _, _, _| Ok(());
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.plugin_command(), Some(("install", "qlover-defaults")));
    wait_for_plugins(&mut app);

    let mut app = start();
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.window, None);
    assert_eq!(start().window, None);
}

/// Checks that a new user can keep the settings next to the program and go back, but does not
/// leave a portable folder that has settings.
#[test]
fn the_welcome_lets_the_user_choose_where_the_settings_are() {
    let dir = directory();
    let mut app = app(dir.path());
    app.window = Some(Window::Welcome);
    app.switch_portable = |_| panic!("there is no switching");
    press(&mut app, KeyCode::Down);
    app.portable = Some(true);
    press(&mut app, KeyCode::Up);
    app.portable = Some(false);
    press(&mut app, KeyCode::Up);
    app.switch_portable = |_| Err(io::ErrorKind::PermissionDenied.into());
    press(&mut app, KeyCode::Down);
    assert!(app.problem.is_some());
    assert_eq!(app.portable, Some(false));
    assert_eq!(app.session.config().dir(), dir.path());

    // Neither folder exists, as for a new user.
    let place = |portable| std::env::temp_dir().join(format!("qlover-no-such-folder-{portable}"));
    app.switch_portable =
        |portable| Ok(std::env::temp_dir().join(format!("qlover-no-such-folder-{portable}")));
    for (key, portable) in [(KeyCode::Down, true), (KeyCode::Up, false)] {
        press(&mut app, key);
        assert_eq!(app.portable, Some(portable));
        assert_eq!(app.session.config().dir(), place(portable));
        assert_eq!(app.window, Some(Window::Welcome));
    }
}
