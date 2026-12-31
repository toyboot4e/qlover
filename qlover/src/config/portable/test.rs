use std::{fs, path::Path};

use proptest::prelude::*;
use test_strategy::proptest;

use super::{PORTABLE_DIR, base_of, is_writable, remove};

#[test]
fn the_folder_is_beside_the_program_or_its_application() {
    for (program, base) in [
        ("/opt/qlover", "/opt/qlover"),
        ("/Apps/Qlover.app/Contents/MacOS", "/Apps"),
        ("/src/Contents/MacOS", "/src/Contents/MacOS"),
        ("/Apps/Qlover.app", "/Apps/Qlover.app"),
    ] {
        assert_eq!(base_of(Path::new(program)), Path::new(base));
    }
}

#[test]
fn telling_whether_a_folder_is_writable_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(is_writable(dir.path()));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    assert!(!is_writable(&dir.path().join("missing")));
}

/// Checks that the folder is removed only without anything of the user, and is left whole
/// otherwise.
#[proptest(cases = 64)]
fn only_a_folder_without_files_of_the_user_is_removed(
    #[strategy(prop::sample::subsequence(
        vec!["state.toml", "qlover.sock", "plugins/", "config.toml", "user.json", "plugins/a/", "systems/a/"],
        0..=7,
    ))]
    names: Vec<&'static str>,
) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join(PORTABLE_DIR);
    fs::create_dir(&dir).unwrap();
    for name in &names {
        if name.ends_with('/') {
            fs::create_dir_all(dir.join(name)).unwrap();
        } else {
            fs::write(dir.join(name), "").unwrap();
        }
    }
    let of_user = ["config.toml", "user.json", "plugins/a/", "systems/a/"];
    let keeps = names.iter().any(|name| of_user.contains(name));
    prop_assert_eq!(remove(&dir).is_err(), keeps);
    prop_assert_eq!(dir.exists(), keeps);
    if keeps {
        prop_assert!(names.iter().all(|name| dir.join(name).exists()));
    } else {
        prop_assert!(remove(&dir).is_ok());
    }
}
