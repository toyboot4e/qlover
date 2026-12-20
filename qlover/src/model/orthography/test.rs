use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
};

use proptest::prelude::*;
use rustc_hash::FxHashMap;
use test_strategy::proptest;

use crate::{
    model::{
        orthography::{Orthography, OrthographyError},
        systems::{
            StenoSystem,
            en::{EnglishStenoSystem, SYSTEM_TOML},
        },
    },
    test::PLOVER_ENGLISH,
};

/// Returns the orthography of the builtin English system, without a word list.
fn english() -> Orthography {
    EnglishStenoSystem::new().orthography().as_ref().clone()
}

/// Adds a suffix with the orthography of the builtin English system.
fn add_suffix(word: &str, suffix: &str) -> String {
    english().add_suffix(word, suffix)
}

/// Returns the orthography rules of the builtin English `system.toml`.
fn english_rules() -> Vec<(String, String)> {
    let file: toml::Value = toml::from_str(SYSTEM_TOML).unwrap();
    file["orthography"]["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| {
            let rule = rule.as_array().unwrap();
            (
                rule[0].as_str().unwrap().to_owned(),
                rule[1].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// Examples from the comments of Plover's English orthography rules.
const EXAMPLES: &[(&str, &str, &str)] = &[
    ("artistic", "ly", "artistically"),
    ("humble", "ly", "humbly"),
    ("statute", "ry", "statutory"),
    ("confirm", "tory", "confirmatory"),
    ("supervise", "ary", "supervisory"),
    ("frequent", "cy", "frequency"),
    ("establish", "s", "establishes"),
    ("speech", "s", "speeches"),
    ("cherry", "s", "cherries"),
    ("die", "ing", "dying"),
    ("metallurgy", "ist", "metallurgist"),
    ("beauty", "ful", "beautiful"),
    ("write", "en", "written"),
    ("pretty", "ify", "prettify"),
    ("fantastic", "ical", "fantastical"),
    ("complementary", "ity", "complementarity"),
    ("perform", "tive", "performative"),
    ("token", "ize", "tokenize"),
    ("conditional", "ize", "conditionalize"),
    ("category", "ize", "categorize"),
    ("criminal", "ology", "criminology"),
    ("similar", "ish", "similarish"),
    ("free", "ed", "freed"),
    ("narrate", "ing", "narrating"),
    ("defer", "ed", "deferred"),
    ("walk", "ing", "walking"),
    ("Speech", "s", "Speeches"),
    ("march", "s", "marches"),
    ("search", "s", "searches"),
    ("cat", "s things", "cats things"),
];

#[test]
fn adds_suffixes_like_plover() {
    for &(word, suffix, expected) in EXAMPLES {
        assert_eq!(add_suffix(word, suffix), expected, "{word} + {suffix}");
    }
}

#[proptest]
fn keeps_the_rest_after_a_space(
    #[strategy("[a-z]{1,8}")] word: String,
    #[strategy("[a-z]{1,4}")] suffix: String,
    #[strategy("[a-z ]{0,8}")] rest: String,
) {
    let with_rest = add_suffix(&word, &format!("{suffix} {rest}"));
    assert_eq!(with_rest, format!("{} {rest}", add_suffix(&word, &suffix)));
}

#[test]
fn rules_match_plover_english_stenotype() {
    let Some(plover) = PLOVER_ENGLISH.as_ref() else {
        return;
    };
    let rules = plover["orthography_rules"].as_array().unwrap();
    let ours = english_rules();
    assert_eq!(rules.len(), ours.len());
    let mut rewritten = Vec::new();
    for (rule, (pattern, replacement)) in rules.iter().zip(&ours) {
        let (plover_pattern, plover_replacement) =
            (rule[0].as_str().unwrap(), rule[1].as_str().unwrap());
        let plover_replacement = (1..=9).fold(plover_replacement.to_owned(), |r, n| {
            r.replace(&format!("\\{n}"), &format!("${{{n}}}"))
        });
        assert_eq!(*replacement, plover_replacement, "{plover_pattern}");
        if pattern != plover_pattern {
            rewritten.push(plover_pattern);
        }
    }
    // The `regex` crate has no lookbehind, so the one rule with it is rewritten.
    assert_eq!(rewritten.len(), 1, "{rewritten:?}");
    assert!(rewritten[0].contains("(?<"), "{rewritten:?}");
}

#[test]
fn word_list_picks_the_most_common_candidate() {
    let rules = [
        (r"^(.*)y \^ (s)$".to_owned(), "${1}ie${2}".to_owned()),
        (r"^(.*) \^ (.*)$".to_owned(), "${1}-${2}".to_owned()),
    ];
    let aliases = FxHashMap::from_iter([("able".to_owned(), "ible".to_owned())]);
    let orthography = Orthography::new(&rules, aliases).unwrap();
    assert_eq!(orthography.add_suffix("cherry", "s"), "cherries");
    assert_eq!(orthography.add_suffix("sens", "able"), "sens-able");

    let with_words = orthography
        .with_words("cherrys 1 cherry-s 2 sens-ible 3")
        .unwrap();
    assert!(with_words.has_words());
    assert_eq!(with_words.add_suffix("cherry", "s"), "cherrys");
    assert_eq!(with_words.add_suffix("sens", "able"), "sens-ible");
    assert_eq!(with_words.add_suffix("dog", "s"), "dog-s");
}

#[test]
fn invalid_rules_and_word_lists_are_errors() {
    let bad = [("(".to_owned(), String::new())];
    assert!(matches!(
        Orthography::new(&bad, FxHashMap::default()),
        Err(OrthographyError::Rule { .. })
    ));
    for text in ["word", "word x", "a 1 a 2"] {
        assert!(matches!(
            Orthography::default().with_words(text),
            Err(OrthographyError::WordList(_))
        ));
    }
}

/// Plover's `add_suffix` with its English word list, answering in
/// `testdata/plover_orthography_oracle.py`.
struct PloverOrthography {
    /// Queries to the script, one per line.
    stdin: ChildStdin,
    /// Answers of the script, one per line.
    stdout: BufReader<ChildStdout>,
    /// The script, kept so that it lives as long as the pipes.
    _child: Child,
}

/// The one [`PloverOrthography`] of the test process with Plover's word list, or `None` without
/// Python or the Plover sources.
static PLOVER_ORTHOGRAPHY: LazyLock<Option<(Mutex<PloverOrthography>, PathBuf)>> =
    LazyLock::new(|| {
        let python = std::env::var_os("PLOVER_STROKE_PYTHON")?;
        let src = PathBuf::from(std::env::var_os("PLOVER_SRC")?);
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plover_orthography_oracle.py");
        let mut child = Command::new(python)
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("PLOVER_STROKE_PYTHON should run");
        let oracle = PloverOrthography {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            _child: child,
        };
        Some((
            Mutex::new(oracle),
            src.join("plover/assets/american_english_words.txt"),
        ))
    });

/// Plover's English word list and the English orthography with it.
static WITH_WORDS: LazyLock<Option<(Vec<String>, Orthography)>> = LazyLock::new(|| {
    let (_, path) = PLOVER_ORTHOGRAPHY.as_ref()?;
    let text = std::fs::read_to_string(path).unwrap();
    let words = text
        .split_whitespace()
        .step_by(2)
        .map(str::to_owned)
        .collect();
    Some((words, english().with_words(&text).unwrap()))
});

/// Suffixes of the differential test, with the aliased `able` and `ability`.
const SUFFIXES: &[&str] = &[
    "s", "es", "ed", "ing", "ly", "ry", "ary", "tory", "cy", "ist", "ful", "en", "ify", "ical",
    "ity", "tive", "ize", "ology", "ish", "er", "able", "ability", "y", "ness", "ment", "al",
];

#[proptest(cases = 2000)]
fn word_list_adds_suffixes_like_plover(
    index: prop::sample::Index,
    #[strategy(prop::sample::select(SUFFIXES))] suffix: &'static str,
) {
    let (Some((oracle, _)), Some((words, orthography))) =
        (PLOVER_ORTHOGRAPHY.as_ref(), WITH_WORDS.as_ref())
    else {
        return Ok(());
    };
    let word = index.get(words);
    let mut oracle = oracle.lock().unwrap();
    writeln!(oracle.stdin, "{word}\t{suffix}").unwrap();
    let mut expected = String::new();
    oracle.stdout.read_line(&mut expected).unwrap();
    prop_assert_eq!(
        orthography.add_suffix(word, suffix),
        expected.trim_end_matches('\n')
    );
}
