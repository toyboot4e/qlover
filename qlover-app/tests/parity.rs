//! Tells what one frontend can do and the other cannot, from the methods of the session that each
//! calls.

#![cfg(test)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// Methods that the GUI calls and the TUI does not, each with the reason.
const ONLY_GUI: &[(&str, &str)] = &[
    (
        "add_dictionary",
        "the TUI inserts at the first place, which is the same",
    ),
    (
        "available_dictionaries",
        "the GUI also lists those in use, with a check, where the TUI has them in its list",
    ),
    (
        "board_as",
        "the keymap page of the GUI draws a keyboard, where the TUI has a list",
    ),
    (
        "clone",
        "the GUI reads files in another thread, and the TUI waits for them",
    ),
    ("has_default_plugin", "not in the TUI yet"),
    ("has_system", "not in the TUI yet"),
    ("has_system_in", "not in the TUI yet"),
    ("keymaps", "not in the TUI yet"),
    ("keymaps_of", "not in the TUI yet"),
    (
        "log_path",
        "the GUI shows the folder of the stroke log in the file manager",
    ),
    ("needs_default_plugin", "not in the TUI yet"),
    (
        "next",
        "the GUI disables the buttons that have nothing to undo, where the TUI tells so",
    ),
    ("plugin_errors", "not in the TUI yet"),
    ("plugins", "not in the TUI yet"),
    ("reload_plugins", "not in the TUI yet"),
    ("reset_keymap", "not in the TUI yet"),
    (
        "set_app",
        "the settings of the application are about the window",
    ),
    ("set_key", "not in the TUI yet"),
    (
        "show_app",
        "the settings of the application are about the window",
    ),
    (
        "start_in",
        "the welcome of the GUI can make Qlover portable, which `qlover-data` beside the program does too",
    ),
    ("system_path", "the GUI shows files in the file manager"),
];

/// Methods that the TUI calls and the GUI does not, each with the reason.
const ONLY_TUI: &[(&str, &str)] = &[(
    "chord_mode",
    "a key of the TUI goes through the modes, which the GUI picks from its settings",
)];

/// Returns the source files under a directory, without those of tests.
fn sources(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    entries
        .filter(|path| path.file_stem().is_some_and(|stem| stem != "test"))
        .flat_map(|path| {
            if path.is_dir() {
                sources(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

/// Returns the methods that a text calls on a session or on its history, also over several lines.
fn calls(text: &str) -> BTreeSet<String> {
    let is_code = |line: &&str| !line.trim_start().starts_with("//");
    let code = text.lines().filter(is_code).collect::<Vec<_>>().join("\n");
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    ["session", "history"]
        .into_iter()
        .flat_map(|receiver| code.match_indices(receiver))
        .filter(|(at, _)| !code[..*at].ends_with(is_name))
        .filter_map(|(at, receiver)| {
            let rest = code[at + receiver.len()..].trim_start().strip_prefix('.')?;
            let rest = rest.trim_start();
            let (name, rest) = rest.split_at(rest.find(|c| !is_name(c))?);
            rest.starts_with('(').then(|| name.to_owned())
        })
        .collect()
}

/// Returns the methods that a frontend calls.
fn calls_of(frontend: &str) -> BTreeSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let files = sources(&dir.join(frontend).join("src"));
    let texts = files.iter().map(|path| fs::read_to_string(path).unwrap());
    texts.flat_map(|text| calls(&text)).collect()
}

/// Asserts that the methods which only one frontend calls are those of a list.
#[track_caller]
fn assert_gaps(has: &str, lacks: &str, accepted: &[(&str, &str)]) {
    let (has_calls, lacks_calls) = (calls_of(has), calls_of(lacks));
    let reasons = accepted.iter().copied().collect::<BTreeMap<_, _>>();
    let gaps = has_calls.difference(&lacks_calls).map(String::as_str);
    let gaps = gaps.collect::<BTreeSet<_>>();
    let accepted = reasons.keys().copied().collect::<BTreeSet<_>>();
    let new = gaps.difference(&accepted).collect::<Vec<_>>();
    let stale = accepted.difference(&gaps).collect::<Vec<_>>();
    assert!(
        new.is_empty(),
        "{has} calls {new:?} and {lacks} does not: add what they do there, or a reason here"
    );
    assert!(stale.is_empty(), "{stale:?} are no gaps anymore");
    assert!(reasons.values().all(|reason| !reason.is_empty()));
}

#[test]
fn the_tui_does_what_the_gui_does() {
    assert_gaps("qlover-gui", "qlover-tui", ONLY_GUI);
}

#[test]
fn the_gui_does_what_the_tui_does() {
    assert_gaps("qlover-tui", "qlover-gui", ONLY_TUI);
}

#[test]
fn calls_are_found_over_lines_and_not_in_comments() {
    let text = "self\n    .session\n    .writable();\n// session.no()\nmy_session.no();\n\
                session.field;\nhistory.step(&mut session, redo)";
    assert_eq!(calls(text), ["step", "writable"].map(str::to_owned).into());
}
