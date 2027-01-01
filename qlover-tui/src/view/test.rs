use proptest::prelude::*;
use qlover::{
    EntryField,
    config::{Config, Setting, Setup},
    input::{ConnectError, DeviceState, Machine},
    model::{
        board::{Board, BoardShape, DeviceKeymap},
        systems::{StenoSystem, data::DataSystem},
    },
    permission::Permission,
};
use ratatui::{
    Terminal,
    backend::TestBackend,
    crossterm::event::KeyCode,
    style::{Color, Modifier},
};
use test_strategy::proptest;

use super::draw;
use crate::app::{
    App, Entry, Target, Window,
    test::{app, devices, directory, press, stroke, type_text, write_plugins},
};

/// Draws the screen.
fn screen(app: &App, width: u16, height: u16) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| drop(draw(app, frame))).unwrap();
    terminal
}

/// Returns the keys of the default system of the tests on a keyboard.
fn with_board(shape: BoardShape) -> Board {
    let toml = include_str!("../../../qlover/testdata/plugins/test/english/system.toml");
    let system = DataSystem::from_toml(toml).unwrap();
    let keys = system.system_keys(Machine::PloverHid);
    let keymap = DeviceKeymap::of(system.keyboard(), &keys);
    Board::new(system.keyboard(), &keymap, shape)
}

/// Compares the screen with its golden file, `snapshots/<name>.snap`.
///
/// Run the tests with `INSTA_UPDATE=always` to write the files anew, and look at the difference.
macro_rules! assert_screen {
    ($name:literal, $app:expr, $width:expr, $height:expr) => {
        insta::with_settings!({ prepend_module_to_snapshot => false, omit_expression => true }, {
            insta::assert_snapshot!($name, screen($app, $width, $height).backend());
        });
    };
}

#[test]
fn a_missing_permission_shows_in_full() {
    let dir = directory();
    let mut app = app(dir.path());
    let permission = Permission::Hidraw {
        vendor: 0xfeed,
        product: 0x1,
    };
    let mut devices = devices();
    devices.truncate(1);
    devices[0].state = DeviceState::Failed(ConnectError::Denied(permission));
    app.devices_changed(devices, Vec::new());
    assert_screen!("permission", &app, 100, 24);
    press(&mut app, KeyCode::Char('g'));
    assert_screen!("permission_hidden", &app, 100, 24);
    press(&mut app, KeyCode::Char('g'));
    assert_screen!("permission", &app, 100, 24);
}

#[test]
fn screens_match_their_golden_files() {
    let dir = directory();
    let mut app = app(dir.path());
    assert_screen!("empty", &app, 110, 26);
    for steno in ["KAT", "TKOG", "PWAT", "KAT", "TKOG"] {
        stroke(&mut app, steno);
    }
    assert_screen!("strokes", &app, 110, 26);
    assert_screen!("narrow", &app, 60, 20);
    assert_screen!("tall", &app, 60, 34);
    for (name, board) in [
        ("uni_v4", BoardShape::UniV4),
        ("polyglot", BoardShape::Polyglot),
        ("asterisk", BoardShape::Asterisk),
        ("leversteno", BoardShape::Leversteno),
        ("multisteno", BoardShape::Multisteno),
        ("ecosteno", BoardShape::Ecosteno),
        ("jarne", BoardShape::Jarne),
        ("jaffle", BoardShape::Jaffle),
        ("mejiro_31", BoardShape::Mejiro31),
        ("keyboard", BoardShape::Keyboard),
    ] {
        app.board = with_board(board);
        insta::with_settings!({ prepend_module_to_snapshot => false, omit_expression => true }, {
            insta::assert_snapshot!(format!("board_{name}"), screen(&app, 110, 26).backend());
        });
    }
    app.board = with_board(BoardShape::StenoMachine);
    press(&mut app, KeyCode::Char('t'));
    assert_screen!("paper_tape", &app, 60, 20);
    press(&mut app, KeyCode::Char('t'));
    app.push(Entry::Message("steno enabled".to_owned()));
    app.push(Entry::Error("cannot type".to_owned()));
    assert_screen!("unread_error", &app, 110, 26);
    press(&mut app, KeyCode::Char('v'));
    app.greet();
    for (time, _) in &mut app.messages {
        *time = jiff::civil::time(12, 34, 56, 0);
    }
    assert_screen!("messages", &app, 110, 26);
    press(&mut app, KeyCode::Char('v'));

    press(&mut app, KeyCode::Char('?'));
    assert_screen!("help", &app, 100, 24);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('p'));
    assert_screen!("profiles", &app, 100, 24);
    press(&mut app, KeyCode::Char('n'));
    assert_screen!("new_profile", &app, 100, 24);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('r'));
    assert_screen!("rename_profile", &app, 100, 24);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('x'));
    assert_screen!("remove_profile", &app, 100, 24);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('e'));
    let settings = app.session.settings();
    // Only sessions on Linux without X11 have this setting.
    if settings
        .iter()
        .any(|s| matches!(s, Setting::KeyboardLayout(_)))
    {
        assert_screen!("settings_with_layout", &app, 100, 24);
    } else {
        assert_screen!("settings", &app, 100, 24);
    }
    press(&mut app, KeyCode::Esc);

    app.devices = devices();
    app.window = Some(Window::Devices { selected: 1 });
    assert_screen!("devices", &app, 100, 24);
    press(&mut app, KeyCode::Esc);
    app.devices.clear();

    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Down);
    assert_screen!("pick_key", &app, 100, 24);
    press(&mut app, KeyCode::Enter);
    assert_screen!("keymap", &app, 100, 24);
    press(&mut app, KeyCode::Char('r'));
    assert_screen!("reset_keymap", &app, 100, 24);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('l'));
    type_text(&mut app, "dog");
    assert_screen!("lookup", &app, 100, 24);
    app.activate(Target::Field(EntryField::Outline));
    type_text(&mut app, "KAT/TKOG");
    assert_screen!("lookup_outline", &app, 100, 24);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('f'));
    type_text(&mut app, "c");
    assert_screen!("entries", &app, 100, 24);
    press(&mut app, KeyCode::Enter);
    assert_screen!("edit_entry", &app, 100, 24);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char(' '));
    assert_screen!("dictionaries", &app, 100, 24);
    press(&mut app, KeyCode::Char('a'));
    assert_screen!("add_dictionary", &app, 100, 24);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('r'));
    type_text(&mut app, "?");
    press(&mut app, KeyCode::Enter);
    assert_screen!("rename_dictionary", &app, 100, 24);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('v'));
    assert_screen!("view_dictionary", &app, 100, 24);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);

    press(&mut app, KeyCode::Char('a'));
    type_text(&mut app, "KAT");
    assert_screen!("add_translation", &app, 100, 24);
}

#[test]
fn plugins_match_their_golden_files() {
    let dir = directory();
    write_plugins(dir.path(), true);
    // Its error has the path of the directory, which is not as long everywhere.
    std::fs::remove_dir_all(dir.path().join("plugins/typo")).unwrap();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('u'));
    press(&mut app, KeyCode::Down);
    assert_screen!("plugins", &app, 100, 24);
    press(&mut app, KeyCode::Char('a'));
    assert_screen!("install_plugin", &app, 100, 24);
    app.window = Some(Window::Welcome);
    app.portable_folders = |portable| match portable {
        true => vec!["/program/qlover-data".into()],
        false => vec!["/settings/qlover".into(), "/data/qlover".into()],
    };
    assert_screen!("welcome_without_a_choice", &app, 100, 24);
    app.portable = Some(true);
    assert_screen!(
        "welcome_with_settings_in_the_portable_folder",
        &app,
        100,
        24
    );
    app.portable = Some(false);
    assert_screen!("welcome_with_settings", &app, 100, 24);
    std::fs::remove_file(dir.path().join("config.toml")).unwrap();
    assert_screen!("welcome", &app, 100, 24);
}

#[test]
fn problems_of_dictionaries_and_the_system_show() {
    let dir = directory();
    std::fs::write(dir.path().join("user.json"), r#"{"KAT": "cat", "?": "no"}"#).unwrap();
    let path = dir.path().join("config.toml");
    // The error of a missing file would have its path, which is not as long everywhere.
    let start = |system: &str| {
        let config = format!(
            "[profiles.default]\nsystem = {system:?}\ndictionaries = [\"user.json\", \"plugin:mine/none\"]\n"
        );
        std::fs::write(&path, config).unwrap();
        let config = Config::load_dir(dir.path()).unwrap();
        App::new(Setup::start(config, None).unwrap().0)
    };
    let mut app = start("english");
    press(&mut app, KeyCode::Char('d'));
    assert_screen!("dictionary_problems", &app, 110, 26);

    let mut app = start("none");
    press(&mut app, KeyCode::Char('e'));
    assert_screen!("system_problem", &app, 110, 26);
}

/// Checks that a failure shows whichever row of a long list is selected.
#[proptest(cases = 32)]
fn a_failure_shows_below_a_long_list(#[strategy(0..50usize)] down: usize) {
    let dir = directory();
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char('k'));
    (0..down).for_each(|_| press(&mut app, KeyCode::Down));
    app.problem = Some("it failed".to_owned());
    let text = screen(&app, 100, 24).backend().to_string();
    prop_assert!(text.contains("it failed"), "{}", text);
}

/// Checks the colors, which the golden files leave out.
#[test]
fn the_keys_of_the_last_stroke_are_lit() {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "KAT");
    stroke(&mut app, "TKOG");
    let terminal = screen(&app, 110, 26);
    let mut lit = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        // The header has the name of the application on the same color.
        .skip(110)
        .filter(|cell| cell.bg == Color::Cyan)
        .flat_map(|cell| cell.symbol().chars())
        .filter(char::is_ascii_uppercase)
        .collect::<Vec<_>>();
    lit.sort_unstable();
    assert_eq!(lit, ['G', 'K', 'O', 'T']);
}

/// Checks that the letters of the keys have colors that no theme of the terminal changes.
#[test]
fn the_keys_do_not_depend_on_the_theme() {
    let dir = directory();
    let app = app(dir.path());
    let terminal = screen(&app, 110, 26);
    let cells = terminal.backend().buffer().content().iter();
    let keys = cells.filter(|cell| cell.bg == Color::Indexed(240));
    let letters = keys.filter(|cell| cell.symbol() != " ").collect::<Vec<_>>();
    assert!(letters.len() > 20);
    assert!(letters.iter().all(|cell| cell.fg == Color::Indexed(255)));
}

/// Checks that no size of the terminal breaks the drawing.
#[proptest]
fn any_size_draws(
    #[strategy(1..140u16)] width: u16,
    #[strategy(1..50u16)] height: u16,
    #[strategy(prop::option::of(prop::sample::select("?lafdcepiku".chars().collect::<Vec<_>>())))]
    window: Option<char>,
    paper_tape: bool,
    show_suggestions: bool,
    #[strategy(prop::sample::select(&BoardShape::ALL))] shape: BoardShape,
) {
    let dir = directory();
    let mut app = app(dir.path());
    stroke(&mut app, "KAT");
    app.board = with_board(shape);
    app.paper_tape = paper_tape;
    app.show_suggestions = show_suggestions;
    if let Some(key) = window {
        press(&mut app, KeyCode::Char(key));
    }
    screen(&app, width, height);
}

/// Checks that one line of a list stands out, in colors that do not depend on the terminal's own.
#[proptest(cases = 48)]
fn the_selected_line_stands_out(
    #[strategy(prop::sample::select("epdfku".chars().collect::<Vec<_>>()))] list: char,
    #[strategy(0..20usize)] down: usize,
) {
    let dir = directory();
    write_plugins(dir.path(), true);
    let mut app = app(dir.path());
    press(&mut app, KeyCode::Char(list));
    if list == 'f' {
        type_text(&mut app, "c");
    }
    for _ in 0..down {
        press(&mut app, KeyCode::Down);
    }
    let terminal = screen(&app, 100, 40);
    let buffer = terminal.backend().buffer();
    // The header has the name of qlover on the same color.
    let rows = buffer
        .content()
        .chunks(100)
        .skip(1)
        .filter(|row| row.iter().any(|c| c.bg == Color::Cyan));
    prop_assert_eq!(rows.count(), 1);
    for cell in buffer.content() {
        prop_assert!(!cell.modifier.contains(Modifier::REVERSED));
        if cell.bg == Color::Cyan {
            prop_assert_eq!(cell.fg, Color::Indexed(16));
            prop_assert!(!cell.modifier.contains(Modifier::DIM));
        }
    }
}
