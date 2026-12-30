use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
};

use proptest::{prelude::*, sample::Index};
use test_strategy::proptest;

use crate::{
    dictionary::PLOVER_ENGLISH_DIGITS,
    keys::{self, KeySide, LetterWithSide, StenoKeyboardLayout, StenoKeyboardLayoutError, Stroke},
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

    assert_eq!(system.implicit_hyphen_keys, (8..13).collect::<Stroke>());
}

/// Any non-empty stroke of the English keys.
fn english_stroke() -> impl Strategy<Value = Stroke> {
    (1u64..1 << 23).prop_map(Stroke::from_bits)
}

#[proptest]
fn a_stroke_is_a_set_of_keys(
    #[strategy(prop::collection::btree_set(0..64usize, 0..10))] a: BTreeSet<usize>,
    #[strategy(prop::collection::btree_set(0..64usize, 0..10))] b: BTreeSet<usize>,
) {
    let [x, y] = [&a, &b].map(|keys| keys.iter().copied().collect::<Stroke>());
    prop_assert!(x.keys().eq(a.iter().copied()));
    prop_assert!((0..64).all(|key| x.has(key) == a.contains(&key)));
    prop_assert!((x & y).keys().eq(a.intersection(&b).copied()));
    prop_assert!((x | y).keys().eq(a.union(&b).copied()));
    prop_assert!((x ^ y).keys().eq(a.symmetric_difference(&b).copied()));
    prop_assert!(x.without(y).keys().eq(a.difference(&b).copied()));
    prop_assert_eq!(x.contains(y), a.is_superset(&b));
}

/// Any [`KeySide`].
fn key_side() -> impl Strategy<Value = KeySide> {
    prop_oneof![
        Just(KeySide::None),
        Just(KeySide::Left),
        Just(KeySide::Right)
    ]
}

#[proptest]
fn letter_with_side_parses_its_display(
    #[strategy(any::<char>().prop_filter("a hyphen", |&c| c != '-'))] letter: char,
    #[strategy(key_side())] side: KeySide,
) {
    let key = LetterWithSide { letter, side };
    prop_assert_eq!(LetterWithSide::parse(&key.to_string()), Some(key));
}

#[proptest]
fn letter_with_side_parses_only_its_display(#[strategy("[-A-Z*#é😀]{0,4}")] s: String) {
    if let Some(key) = LetterWithSide::parse(&s) {
        prop_assert_eq!(key.to_string(), s);
    }
}

/// Any key with one of a few letters, so that letters repeat.
fn key_of_few_letters() -> impl Strategy<Value = LetterWithSide> {
    (prop::char::range('A', 'H'), key_side())
        .prop_map(|(letter, side)| LetterWithSide { letter, side })
}

#[proptest]
fn a_layout_is_rejected_only_for_its_documented_reasons(
    #[strategy(prop::collection::vec(key_of_few_letters(), 0..8))] keys: Vec<LetterWithSide>,
    #[strategy(0..10usize)] start: usize,
    #[strategy(0..4usize)] len: usize,
) {
    let implicit = start..start + len;
    let left_after_right = keys.iter().enumerate().any(|(i, k)| {
        k.side == KeySide::Left && keys[..i].iter().any(|k| k.side == KeySide::Right)
    });
    let out_of_range = implicit.end > keys.len();
    let repeated = keys.iter().enumerate().any(|(i, k)| {
        implicit.contains(&i) && keys.iter().filter(|other| other.letter == k.letter).count() > 1
    });
    match StenoKeyboardLayout::new(&keys, Some(implicit)) {
        Ok(layout) => {
            prop_assert!(!left_after_right && !out_of_range && !repeated);
            prop_assert_eq!(&*layout.keys, &*keys);
        }
        Err(StenoKeyboardLayoutError::FoundLeftSideKeyInRightSide(letter)) => {
            let side = KeySide::Left;
            let named = keys.contains(&LetterWithSide { letter, side });
            prop_assert!(left_after_right && named);
        }
        Err(StenoKeyboardLayoutError::OutOfRangeImplicitHyphenKeyRange) => {
            prop_assert!(!left_after_right && out_of_range);
        }
        Err(StenoKeyboardLayoutError::NotAllImplicitHyphenKeysUnique) => {
            prop_assert!(!left_after_right && !out_of_range && repeated);
        }
    }
}

#[proptest]
fn a_stroke_has_the_keys_it_is_made_from(
    #[strategy(prop::collection::vec(any::<Index>(), 0..10))] picks: Vec<Index>,
    #[strategy(key_of_few_letters())] other: LetterWithSide,
) {
    let system = english_system();
    let mut keys = picks
        .iter()
        .map(|i| *i.get(&system.keys))
        .collect::<Vec<_>>();
    let stroke = system.stroke_from_keys(&keys).unwrap();
    let expected = (system.keys.iter().copied()).filter(|k| keys.contains(k));
    prop_assert!(system.stroke_to_keys(stroke).eq(expected));
    keys.push(other);
    prop_assert_eq!(
        system.stroke_from_keys(&keys).is_some(),
        system.keys.contains(&other)
    );
}

/// Any stroke of the English keys, often the empty one.
fn english_stroke_or_empty() -> impl Strategy<Value = Stroke> {
    prop_oneof![Just(Stroke::EMPTY), english_stroke()]
}

#[proptest]
fn stroke_is_empty_without_keys(#[strategy(english_stroke_or_empty())] stroke: Stroke) {
    let system = english_system();
    prop_assert_eq!(
        stroke.is_empty(),
        system.stroke_to_keys(stroke).next().is_none()
    );
}

#[proptest]
fn stroke_from_bits_accepts_only_bits_of_keys(
    #[strategy((any::<u64>(), 0..u64::BITS).prop_map(|(bits, shift)| bits >> shift))] bits: u64,
) {
    let system = english_system();
    let key_bits = (0..system.keys.len())
        .filter(|i| bits & (1 << i) != 0)
        .count();
    let stroke = system.stroke_from_bits(bits);
    prop_assert_eq!(stroke.is_some(), key_bits == bits.count_ones() as usize);
    if let Some(stroke) = stroke {
        prop_assert_eq!(stroke.bits(), bits);
    }
}

/// Renders a [`Stroke`] with digits as `plover_stroke` does, which qlover never does itself.
fn plover_digit_notation(system: &StenoKeyboardLayout, stroke: Stroke) -> String {
    let stroke = stroke.without(Stroke::from_bits(1));
    let mut needs_hyphen = (stroke & system.implicit_hyphen_keys).is_empty();
    let mut s = String::new();
    for (i, &key) in system.keys.iter().enumerate() {
        if !stroke.has(i) {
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
    let digit_keys = system
        .keys
        .iter()
        .enumerate()
        .filter(|(_, k)| PLOVER_ENGLISH_DIGITS.digit_of(**k).is_some())
        .map(|(i, _)| i)
        .collect::<Stroke>();
    prop_assume!(!(stroke & digit_keys).is_empty());
    let with_number_key = stroke | Stroke::from_bits(1);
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
        let script = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../qlover/testdata/plover_stroke_oracle.py");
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
    fn query(&mut self, kind: &str, arg: &str) -> Option<(String, u64)> {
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
fn plover_stroke(kind: &str, arg: &str) -> Option<Option<(String, u64)>> {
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
    let Some(expected) = plover_stroke("int", &stroke.bits().to_string()) else {
        return Ok(());
    };
    prop_assert_eq!(
        Some((system.canoncial_from_stroke(stroke), stroke.bits())),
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
        .map(|s| (system.canoncial_from_stroke(s), s.bits()));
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
        .map(|s| (system.canoncial_from_stroke(s), s.bits()));
    prop_assert_eq!(actual, expected, "{}", notation);
}

#[test]
fn paper_tape_puts_keys_in_their_columns() {
    let layout = english_system();
    assert_eq!(layout.paper_tape_header(), "#STKPWHRAO*EUFRPBLGTSDZ");
    let stroke = layout.parse_stroke("KAT").unwrap();
    assert_eq!(layout.paper_tape(stroke), "   K    A          T   ");
}

#[proptest]
fn paper_tape_lines_up_with_the_header(#[strategy(0..1u64 << 23)] bits: u64) {
    let layout = english_system();
    let stroke = Stroke::from_bits(bits);
    let header = layout.paper_tape_header().chars().collect::<Vec<_>>();
    let line = layout.paper_tape(stroke).chars().collect::<Vec<_>>();
    prop_assert_eq!(line.len(), header.len());
    for (i, (&c, &h)) in line.iter().zip(&header).enumerate() {
        prop_assert_eq!(c != ' ', bits & (1 << i) != 0);
        prop_assert!(c == ' ' || c == h);
    }
}
