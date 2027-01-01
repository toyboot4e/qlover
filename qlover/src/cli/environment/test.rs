use std::{fs, path::MAIN_SEPARATOR_STR};

use proptest::prelude::*;
use test_strategy::proptest;

use super::*;
use crate::{cli::ConfigLocation, config::test::testdata};

#[test]
fn every_line_names_what_it_tells() {
    let environment = Environment {
        os: "Debian (x86_64)".to_owned(),
        session: Some("Wayland, GNOME".to_owned()),
        layout: Some("German".to_owned()),
        profile: "main".to_owned(),
        system: SystemSource("qlover-defaults/english".into()),
        inputs: Inputs::default(),
        devices: vec![DeviceInfo {
            machine: Machine::PloverHid,
            name: "Uni v4".to_owned(),
            path: "/dev/hidraw0".to_owned(),
        }],
        missing: vec![Permission::Uinput],
        plugins_dirs: vec!["no-such-folder".into()],
        plugins: vec![
            PluginInfo {
                dir: "p/a".into(),
                commit: Some("0123abc".to_owned()),
                fetched: vec!["x".to_owned(), "y".to_owned()],
                not_fetched: vec!["z".to_owned()],
            },
            PluginInfo {
                dir: "p/b".into(),
                commit: None,
                fetched: Vec::new(),
                not_fetched: Vec::new(),
            },
        ],
        state: Some("state.toml".into()),
    };
    let expected = "\
- OS: Debian (x86_64)
- Session: Wayland, GNOME
- Keyboard layout: `German`
- Profile: `main`
- Steno system: `qlover-defaults/english`
- Machines: Plover HID
  - `Uni v4 (Plover HID)`
- Missing permissions:
  - no write access to /dev/uinput to use the keyboard
- Plugin folders:
  - `no-such-folder` (not found)
- Plugins:
  - `p/a` at `0123abc`
    - Optional sources installed: `x`, `y`
    - Optional sources not installed: `z`
  - `p/b`
- State: `state.toml`
";
    assert_eq!(environment.to_string(), expected);
}

#[test]
fn the_profile_is_that_of_the_arguments() {
    let environment = Environment::new(&Args {
        config: Some(ConfigLocation::File(testdata("config.toml"))),
        ..Args::default()
    });
    assert!(!environment.profile.is_empty());
    assert_eq!(environment.system.to_string(), "test/english");
    // The repository that the plugin is in is not its own.
    let dir = testdata("plugins").join("test");
    let plugin = environment.plugins.iter().find(|plugin| plugin.dir == dir);
    assert_eq!(plugin.unwrap().commit, None);
    assert!(
        environment
            .os
            .ends_with(&format!("({})", env::consts::ARCH))
    );
}

#[proptest]
fn only_optional_sources_are_listed_by_whether_they_are_fetched(
    #[strategy(prop::collection::btree_map("[a-z]{1,6}", any::<(bool, bool)>(), 0..5))]
    sources: std::collections::BTreeMap<String, (bool, bool)>,
) {
    // These names have another meaning.
    let reserved = ["builtin", "system", "plugin"];
    prop_assume!(reserved.iter().all(|name| !sources.contains_key(*name)));
    let dir = tempfile::tempdir().unwrap();
    let mut toml = String::new();
    for (name, (optional, fetched)) in &sources {
        let rev = "0".repeat(40);
        toml += &format!("[sources.{name}]\ngit = \"\"\nrev = \"{rev}\"\noptional = {optional}\n");
        if *fetched {
            fs::create_dir_all(dir.path().join("sources").join(name)).unwrap();
        }
    }
    fs::write(dir.path().join("plugin.toml"), toml).unwrap();
    let plugin = Plugin::read("test".to_owned(), dir.path().to_owned()).unwrap();
    let info = PluginInfo::new(&plugin);
    let names = |fetched| {
        let of_kind = sources.iter().filter(|(_, s)| **s == (true, fetched));
        of_kind.map(|(name, _)| name.clone()).collect::<Vec<_>>()
    };
    prop_assert_eq!(info.fetched, names(true));
    prop_assert_eq!(info.not_fetched, names(false));
}

#[proptest]
fn only_the_home_directory_is_hidden(
    #[strategy("[a-z]{1,6}")] user: String,
    #[strategy("[a-z]{1,6}")] file: String,
) {
    let path = |parts: &[&str]| {
        let root = if cfg!(windows) { "C:" } else { "" };
        [&[root], parts].concat().join(MAIN_SEPARATOR_STR)
    };
    let home = path(&["home", &user]);
    let hide = |text: &str| hide_home(text, Path::new(&home));
    let hidden = format!("a ~{MAIN_SEPARATOR_STR}{file}: b");
    prop_assert_eq!(
        hide(&format!("a {}: b", path(&["home", &user, &file]))),
        hidden
    );
    // The directory of another user can start with the same name.
    let other = path(&["home", &format!("{user}x"), &file]);
    prop_assert_eq!(hide(&other), other.clone());
    prop_assert_eq!(hide_home(&other, Path::new("/")), other);
}
