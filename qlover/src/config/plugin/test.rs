use std::path::PathBuf;

use proptest::prelude::*;
use test_strategy::proptest;

use super::{PluginError, PluginFile, leaves, origin_of, page_of};
use crate::config::{ConfigError, PluginsDir};

/// Checks that a path leaves its folder when any start of it has more `..` than names.
#[proptest]
fn a_path_leaves_its_folder_by_going_up_past_it(
    #[strategy(prop::collection::vec(prop::sample::select(vec!["a", ".", ".."]), 0..8))] parts: Vec<
        &'static str,
    >,
) {
    let count = |parts: &[&str], part| parts.iter().filter(|p| **p == part).count();
    let expected = (0..=parts.len()).any(|n| count(&parts[..n], "..") > count(&parts[..n], "a"));
    prop_assert_eq!(leaves(&parts.iter().collect::<PathBuf>()), expected);
}

#[test]
fn an_absolute_path_leaves_its_folder() {
    assert!(leaves(&std::env::temp_dir()));
}

#[test]
fn invalid_plugins_are_errors() {
    for text in ["more = 1\n", "systems = []\n"] {
        assert!(matches!(
            PluginFile::from_toml(text),
            Err(PluginError::Parse(_))
        ));
    }
    let outside = PluginFile::from_toml("[systems]\na = \"b/../../a.toml\"\n");
    assert!(matches!(outside, Err(PluginError::Outside(_))));
}

#[test]
fn plugins_have_actions_of_keys_but_run_no_programs() {
    let keys = "[actions]\nime_on = { linux = \"Hangul\", macos = \"Hiragana\" }\n";
    let file = PluginFile::from_toml(keys).unwrap();
    assert_eq!(file.actions.keys().collect::<Vec<_>>(), ["ime_on"]);
    for run in [
        "[actions]\nlock = { run = [\"loginctl\", \"lock-session\"] }\n",
        "[actions]\nlock = { run = { linux = [\"loginctl\"] } }\n",
    ] {
        let read = PluginFile::from_toml(run);
        assert!(
            matches!(read, Err(PluginError::Run(name)) if name == "lock"),
            "{run}"
        );
    }
    let bad = PluginFile::from_toml("[actions]\nime_on = { macos = \"nokey\" }\n");
    assert!(matches!(bad, Err(PluginError::Keys { action, .. }) if action == "ime_on"));
}

#[test]
fn what_cannot_be_read_does_not_hide_the_other_plugins() {
    let dir = tempfile::tempdir().unwrap();
    let plugins = dir.path().join("plugins");
    for (name, text) in [("good", ""), ("broken", "format")] {
        std::fs::create_dir_all(plugins.join(name)).unwrap();
        std::fs::write(plugins.join(name).join("plugin.toml"), text).unwrap();
    }
    let file = dir.path().join("file");
    std::fs::write(&file, "").unwrap();
    let dirs = [file.clone(), dir.path().join("missing"), plugins].map(PluginsDir::User);
    let (found, errors) = super::read_plugins(&dirs);
    assert_eq!(found.iter().map(|p| p.name()).collect::<Vec<_>>(), ["good"]);
    let [ConfigError::Read { path, .. }, ConfigError::Plugin { .. }] = &errors[..] else {
        panic!("{errors:?}");
    };
    assert_eq!(*path, file);
}

/// Checks that a source needs a safe name without another meaning, and a full hash.
#[proptest]
fn a_source_has_a_name_and_a_full_commit_hash(
    #[strategy(prop::sample::select(vec!["a-b_1.c", "builtin", "system", "..", "a/b", "-a", "a:b", ""]))]
    name: &'static str,
    #[strategy(prop::sample::select(vec![0usize, 7, 39, 40, 41, 64]))] length: usize,
    is_hex: bool,
) {
    let rev = if is_hex { "a" } else { "g" }.repeat(length);
    let text = format!("[sources.{name:?}]\ngit = \"url\"\nrev = {rev:?}\n");
    let read = PluginFile::from_toml(&text);
    if name != "a-b_1.c" {
        prop_assert!(matches!(read, Err(PluginError::SourceName(_))));
    } else if is_hex && [40, 64].contains(&length) {
        prop_assert_eq!(&read.unwrap().sources[name].rev, &rev);
    } else {
        prop_assert!(matches!(read, Err(PluginError::Rev(_))));
    }
}

/// Checks that every way to clone a repository leads to its page, without what logs in.
#[proptest]
fn the_page_of_a_plugin_is_that_of_its_repository(
    #[strategy("[a-z]{1,8}\\.[a-z]{2,3}")] host: String,
    #[strategy("[a-z]{1,8}/[a-z-]{1,8}[a-z]")] path: String,
    #[strategy(prop::option::of("[a-z]{1,6}(:[a-z0-9]{1,6})?"))] login: Option<String>,
    git: bool,
) {
    let suffix = if git { ".git" } else { "" };
    let at = login.map_or_else(String::new, |login| format!("{login}@"));
    for url in [
        format!("https://{at}{host}/{path}{suffix}"),
        format!("ssh://git@{host}/{path}{suffix}"),
        format!("ssh://git@{host}:2222/{path}{suffix}"),
        format!("git@{host}:{path}{suffix}"),
    ] {
        prop_assert_eq!(
            page_of(&url),
            Some(format!("https://{host}/{path}")),
            "{}",
            url
        );
    }
    for local in [
        format!("/{path}"),
        format!("file:///{path}"),
        format!("C:/{path}"),
    ] {
        prop_assert_eq!(page_of(&local), None, "{}", local);
    }
}

#[test]
fn the_origin_is_read_from_the_git_configuration() {
    let config = "[core]\n\tbare = false\n[remote \"fork\"]\n\turl = a\n[remote \"origin\"]\n\tfetch = +refs\n\turl = b\n[branch \"main\"]\n\turl = c\n";
    assert_eq!(origin_of(config), Some("b"));
    assert_eq!(origin_of(&config.replace("\turl = b\n", "")), None);
    assert_eq!(origin_of(""), None);
}
