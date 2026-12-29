use std::path::PathBuf;

use proptest::prelude::*;
use test_strategy::proptest;

use super::{PluginError, PluginFile, leaves};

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

#[proptest]
fn only_the_known_format_is_read(format: u32) {
    let read = PluginFile::from_toml(&format!("format = {format}\n[systems]\na = \"a.toml\"\n"));
    if format == super::FORMAT {
        let expected = [("a".to_owned(), PathBuf::from("a.toml"))];
        prop_assert_eq!(read.unwrap().systems, expected.into());
    } else {
        // Later formats may have other fields.
        let later = PluginFile::from_toml(&format!("format = {format}\nmore = 1\n"));
        for read in [read, later] {
            let is_format = matches!(read, Err(PluginError::Format { found }) if found == format);
            prop_assert!(is_format);
        }
    }
}

#[test]
fn invalid_plugins_are_errors() {
    for text in ["", "format = 1\nmore = 1\n", "format = 1\nsystems = []\n"] {
        assert!(matches!(
            PluginFile::from_toml(text),
            Err(PluginError::Parse(_))
        ));
    }
    let outside = PluginFile::from_toml("format = 1\n[systems]\na = \"b/../../a.toml\"\n");
    assert!(matches!(outside, Err(PluginError::Outside(_))));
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
    let text = format!("format = 1\n[sources.{name:?}]\ngit = \"url\"\nrev = {rev:?}\n");
    let read = PluginFile::from_toml(&text);
    if name != "a-b_1.c" {
        prop_assert!(matches!(read, Err(PluginError::SourceName(_))));
    } else if is_hex && [40, 64].contains(&length) {
        prop_assert_eq!(&read.unwrap().sources[name].rev, &rev);
    } else {
        prop_assert!(matches!(read, Err(PluginError::Rev(_))));
    }
}
