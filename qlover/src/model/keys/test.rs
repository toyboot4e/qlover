use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
};

use proptest::{prelude::*, sample::Index};
use test_strategy::proptest;

use crate::model::{
    dictionary::PLOVER_ENGLISH_DIGITS,
    keys::{self, KeySide, LetterWithSide, StenoKeyboardLayout, Stroke},
};

fn english_system_keys() -> Vec<LetterWithSide> {
    let s = r##"
        #
        S- T- K- P- W- H- R-
        A- O-
        *
        -E -U
        -F -R -P -B -L -G -T -S -D -Z
"##;

    keys::parse_keys(s).unwrap()
}

fn english_system() -> StenoKeyboardLayout {
    StenoKeyboardLayout::new(&english_system_keys(), Some(8..13)).unwrap()
}

#[test]
fn test_minimal() {
    let system = english_system();

    assert_eq!(
        system.right_keys_index,
        english_system_keys()
            .iter()
            .position(|l| *l
                == LetterWithSide {
                    letter: 'E',
                    side: KeySide::Right
                })
            .unwrap(),
    );

    assert_eq!(
        system.implicit_hyphen_mask,
        (8..13).into_iter().fold(0usize, |acc, i| acc | (1 << i))
    );
}

/// Outputs of `plover_stroke` for the English keys without numbers: notation, canonical notation
/// and mask.
const PLOVER_STROKE_CASES: &[(&str, Option<(&str, usize)>)] = &[
    ("KAT", Some(("KAT", 524552))),
    ("R-R", Some(("R-R", 16512))),
    ("RR", Some(("R-R", 16512))),
    ("#S", Some(("#S", 3))),
    ("#", Some(("#", 1))),
    ("*", Some(("*", 1024))),
    ("-Z", Some(("-Z", 4194304))),
    ("A*E", Some(("A*E", 3328))),
    (
        "STKPWHRAO*EUFRPBLGTSDZ",
        Some(("STKPWHRAO*EUFRPBLGTSDZ", 8388606)),
    ),
    ("#-T", Some(("#-T", 524289))),
    ("H-F", Some(("H-F", 8256))),
    ("SKWRAOEPBLG", Some(("SKWRAOEPBLG", 494506))),
    ("TKPWHR", Some(("TKPWHR", 252))),
    ("-FRPB", Some(("-FRPB", 122880))),
    ("E", Some(("E", 2048))),
    ("EU", Some(("EU", 6144))),
    ("AE", Some(("AE", 2304))),
    ("*E", Some(("*E", 3072))),
    ("S*", Some(("S*", 1026))),
    ("-S-T", None),
    ("SS", Some(("S-S", 1048578))),
    ("KR-PB", Some(("KR-PB", 98440))),
    ("PH-PB", Some(("PH-PB", 98384))),
];

#[test]
fn test_matches_plover_stroke() {
    let system = english_system();
    for &(notation, expected) in PLOVER_STROKE_CASES {
        let parsed = system.parse_stroke(notation);
        let actual = parsed.map(|s| (system.canoncial_from_stroke(s), s.mask));
        assert_eq!(
            actual,
            expected.map(|(s, mask)| (s.to_string(), mask)),
            "{notation}"
        );
    }
}

/// Any non-empty stroke of the English keys.
fn english_stroke() -> impl Strategy<Value = Stroke> {
    (1usize..1 << 23).prop_map(Stroke::new)
}

/// Renders a [`Stroke`] with digits as `plover_stroke` does, which qlover never does itself.
fn plover_digit_notation(system: &StenoKeyboardLayout, stroke: Stroke) -> String {
    let mask = stroke.mask & !1;
    let mut needs_hyphen = mask & system.implicit_hyphen_mask == 0;
    let mut s = String::new();
    for (i, &key) in system.keys.iter().enumerate() {
        if mask & (1 << i) == 0 {
            continue;
        }
        if needs_hyphen && i >= system.right_keys_index {
            s.push('-');
            needs_hyphen = false;
        }
        s.push(PLOVER_ENGLISH_DIGITS.digit_of(key).unwrap_or(key.letter));
    }
    s
}

#[proptest]
fn canonical_notation_parses_back(#[strategy(english_stroke())] stroke: Stroke) {
    let system = english_system();
    let notation = system.canoncial_from_stroke(stroke);
    prop_assert_eq!(system.parse_stroke(&notation), Some(stroke));
    prop_assert_eq!(
        system.parse_stroke_with_digits(&notation, Some(&PLOVER_ENGLISH_DIGITS)),
        Some(stroke)
    );
}

#[proptest]
fn keys_convert_back_to_the_stroke(#[strategy(english_stroke())] stroke: Stroke) {
    let system = english_system();
    let keys = system.stroke_to_keys(stroke).collect::<Vec<_>>();
    prop_assert_eq!(system.stroke_from_keys(&keys), Some(stroke));
}

#[proptest]
fn digit_notation_reads_as_the_number_key(#[strategy(english_stroke())] stroke: Stroke) {
    let system = english_system();
    let digit_mask = system
        .keys
        .iter()
        .enumerate()
        .filter(|(_, k)| PLOVER_ENGLISH_DIGITS.digit_of(**k).is_some())
        .fold(0, |mask, (i, _)| mask | 1 << i);
    prop_assume!(stroke.mask & digit_mask != 0);
    let with_number_key = Stroke::new(stroke.mask | 1);
    let notation = plover_digit_notation(&system, with_number_key);
    prop_assert_eq!(
        system.parse_stroke_with_digits(&notation, Some(&PLOVER_ENGLISH_DIGITS)),
        Some(with_number_key),
        "{}",
        notation
    );
}

/// `plover_stroke` answering queries in `testdata/plover_stroke_oracle.py`, for differential tests.
struct PloverStroke {
    /// The script, which exits when its stdin closes.
    _child: Child,
    /// Queries to the script, one per line.
    stdin: ChildStdin,
    /// Answers of the script, one per line.
    stdout: BufReader<ChildStdout>,
}

impl PloverStroke {
    /// Runs the script with the Python of `PLOVER_STROKE_PYTHON`, which the Nix dev shell sets.
    fn spawn() -> Option<Self> {
        let Some(python) = std::env::var_os("PLOVER_STROKE_PYTHON") else {
            eprintln!(
                "PLOVER_STROKE_PYTHON is unset: skipping the plover_stroke differential tests"
            );
            return None;
        };
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plover_stroke_oracle.py");
        let mut child = Command::new(python)
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("PLOVER_STROKE_PYTHON should run");
        Some(Self {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            _child: child,
        })
    }

    /// Returns the mask and canonical notation that the script answers, or `None` for an error.
    fn query(&mut self, kind: &str, arg: &str) -> Option<(String, usize)> {
        writeln!(self.stdin, "{kind} {arg}").unwrap();
        let mut line = String::new();
        assert_ne!(
            self.stdout.read_line(&mut line).unwrap(),
            0,
            "the script exited"
        );
        let line = line.trim_end_matches('\n');
        if line == "error" {
            return None;
        }
        let (mask, notation) = line.split_once(' ').unwrap();
        Some((notation.to_string(), mask.parse().unwrap()))
    }
}

/// The one [`PloverStroke`] of the test process, or `None` without Python.
static PLOVER_STROKE: LazyLock<Option<Mutex<PloverStroke>>> =
    LazyLock::new(|| PloverStroke::spawn().map(Mutex::new));

/// Asks [`PLOVER_STROKE`], or returns `None` without Python.
fn plover_stroke(kind: &str, arg: &str) -> Option<Option<(String, usize)>> {
    let oracle = PLOVER_STROKE.as_ref()?;
    Some(oracle.lock().unwrap().query(kind, arg))
}

/// Notations to parse: random text over the key letters, digits and hyphens, and notations of
/// strokes, with or without digits, with a hyphen put in at random.
fn english_notation() -> impl Strategy<Value = String> {
    let rendered = (english_stroke(), any::<bool>(), any::<Option<Index>>()).prop_map(
        |(stroke, digits, hyphen)| {
            let system = english_system();
            let mut notation = if digits {
                plover_digit_notation(&system, stroke)
            } else {
                system.canoncial_from_stroke(stroke)
            };
            if let Some(i) = hyphen {
                notation.insert(i.index(notation.len() + 1), '-');
            }
            notation
        },
    );
    prop_oneof!["[#STKPWHRAO*EUFLGDZ0-9-]{0,8}", rendered]
}

#[proptest]
fn canonical_notation_matches_plover_stroke(#[strategy(english_stroke())] stroke: Stroke) {
    let system = english_system();
    let Some(expected) = plover_stroke("int", &stroke.mask.to_string()) else {
        return Ok(());
    };
    prop_assert_eq!(
        Some((system.canoncial_from_stroke(stroke), stroke.mask)),
        expected
    );
}

#[proptest]
fn parse_stroke_matches_plover_stroke(#[strategy(english_notation())] notation: String) {
    let system = english_system();
    let Some(expected) = plover_stroke("steno", &notation) else {
        return Ok(());
    };
    let actual = system
        .parse_stroke(&notation)
        .map(|s| (system.canoncial_from_stroke(s), s.mask));
    prop_assert_eq!(actual, expected, "{}", notation);
}

#[proptest]
fn parse_stroke_with_digits_matches_plover_stroke(
    #[strategy(english_notation())] notation: String,
) {
    let system = english_system();
    let Some(expected) = plover_stroke("digits", &notation) else {
        return Ok(());
    };
    let actual = system
        .parse_stroke_with_digits(&notation, Some(&PLOVER_ENGLISH_DIGITS))
        .map(|s| (system.canoncial_from_stroke(s), s.mask));
    prop_assert_eq!(actual, expected, "{}", notation);
}
