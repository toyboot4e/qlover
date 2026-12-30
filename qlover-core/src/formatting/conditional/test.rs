use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
};

use proptest::prelude::*;
use test_strategy::proptest;

use crate::formatting::conditional::split;

#[test]
fn splits_a_pattern_and_two_texts() {
    let cases: &[(&str, Option<[&str; 3]>)] = &[
        ("[AEIOUaeiou]/an/a", Some(["[AEIOUaeiou]", "an", "a"])),
        ("a/b/c/d", Some(["a", "b", "c/d"])),
        (r"x\/y/1\\/2", Some(["x/y", r"1\", "2"])),
        (r"\w/a/b\", Some([r"\w", "a", r"b\"])),
        ("a//c", None),
        ("a/b/", None),
        ("a/b", None),
        ("", None),
    ];
    for &(meta, expected) in cases {
        let expected = expected.map(|parts| parts.map(str::to_owned));
        assert_eq!(split(meta), expected, "{meta}");
    }
}

/// Plover's `meta_if_next_matches`, answering in `testdata/plover_conditional_oracle.py`.
struct PloverConditional {
    /// Queries to the script, one per line.
    stdin: ChildStdin,
    /// Answers of the script, one per line.
    stdout: BufReader<ChildStdout>,
    /// The script, kept so that it lives as long as the pipes.
    _child: Child,
}

/// The one [`PloverConditional`] of the test process, or `None` without Python or Plover.
static PLOVER_CONDITIONAL: LazyLock<Option<Mutex<PloverConditional>>> = LazyLock::new(|| {
    let python = std::env::var_os("PLOVER_STROKE_PYTHON")?;
    std::env::var_os("PLOVER_SRC")?;
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../qlover/testdata/plover_conditional_oracle.py");
    let mut child = Command::new(python)
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("PLOVER_STROKE_PYTHON should run");
    Some(Mutex::new(PloverConditional {
        stdin: child.stdin.take().unwrap(),
        stdout: BufReader::new(child.stdout.take().unwrap()),
        _child: child,
    }))
});

#[proptest(cases = 2000)]
fn splits_like_plover(#[strategy(r"([ab/é]|\\[/\\]){0,12}")] meta: String) {
    let Some(oracle) = PLOVER_CONDITIONAL.as_ref() else {
        return Ok(());
    };
    let mut oracle = oracle.lock().unwrap();
    writeln!(oracle.stdin, "{}", serde_json::to_string(&meta).unwrap()).unwrap();
    let mut line = String::new();
    oracle.stdout.read_line(&mut line).unwrap();
    let expected: Option<[String; 3]> = serde_json::from_str(&line).unwrap();
    prop_assert_eq!(split(&meta), expected);
}
