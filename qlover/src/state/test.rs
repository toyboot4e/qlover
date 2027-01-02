use std::fs;

use test_strategy::proptest;

use super::AppState;

/// Checks that the last state is read again, from a folder that did not exist.
#[proptest(cases = 32)]
fn the_last_state_is_read_again(changes: Vec<bool>, dismissed: bool, name: String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("qlover/state.toml");
    let mut state = AppState::load(&path);
    if dismissed {
        state.dismiss_welcome().unwrap();
    }
    for steno in &changes {
        state.set_steno(*steno).unwrap();
    }
    state.set_feedback_name(&name).unwrap();
    let read = AppState::load(&path);
    proptest::prop_assert_eq!(read.feedback_name(), name);
    proptest::prop_assert_eq!(read.steno(), changes.last().copied().unwrap_or(true));
    proptest::prop_assert_eq!(read.welcome_dismissed(), dismissed);
    proptest::prop_assert_eq!(read, state);
}

#[proptest(cases = 16)]
fn a_moved_state_is_read_from_its_new_file(steno: bool) {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::load(&dir.path().join("state.toml"));
    state.set_steno(steno).unwrap();
    let path = dir.path().join("other/state.toml");
    state.move_to(path.clone()).unwrap();
    proptest::prop_assert_eq!(AppState::load(&path), state);
}

#[test]
fn a_file_of_an_earlier_version_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.toml");
    fs::write(&path, "steno = false\n").unwrap();
    let state = AppState::load(&path);
    assert!(!state.steno() && !state.welcome_dismissed() && state.feedback_name().is_empty());
}

#[test]
fn an_invalid_file_leaves_steno_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.toml");
    for text in ["", "steno = 1", "not toml"] {
        fs::write(&path, text).unwrap();
        assert!(AppState::load(&path).steno());
    }
}
