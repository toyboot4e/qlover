use std::time::Duration;

use proptest::prelude::*;
use test_strategy::proptest;

use super::{Permission, PermissionWatch, group_name};

fn permissions() -> impl Strategy<Value = Permission> {
    prop_oneof![
        Just(Permission::Accessibility),
        Just(Permission::Uinput),
        Just(Permission::InputDevices),
        any::<(u16, u16)>().prop_map(|(vendor, product)| Permission::Hidraw { vendor, product }),
        ("/dev/tty[A-Z]{3}[0-9]", "[a-z]{1,8}")
            .prop_map(|(port, group)| Permission::SerialPort { port, group }),
    ]
}

#[proptest]
fn every_permission_has_one_way_to_grant_it(#[strategy(permissions())] permission: Permission) {
    prop_assert_ne!(permission.has_settings(), permission.command().is_some());
    // A command follows the advice.
    prop_assert_eq!(
        permission.advice().ends_with(':'),
        permission.command().is_some()
    );
}

/// Checks that the documentation has the section that a permission links to, and the udev rule.
#[proptest]
fn every_permission_is_documented(#[strategy(permissions())] permission: Permission) {
    let docs = include_str!("../../../docs/trouble_shooting.md");
    let guide = permission.guide();
    let (_, section) = guide.split_once('#').unwrap();
    let anchor = |line: &str| {
        let title = line.strip_prefix("### ")?;
        Some(title.to_lowercase().replace(' ', "-"))
    };
    prop_assert!(docs.lines().filter_map(anchor).any(|a| a == section));
    if permission == Permission::Uinput {
        let command = permission.command().unwrap();
        prop_assert!(docs.contains(command.split('\'').nth(1).unwrap()));
    }
}

#[proptest]
fn a_rule_is_quoted_and_names_the_device(vendor: u16, product: u16) {
    let command = Permission::Hidraw { vendor, product }.command().unwrap();
    let parts = command.split('\'').collect::<Vec<_>>();
    prop_assert_eq!(parts.len(), 3);
    let vendor = format!("ATTRS{{idVendor}}==\"{vendor:04x}\"");
    let product = format!("ATTRS{{idProduct}}==\"{product:04x}\"");
    prop_assert!(parts[1].contains(&vendor) && parts[1].contains(&product));
    prop_assert!(parts[2].contains("/etc/udev/rules.d/70-"));
}

#[proptest]
fn groups_are_found_by_their_id(
    #[strategy(prop::collection::btree_map(0..100u32, "[a-z]{1,8}", 0..8))]
    groups: std::collections::BTreeMap<u32, String>,
    #[strategy(0..100u32)] gid: u32,
) {
    let lines = groups
        .iter()
        .map(|(id, name)| format!("{name}:x:{id}:me\n"));
    let text = lines.collect::<String>();
    prop_assert_eq!(group_name(&text, gid), groups.get(&gid).map(String::as_str));
}

#[test]
fn a_watch_tells_changes_once() {
    let mut watch = PermissionWatch {
        check: || Some(Permission::Uinput),
        interval: Duration::ZERO,
        ..PermissionWatch::default()
    };
    assert_eq!(watch.missing(), None);
    assert_eq!((watch.poll(), watch.poll()), (true, false));
    assert_eq!(watch.missing(), Some(&Permission::Uinput));
    watch.check = || None;
    watch.interval = Duration::from_secs(3600);
    assert!(!watch.poll(), "it is not time to check again");
    watch.interval = Duration::ZERO;
    assert_eq!((watch.poll(), watch.poll()), (true, false));
    assert_eq!(watch.missing(), None);
}

#[cfg(target_os = "linux")]
#[test]
fn a_missing_file_is_not_denied() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!super::is_denied(dir.path().join("none"), true, true));
    let file = tempfile::NamedTempFile::new().unwrap();
    assert!(!super::is_denied(file.path(), true, true));
}
