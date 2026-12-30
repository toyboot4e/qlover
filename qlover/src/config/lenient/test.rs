use std::collections::BTreeSet;

use proptest::prelude::*;
use test_strategy::proptest;

use super::super::ConfigFile;
use super::read;

/// Valid lines of a configuration file, with every kind of table and list.
const VALID: [&str; 14] = [
    "default_profile = \"b\"",
    "[app]",
    "keep_running = true",
    "[profiles.b]",
    "chord_mode = \"all-keys-up\"",
    "dictionaries = [\"a.json\", { path = \"b.json\", enabled = false }]",
    "undo_levels = 7",
    "[profiles.a]",
    "serial_ports = [\"x\", \"y\"]",
    "[[profiles.c.dictionaries]]",
    "path = \"c.json\"",
    "[keymap.english.keyboard]",
    "S- = [\"q\"]",
    "[profiles.d]",
];

/// Returns the lines that the errors of a text are on, from 0.
fn lines_of(text: &str, errors: &[super::Error]) -> Vec<usize> {
    let mut lines = errors
        .iter()
        .map(|e| text[..e.span().unwrap().start].matches('\n').count())
        .collect::<Vec<_>>();
    lines.sort_unstable();
    lines
}

/// Checks that invalid fields anywhere are each reported once at their line, and that everything
/// else reads as without them.
#[proptest]
fn invalid_fields_leave_the_others_as_they_are(
    #[strategy(prop::collection::btree_set(0..=VALID.len(), 0..6))] places: BTreeSet<usize>,
    #[strategy(prop::sample::select(vec!["1", "\"\"", "[]", "{ a = 1 }", "[{ b = [2] }]"]))]
    value: &'static str,
) {
    // Any key fits a keymap, whose list goes on without its invalid elements.
    let fits = |place: &usize| (12..=13).contains(place) && value.starts_with('[');
    let is_element = |place: &usize| (10..=11).contains(place);
    let places = places
        .into_iter()
        .filter(|place| !is_element(place) && !fits(place))
        .collect::<Vec<_>>();
    let mut text = String::new();
    let mut bad = Vec::new();
    for i in 0..=VALID.len() {
        if places.contains(&i) {
            bad.push(text.matches('\n').count());
            text += &format!("typo{i} = {value}\n");
        }
        if let Some(line) = VALID.get(i) {
            text += &format!("{line}\n");
        }
    }
    let (file, errors) = read::<ConfigFile>(&text).unwrap();
    let expected = toml::from_str::<ConfigFile>(&VALID.join("\n")).unwrap();
    prop_assert_eq!(format!("{file:?}"), format!("{expected:?}"));
    prop_assert_eq!(lines_of(&text, &errors), bad);
}

/// Checks that invalid elements of a list leave the others in their order, and that an unknown
/// field of an element leaves its other fields.
#[proptest]
fn invalid_elements_leave_the_others_as_they_are(
    #[strategy(prop::collection::vec(0..4_usize, 0..8))] kinds: Vec<usize>,
) {
    let text = |write: &dyn Fn(usize, usize) -> Option<String>| {
        let elements = kinds.iter().enumerate();
        let elements = elements.filter_map(|(i, &kind)| write(i, kind));
        let list = elements.collect::<Vec<_>>().join(",\n");
        format!("[profiles.a]\ndictionaries = [\n{list}\n]\n")
    };
    let all = text(&|i, kind| {
        Some(match kind {
            0 => format!("\"{i}.json\""),
            1 => format!("{{ path = \"{i}.json\", on = true }}"),
            2 => "7".to_owned(),
            _ => "{ enabled = true }".to_owned(),
        })
    });
    let valid = text(&|i, kind| (kind < 2).then(|| format!("\"{i}.json\"")));
    let expected = toml::from_str::<ConfigFile>(&valid).unwrap();
    let (file, errors) = read::<ConfigFile>(&all).unwrap();
    prop_assert_eq!(format!("{file:?}"), format!("{expected:?}"));
    let bad = kinds.iter().enumerate().filter(|(_, kind)| **kind > 0);
    let bad = bad.map(|(i, _)| i + 2).collect::<Vec<_>>();
    prop_assert_eq!(lines_of(&all, &errors), bad);
}

/// Checks that any text reads or is not TOML, and that a valid one has no errors.
#[proptest]
fn reads_all_toml(
    #[strategy("([a-z_]{1,3}( = |\\.)|[\\[\\]{},\n\"1]|app|profiles|default_profile){0,12}")] text: String,
) {
    match (read::<ConfigFile>(&text), text.parse::<toml::Table>()) {
        (Ok((_, errors)), Ok(_)) => {
            prop_assert_eq!(
                errors.is_empty(),
                toml::from_str::<ConfigFile>(&text).is_ok()
            );
        }
        (Err(_), Err(_)) => {}
        (read, _) => prop_assert!(false, "{:?}", read.map(|r| r.1)),
    }
}
