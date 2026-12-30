//! Reads a real keyboard, which presses its own keys so that nobody has to touch it.

#![cfg(test)]

mod by_hand;
mod javelin;
mod keyboards;

use std::{
    collections::BTreeSet,
    fs,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use proptest::{
    prelude::*,
    test_runner::{Config, TestRunner},
};
use qlover::{
    Engine, EngineCommand,
    hidapi::HidApi,
    input::{
        ConnectError, DeviceEvent, DeviceInfo, DeviceLink, Inputs, Machine, chord::ChordMode,
        devices, keyboard, plover_hid,
    },
    model::{
        board::{Board, BoardKey, DeviceKeymap},
        keymap::DeviceKeys,
        systems::{StenoSystem, data::DataSystem},
    },
};

use crate::keyboards::{Action, Key, Model, TestKeyboard, open};

/// Longest wait for the keyboard.
const DEADLINE: Duration = Duration::from_secs(5);

/// Wait for reports that should not come.
const SILENCE: Duration = Duration::from_millis(30);

/// Returns a steno key by its name in Plover HID.
fn key(name: &str) -> Key {
    Key::Steno(plover_hid::key_bit(name).unwrap())
}

/// Collects what a function returns until there are a number of items, and checks that no more
/// come.
fn receive<T>(n: usize, mut poll: impl FnMut() -> Vec<T>) -> Vec<T> {
    let start = Instant::now();
    let mut items = Vec::new();
    while items.len() < n && start.elapsed() < DEADLINE {
        items.extend(poll());
        thread::sleep(Duration::from_millis(1));
    }
    thread::sleep(SILENCE);
    items.extend(poll());
    items
}

/// Strokes keys, and returns the keys held in each report until all are released.
fn reports(keyboard: &dyn TestKeyboard, link: &DeviceLink, bits: &[usize]) -> Vec<u64> {
    keyboard.stroke(&bits.iter().map(|&bit| Key::Steno(bit)).collect::<Vec<_>>());
    receive(2 * bits.len(), || link.try_iter().collect())
        .into_iter()
        .map(|event| match event {
            DeviceEvent::Keys(keys) => keys.0,
            event => panic!("{event:?}"),
        })
        .collect()
}

#[test]
#[ignore = "needs a keyboard that presses its own keys"]
fn plover_hid_reports_the_keys_held() {
    let mut hid = HidApi::new().unwrap();
    let device = open(&hid, Machine::PloverHid);
    let link = connect(&mut hid).unwrap();

    for bit in 0..64 {
        assert_eq!(reports(&*device, &link, &[bit]), [1 << bit, 0]);
    }

    let mut runner = TestRunner::new(Config {
        cases: 32,
        failure_persistence: None,
        ..Config::default()
    });
    let keys = prop::collection::btree_set(0..64usize, 1..12)
        .prop_map(|keys: BTreeSet<usize>| keys.into_iter().collect::<Vec<_>>())
        .prop_shuffle();
    runner
        .run(&keys, |keys| {
            let mut held = 0;
            let expected = keys
                .iter()
                .chain(&keys)
                .map(|&key| {
                    held ^= 1u64 << key;
                    held
                })
                .collect::<Vec<_>>();
            prop_assert_eq!(reports(&*device, &link, &keys), expected);
            Ok(())
        })
        .unwrap();
}

/// Returns the English system of the tests.
fn english() -> DataSystem {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/plugins/test/english/system.toml"
    );
    DataSystem::from_toml(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Opens the first Plover HID keyboard.
fn connect(hid: &mut HidApi) -> Result<DeviceLink, ConnectError> {
    let device = devices(hid)
        .into_iter()
        .find(|device| device.machine == Machine::PloverHid)
        .ok_or(ConnectError::NotFound)?;
    qlover::input::open(&device, hid, &Arc::new(keyboard::Modes::default()))
}

/// Returns whether a device of a machine is among those that an engine connected to.
fn is_connected(found: &[Result<DeviceInfo, ConnectError>], machine: Machine) -> bool {
    let mut found = found.iter().flatten();
    found.any(|device| device.machine == machine)
}

/// Returns an engine that is connected to a machine.
fn connected(hid: &mut HidApi, machine: Machine, mode: ChordMode) -> Engine {
    let mut engine = Engine::new(Box::new(english()), mode);
    if machine == Machine::GeminiPr {
        let ports = devices(hid)
            .into_iter()
            .filter(|device| device.machine == machine);
        engine.set_inputs(Inputs {
            serial_ports: ports.map(|device| device.path).collect(),
            ..Inputs::default()
        });
    }
    let found = engine.connect(hid);
    assert!(is_connected(&found, machine), "{found:?}");
    engine
}

/// Returns the strokes that an engine reads, when there should be a number of them.
fn strokes(engine: &mut Engine, n: usize) -> Vec<String> {
    receive(n, || engine.poll())
        .into_iter()
        .map(|command| match command {
            EngineCommand::Translated { stroke, .. } => stroke,
            command => panic!("{command:?}"),
        })
        .collect()
}

/// Keys of a [`Model`] as qlover shows them, in the order of its buttons.
struct Shown {
    /// Keyboard that is shown.
    model: &'static Model,
    /// Keys with their steno keys and places.
    keys: Vec<BoardKey>,
    /// What each key of a Plover HID device presses.
    device: DeviceKeys,
    /// System that has the steno keys.
    system: DataSystem,
}

impl Shown {
    /// Returns the keys for the English system.
    fn new(model: &'static Model) -> Self {
        let system = english();
        let device = DeviceKeys::of(&system, Machine::PloverHid);
        let keymap = DeviceKeymap::of(system.keyboard(), &device);
        let keys = Board::new(system.keyboard(), &keymap, model.shape).keys;
        assert_eq!(keys.len(), model.buttons.len());
        Self {
            model,
            keys,
            device,
            system,
        }
    }

    /// Returns the button whose key alone sets the bits of a report.
    fn button(&self, bits: u64) -> Option<usize> {
        let sends = |name: &&str| 1 << plover_hid::key_bit(name).unwrap() == bits;
        self.model.buttons.iter().position(sends)
    }

    /// Returns the index in the layout of the only steno key that the bits of a report press.
    fn index(&self, bits: u64) -> Option<usize> {
        let pressed = self.device.pressed(bits);
        let [key] = pressed[..] else {
            return None;
        };
        self.system.keyboard().keys.iter().position(|&k| k == key)
    }
}

/// Checks the strokes that the engine reads from the keyboard in a steno mode.
fn check_strokes(machine: Machine) {
    let layout = english().keyboard().clone();
    let mut hid = HidApi::new().unwrap();
    let device = open(&hid, machine);
    let mut engine = connected(&mut hid, machine, ChordMode::FirstUp);

    let mut check = |keys: &[&str], steno: &str| {
        device.stroke(&keys.iter().map(|name| key(name)).collect::<Vec<_>>());
        let strokes = strokes(&mut engine, 1)
            .iter()
            .map(|stroke| layout.parse_stroke(stroke).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(strokes, [layout.parse_stroke(steno).unwrap()], "{keys:?}");
    };

    for name in plover_hid::KEY_NAMES {
        // `S1-` and `S2-` are both `S-`, as are the stars and the number keys.
        let steno = match name.as_bytes() {
            [b'#', ..] => "#",
            [b'*', ..] => "*",
            [b'S', ..] => "S-",
            _ => name,
        };
        check(&[name], steno);
    }
    check(&["K-", "A-", "-T"], "KAT");
    check(&["-G", "O-", "K-", "T-"], "TKOG");
    check(&["S1-", "S2-", "*1", "*4", "-S"], "S*S");
    check(&plover_hid::KEY_NAMES, "#STKPWHRAO*EUFRPBLGTSDZ");
}

#[test]
#[ignore = "needs a keyboard that presses its own keys"]
fn strokes_come_over_plover_hid() {
    check_strokes(Machine::PloverHid);
}

#[test]
#[ignore = "needs a keyboard that presses its own keys"]
fn strokes_come_over_gemini_pr() {
    check_strokes(Machine::GeminiPr);
}

#[test]
#[ignore = "needs a keyboard that presses its own keys"]
fn chords_end_as_the_mode_tells() {
    let mut hid = HidApi::new().unwrap();
    let device = open(&hid, Machine::PloverHid);
    let mut engine = connected(&mut hid, Machine::PloverHid, ChordMode::FirstUp);
    for (mode, expected) in [
        (ChordMode::FirstUp, &["KA", "AT"][..]),
        (ChordMode::AllKeysUp, &["KAT"]),
    ] {
        engine.set_chord_mode(mode);
        device.act(&[
            Action::Press(key("K-")),
            Action::Press(key("A-")),
            Action::Release(key("K-")),
            Action::Press(key("-T")),
            Action::Release(key("A-")),
            Action::Release(key("-T")),
        ]);
        assert_eq!(strokes(&mut engine, expected.len()), expected, "{mode:?}");
    }
}

#[test]
#[ignore = "needs a keyboard with its usual layout for steno"]
fn buttons_are_the_keys_on_display() {
    let mut hid = HidApi::new().unwrap();
    let device = open(&hid, Machine::PloverHid);
    let link = connect(&mut hid).unwrap();
    let shown = Shown::new(device.model());
    for (button, key) in shown.keys.iter().enumerate() {
        device.stroke(&[Key::Button(button)]);
        let events = receive(2, || link.try_iter().collect());
        let [DeviceEvent::Keys(pressed), DeviceEvent::Keys(released)] = events[..] else {
            panic!("button {button} is not a steno key: {events:?}");
        };
        assert_eq!(released.0, 0, "button {button}");
        assert_eq!(shown.index(pressed.0), key.index, "button {button}");
        assert_eq!(shown.button(pressed.0), Some(button));
    }
}

#[test]
#[ignore = "restarts a keyboard that presses its own keys"]
fn a_restarted_keyboard_connects_again() {
    let mut hid = HidApi::new().unwrap();
    let device = open(&hid, Machine::PloverHid);
    let mut engine = connected(&mut hid, Machine::PloverHid, ChordMode::FirstUp);
    device.restart();
    let events = receive(1, || engine.poll());
    assert!(
        matches!(events[..], [EngineCommand::Disconnected(_)]),
        "{events:?}"
    );

    let start = Instant::now();
    while !is_connected(&engine.connect(&mut hid), Machine::PloverHid) {
        assert!(start.elapsed() < DEADLINE, "{:?}", engine.devices());
        thread::sleep(Duration::from_millis(100));
    }
    let device = open(&hid, Machine::PloverHid);
    device.stroke(&["K-", "A-", "-T"].map(key));
    assert_eq!(strokes(&mut engine, 1), ["KAT"]);
}
