use std::{env, fs, path::Path, process::Command};

use proptest::prelude::*;
use test_strategy::proptest;

use super::{
    FAKE_PROGRAM_DIR, PORTABLE_DIR, base_of, choice, folders, has, is_writable, remove, switch,
};
use crate::config::Config;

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

/// Checks that the paths follow the folder as it comes and goes, and who can choose.
///
/// The test runs itself again with a folder of the program, as setting a variable of its own
/// process would reach the other tests.
#[cfg_attr(
    not(debug_assertions),
    ignore = "only debug builds take the folder of the program from a variable"
)]
#[test]
fn switching_moves_every_path_and_back() {
    const NAME: &str = "config::portable::test::switching_moves_every_path_and_back";
    let Some(program) = env::var_os(FAKE_PROGRAM_DIR) else {
        let dir = tempfile::tempdir().unwrap();
        let output = Command::new(env::current_exe().unwrap())
            .args(["--exact", NAME])
            .env(FAKE_PROGRAM_DIR, dir.path().join("program"))
            .env("XDG_CONFIG_HOME", dir.path())
            .env("XDG_DATA_HOME", dir.path())
            .env("XDG_STATE_HOME", dir.path())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{text}");
        assert!(text.contains("1 passed"), "{text}");
        return;
    };
    let program = Path::new(&program);
    let paths = || {
        [
            Config::default_dir().unwrap(),
            Config::default_path().unwrap(),
            Config::default_plugins_dir().unwrap(),
            Config::default_state_path().unwrap(),
        ]
    };
    let of_user = paths();
    let places = [vec![of_user[0].clone()], vec![program.join(PORTABLE_DIR)]];
    assert_eq!([false, true].map(folders), places);
    let config = |path: &Path| Config::load_new_dir(path.parent().unwrap()).unwrap();
    // There is no writing into a folder that does not exist.
    assert_eq!(choice(&config(&of_user[1])), None);
    fs::create_dir(program).unwrap();
    assert_eq!(choice(&config(&of_user[1])), Some(false));
    assert_eq!(choice(&config(&program.join("config.toml"))), None);

    let portable = program.join(PORTABLE_DIR);
    assert_eq!(switch(true).unwrap(), portable);
    let files = ["config.toml", "plugins", "state.toml"].map(|name| portable.join(name));
    assert_eq!(paths()[0], portable);
    assert_eq!(paths()[1..], files);
    assert_eq!(
        [false, true].map(folders),
        places,
        "they do not depend on the choice"
    );
    assert_eq!(choice(&config(&files[0])), Some(true));
    assert!(has(&config(&files[0])) && !has(&config(&of_user[1])));
    assert_eq!(choice(&config(&of_user[1])), None);

    fs::write(&files[0], "").unwrap();
    assert!(switch(false).is_err());
    assert_eq!(paths()[0], portable);
    fs::remove_file(&files[0]).unwrap();
    assert_eq!(switch(false).unwrap(), of_user[0]);
    assert!(!has(&config(&files[0])) && !has(&config(&of_user[1])));
    assert_eq!(paths(), of_user);
    assert!(!portable.exists());
}
