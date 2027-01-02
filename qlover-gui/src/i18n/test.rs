use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use fluent_syntax::{ast, parser};

use super::*;

/// Returns the variables that a pattern of Fluent takes.
fn variables(pattern: &str) -> BTreeSet<String> {
    let names = pattern.split('$').skip(1);
    names
        .map(|rest| {
            let is_name = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
            rest.chars().take_while(|c| is_name(*c)).collect()
        })
        .collect()
}

/// Returns the messages of a [`Language`] by their IDs, each with its variables.
fn messages(language: Language) -> BTreeMap<String, BTreeSet<String>> {
    let path = format!("{}/{DOMAIN}.ftl", language.name());
    let file = Messages::get(&path).unwrap_or_else(|| panic!("no {path}"));
    let text = std::str::from_utf8(&file.data).unwrap();
    let parsed = parser::parse(text).unwrap_or_else(|(_, errors)| panic!("{path}: {errors:?}"));
    let mut found = BTreeMap::new();
    for entry in parsed.body {
        let ast::Entry::Message(message) = entry else {
            continue;
        };
        let id = message.id.name;
        assert!(message.value.is_some(), "{path}: {id} is empty");
        let (_, rest) = text.split_once(&format!("\n{id} =")).unwrap();
        // The next message or comment starts a line.
        let end = rest
            .match_indices('\n')
            .find(|(i, _)| !rest[i + 1..].starts_with(' '));
        let pattern = &rest[..end.map_or(rest.len(), |(i, _)| i)];
        let old = found.insert(id.to_owned(), variables(pattern));
        assert!(old.is_none(), "{path} has {id} twice");
    }
    found
}

/// Returns the code of a folder, without the tests.
fn code(dir: &Path) -> String {
    let mut code = String::new();
    for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
        let path = entry.path();
        if path.file_stem().is_some_and(|name| name == "test") {
            continue;
        }
        if path.is_dir() {
            code += &self::code(&path);
        } else {
            code += &fs::read_to_string(&path).unwrap();
        }
    }
    code
}

#[test]
fn every_language_has_the_messages_of_english() {
    let english = messages(Language::English);
    for language in Language::ALL {
        assert_eq!(messages(language), english, "{language:?}");
    }
}

#[test]
fn every_message_is_used() {
    let code = code(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    let unused = messages(Language::English)
        .into_keys()
        .filter(|id| !code.contains(&format!("\"{id}\"")))
        .collect::<Vec<_>>();
    assert!(unused.is_empty(), "{unused:?}");
}

#[test]
fn a_message_shows_in_the_language_with_its_arguments_alone() {
    let message = || fl!("profile-clone-hint", name = "a");
    assert_eq!(message(), "Add a copy of a");
    show(Language::Japanese);
    assert_eq!(message(), "aのコピーを追加します");
    show(Language::English);
    assert_eq!(message(), "Add a copy of a");
}

#[test]
fn a_number_picks_the_plural() {
    let counts = [0, 1, 2, 1234].map(|count| fl!("strokes-count", count = count));
    assert_eq!(
        counts,
        ["0 strokes", "1 stroke", "2 strokes", "1234 strokes"]
    );
}
