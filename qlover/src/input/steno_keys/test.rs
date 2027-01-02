//! Tests of the keys of every serial machine but Gemini PR, and what compares them with Plover.

use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{LazyLock, Mutex},
};

use serde_json::{Value, json};

use crate::{
    input::{Machine, plover_hid::Bitmask},
    model::{keymap::DeviceKeys, keys::LetterWithSide, systems::test::english},
    test::PLOVER_ENGLISH,
};

/// Plover's machines at serial ports, answering in `testdata/plover_serial_oracle.py`.
struct PloverSerial {
    /// Queries to the script, one per line.
    stdin: ChildStdin,
    /// Answers of the script, one per line.
    stdout: BufReader<ChildStdout>,
    /// The script, kept so that it lives as long as the pipes.
    _child: Child,
}

/// The one [`PloverSerial`] of the test process, or `None` without Python or Plover.
static PLOVER_SERIAL: LazyLock<Option<Mutex<PloverSerial>>> = LazyLock::new(|| {
    let (Some(python), Some(_)) = (
        std::env::var_os("PLOVER_STROKE_PYTHON"),
        std::env::var_os("PLOVER_SRC"),
    ) else {
        eprintln!(
            "PLOVER_STROKE_PYTHON or PLOVER_SRC is unset: skipping the serial differential tests"
        );
        return None;
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/plover_serial_oracle.py");
    let mut child = Command::new(python)
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("PLOVER_STROKE_PYTHON should run");
    Some(Mutex::new(PloverSerial {
        stdin: child.stdin.take().unwrap(),
        stdout: BufReader::new(child.stdout.take().unwrap()),
        _child: child,
    }))
});

/// Returns the answer of Plover to a query, or `None` without Plover.
pub(in crate::input) fn ask_plover(query: &Value) -> Option<Value> {
    let mut plover = PLOVER_SERIAL.as_ref()?.lock().unwrap();
    writeln!(plover.stdin, "{query}").unwrap();
    let mut answer = String::new();
    plover.stdout.read_line(&mut answer).unwrap();
    Some(serde_json::from_str(&answer).unwrap())
}

/// Returns the strokes that Plover reads from bytes, with `None` for silence, as [`names`] does.
pub(in crate::input) fn strokes_of_plover(machine: Machine, reads: &[Option<u8>]) -> Option<Value> {
    ask_plover(&json!({ "machine": machine.name(), "reads": reads }))
}

/// Returns the names of the keys of each chord that has any, in the order that Python sorts them.
pub(in crate::input) fn names(machine: Machine, chords: &[Bitmask]) -> Value {
    let names = chords.iter().filter(|keys| keys.0 != 0).map(|keys| {
        let held = (0..64).filter(|bit| keys.0 & (1 << bit) != 0);
        let mut names = held
            .map(|bit| machine.key_name(bit).unwrap())
            .collect::<Vec<_>>();
        names.sort_unstable();
        names
    });
    json!(names.collect::<Vec<_>>())
}

#[test]
fn keys_press_the_steno_keys_of_plover() {
    let Some(plover) = PLOVER_ENGLISH.as_ref() else {
        return;
    };
    for machine in Machine::SERIAL {
        if machine == Machine::GeminiPr {
            continue;
        }
        let device_keys = DeviceKeys::of(&english(), machine);
        let mut count = 0;
        for (key, names) in plover[machine.name()].as_object().unwrap() {
            let expected = (key != "no-op").then(|| LetterWithSide::parse(key).unwrap());
            for name in names.as_array().unwrap() {
                let bit = machine.key_bit(name.as_str().unwrap()).unwrap();
                assert_eq!(device_keys.get(bit), expected, "{machine:?} {name}");
                count += 1;
            }
        }
        let named = (0..64).filter(|&bit| machine.key_name(bit).is_some());
        assert_eq!(named.count(), count, "{machine:?}");
    }
}

/// Checks that the keys of a keyboard drawn for another protocol all show what they press.
#[test]
fn every_named_key_of_plover_hid_has_a_key_that_stands_for_it() {
    for machine in Machine::SERIAL {
        let mut stood_for = (0..64)
            .flat_map(|bit| machine.hid_bits(bit))
            .collect::<Vec<_>>();
        stood_for.sort_unstable();
        assert_eq!(stood_for, (26..64).collect::<Vec<_>>(), "{machine:?}");
    }
}
