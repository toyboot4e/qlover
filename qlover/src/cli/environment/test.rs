use std::path::MAIN_SEPARATOR_STR;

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
    };
    let expected = "\
os: Debian (x86_64)
session: Wayland, GNOME
keyboard layout: German
profile: main
steno system: qlover-defaults/english
machines: Plover HID
device: Uni v4 (Plover HID)
missing: no write access to /dev/uinput to use the keyboard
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
    assert!(
        environment
            .os
            .ends_with(&format!("({})", env::consts::ARCH))
    );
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
