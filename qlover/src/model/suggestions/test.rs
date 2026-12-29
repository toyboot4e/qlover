use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
};

use proptest::prelude::*;
use rustc_hash::FxHashMap;
use serde_json::json;
use test_strategy::proptest;

use crate::model::{
    dictionary::{Dictionaries, Outline, Output, StenoDictionary},
    suggestions::{Suggestion, find},
};

/// Outlines of the random dictionaries.
const OUTLINES: &[&str] = &["KAT", "KA/-T", "TKOG", "A/PH", "KAT/-S", "S"];

/// Texts of the random dictionaries, as forms of a few words.
const TEXTS: &[&str] = &[
    "cat",
    "Cat",
    "CAT",
    " cat",
    "{^cat}",
    "{^}cat",
    "{^cat^}",
    "{^}cat{^}",
    "{cat^}",
    "cat{^}",
    "{&cat}",
    "{#cat}",
    "dog",
    "{^dog}",
    "{plover:deleted}",
    "{PLOVER:DELETED}",
];

/// Texts that are looked up.
const QUERIES: &[&str] = &[
    "cat",
    "Cat",
    " cat ",
    "CAT",
    "dog",
    "x",
    " ",
    "{plover:deleted}",
];

/// Creates [`Dictionaries`] from entries, the first taking precedence.
fn dictionaries(maps: &[Vec<(&str, &str)>]) -> Dictionaries {
    let stack = maps
        .iter()
        .map(|entries| {
            let map = entries
                .iter()
                .map(|&(k, v)| {
                    let outline = Outline(k.split('/').map(str::to_owned).collect());
                    (outline, Output::String(v.to_owned()))
                })
                .collect::<FxHashMap<_, _>>();
            StenoDictionary::new(map)
        })
        .collect();
    Dictionaries { stack }
}

#[test]
fn finds_attached_and_other_case_forms() {
    let dicts = dictionaries(&[
        vec![("KAT", "cat"), ("KA/-T", "{^cat}")],
        vec![("KAT", "Cat"), ("S", "Cat")],
    ]);
    let outline = |s: &str| Outline(s.split('/').map(str::to_owned).collect());
    assert_eq!(
        find(&dicts, "Cat"),
        vec![
            Suggestion {
                text: "Cat".to_owned(),
                outlines: vec![outline("S")],
            },
            Suggestion {
                text: "cat".to_owned(),
                outlines: vec![outline("KAT")],
            },
            Suggestion {
                text: "{^cat}".to_owned(),
                outlines: vec![outline("KA/-T")],
            },
        ]
    );
}

/// Plover's suggestions, answering in `testdata/plover_suggestions_oracle.py`.
struct PloverSuggestions {
    /// Queries to the script, one per line.
    stdin: ChildStdin,
    /// Answers of the script, one per line.
    stdout: BufReader<ChildStdout>,
    /// The script, kept so that it lives as long as the pipes.
    _child: Child,
}

/// The one [`PloverSuggestions`] of the test process, or `None` without Python or Plover.
static PLOVER_SUGGESTIONS: LazyLock<Option<Mutex<PloverSuggestions>>> = LazyLock::new(|| {
    let python = std::env::var_os("PLOVER_STROKE_PYTHON")?;
    std::env::var_os("PLOVER_SRC")?;
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plover_suggestions_oracle.py");
    let mut child = Command::new(python)
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("PLOVER_STROKE_PYTHON should run");
    Some(Mutex::new(PloverSuggestions {
        stdin: child.stdin.take().unwrap(),
        stdout: BufReader::new(child.stdout.take().unwrap()),
        _child: child,
    }))
});

/// Sorts suggestions by text and their outlines by Plover's order with ties in order of
/// characters, since Plover leaves both orders to its sets.
fn normalized(mut suggestions: Vec<(String, Vec<String>)>) -> Vec<(String, Vec<String>)> {
    for (_, outlines) in &mut suggestions {
        outlines.sort_by_key(|o| {
            let strokes = o.split('/').collect::<Vec<_>>();
            let keys = strokes.iter().map(|s| s.chars().count()).sum::<usize>();
            (strokes.len(), keys, o.clone())
        });
    }
    suggestions.sort();
    suggestions
}

/// Answer of `testdata/plover_suggestions_oracle.py`.
#[derive(serde::Deserialize)]
struct PloverAnswer {
    /// Suggestions in Plover's order.
    suggestions: Vec<(String, Vec<String>)>,
    /// Translation of each of [`OUTLINES`].
    lookups: Vec<Option<String>>,
}

#[proptest]
fn looks_up_and_suggests_as_plover(
    #[strategy(prop::collection::vec(
        prop::collection::vec(
            (prop::sample::select(OUTLINES), prop::sample::select(TEXTS)),
            0..=6,
        ),
        1..=3,
    ))]
    maps: Vec<Vec<(&'static str, &'static str)>>,
    #[strategy(prop::sample::select(QUERIES))] query: &'static str,
    #[strategy(prop::collection::vec(prop::bool::weighted(0.75), 3))] enabled: Vec<bool>,
) {
    let Some(oracle) = PLOVER_SUGGESTIONS.as_ref() else {
        return Ok(());
    };
    let enabled = &enabled[..maps.len()];
    // Of entries with the same outline, the last wins in both.
    let json_dicts = maps
        .iter()
        .map(|entries| {
            entries
                .iter()
                .map(|&(k, v)| (k.to_owned(), json!(v)))
                .collect::<serde_json::Map<_, _>>()
        })
        .collect::<Vec<_>>();
    let mut oracle = oracle.lock().unwrap();
    let line = json!({
        "dicts": json_dicts,
        "enabled": enabled,
        "text": query,
        "outlines": OUTLINES,
    });
    writeln!(oracle.stdin, "{line}").unwrap();
    let mut answer = String::new();
    oracle.stdout.read_line(&mut answer).unwrap();
    let expected: PloverAnswer = serde_json::from_str(&answer).unwrap();

    let mut dicts = dictionaries(&maps);
    for (dict, &enabled) in dicts.stack.iter_mut().zip(enabled) {
        dict.enabled = enabled;
    }
    let lookups = OUTLINES
        .iter()
        .map(|o| {
            let outline = Outline(o.split('/').map(str::to_owned).collect());
            dicts
                .get(&outline)
                .as_deref()
                .map(|Output::String(text)| text.clone())
        })
        .collect::<Vec<_>>();
    prop_assert_eq!(lookups, expected.lookups);

    let found = find(&dicts, query)
        .into_iter()
        .map(|s| {
            let outlines = s.outlines.iter().map(|o| o.0.join("/")).collect::<Vec<_>>();
            (s.text, outlines)
        })
        .collect::<Vec<_>>();
    for (text, outlines) in &found {
        let sorted = normalized(vec![(text.clone(), outlines.clone())]);
        prop_assert_eq!(&sorted[0].1, outlines);
    }
    prop_assert_eq!(normalized(found), normalized(expected.suggestions));
}
