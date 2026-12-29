use std::fs;

use test_strategy::proptest;

use super::AppState;

/// Checks that the last state is read again, from a folder that did not exist.
#[proptest(cases = 32)]
fn the_last_state_is_read_again(changes: Vec<bool>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("qlover/state.toml");
    let mut state = AppState::load(&path);
    for steno in &changes {
        state.set_steno(*steno).unwrap();
    }
    let read = AppState::load(&path);
    proptest::prop_assert_eq!(read.steno(), changes.last().copied().unwrap_or(true));
    proptest::prop_assert_eq!(read, state);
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
