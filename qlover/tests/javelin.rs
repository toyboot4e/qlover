//! Reads a real keyboard with the Javelin firmware, such as a Uni v4, which presses its own keys.
//!
//! The console of the firmware runs scripts from memory, so that nobody has to touch the keyboard
//! and nothing is written to its flash.

#![cfg(test)]

use std::{
    cell::Cell,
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
    hidapi::{HidApi, HidDevice, HidResult},
    input::{
        DeviceEvent, DeviceLink, Machine, MachineConfig, chord::ChordMode, connect, keyboard,
        plover_hid,
    },
    model::systems::{StenoSystem, data::DataSystem},
};

/// Longest wait for the keyboard.
const DEADLINE: Duration = Duration::from_secs(5);

/// Wait for reports that should not come.
const SILENCE: Duration = Duration::from_millis(30);

/// Number of bytes of a report of the console.
const REPORT_LEN: usize = 64;

/// Version of the byte code that [`script`] writes.
const BYTE_CODE_VERSION: &str = "4";

/// Number of the script function that presses a steno key.
const PRESS_STENO_KEY: u8 = 4;

/// Number of the script function that releases a steno key.
const RELEASE_STENO_KEY: u8 = 5;

/// Names of the steno keys of Javelin by their number, before X1 to X26.
#[rustfmt::skip]
const KEYS: [&str; 38] = [
    "S1-", "S2-", "T-", "K-", "P-", "W-", "H-", "R-", "A-", "O-",
    "*1", "*2", "*3", "*4", "-E", "-U",
    "-F", "-R", "-P", "-B", "-L", "-G", "-T", "-S", "-D", "-Z",
    "#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8", "#9", "#A", "#B", "#C",
];

/// Number of steno keys of Javelin.
const KEY_COUNT: u8 = 64;

/// Returns the bits of a Plover HID report that a steno key of Javelin sets.
fn hid_mask(key: u8) -> u64 {
    let key = usize::from(key);
    let name = KEYS
        .get(key)
        .map_or_else(|| format!("X{}", key - KEYS.len() + 1), |&n| n.to_owned());
    1 << plover_hid::key_bit(&name).unwrap()
}

/// Returns the number of a steno key of Javelin by its name.
fn key(name: &str) -> u8 {
    let key = KEYS.iter().position(|&k| k == name).unwrap();
    u8::try_from(key).unwrap()
}

/// Returns a script that calls a function with a steno key, for each pair of them.
fn script(calls: impl IntoIterator<Item = (u8, u8)>) -> Vec<u8> {
    /// Length of the header, which the code follows.
    const CODE_START: u16 = 8;
    /// Pushes the next byte.
    const PUSH_BYTE: u8 = 0x3c;
    /// Calls the function of the firmware whose number is the next byte.
    const CALL_INTERNAL: u8 = 0x90;
    /// Ends the script.
    const RETURN: u8 = 0x92;

    let mut code = Vec::new();
    for (function, key) in calls {
        // Smaller numbers are instructions that push themselves.
        if key >= PUSH_BYTE {
            code.push(PUSH_BYTE);
        }
        code.extend([key, CALL_INTERNAL, function]);
    }
    code.push(RETURN);
    if code.len() % 2 == 1 {
        code.push(0);
    }
    let strings = CODE_START + u16::try_from(code.len()).unwrap();

    let mut script = format!("JSS{BYTE_CODE_VERSION}").into_bytes();
    script.extend(strings.to_le_bytes());
    script.extend(CODE_START.to_le_bytes());
    script.extend(code);
    // The table of strings is empty.
    script.extend([0, 0]);
    script
}

/// Encodes bytes in Base64.
fn base64(bytes: &[u8]) -> String {
    /// Digits of Base64.
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let encode = |chunk: &[u8]| {
        let bits = (0..3).fold(0, |bits, i| {
            bits << 8 | usize::from(chunk.get(i).copied().unwrap_or(0))
        });
        [18, 12, 6, 0].map(|shift| char::from(DIGITS[bits >> shift & 63]))
    };
    bytes
        .chunks(3)
        .flat_map(|chunk| {
            let digits = encode(chunk);
            (0..4).map(move |i| if i <= chunk.len() { digits[i] } else { '=' })
        })
        .collect()
}

/// Keyboard with the Javelin firmware, which gets its steno mode back when dropped.
struct Javelin {
    /// Console of the firmware.
    console: HidDevice,
    /// Steno mode to go back to.
    mode: String,
    /// Whether someone pressed a key, which adds to the keys of the scripts.
    touched: Cell<bool>,
}

impl Javelin {
    /// Opens the console of the only keyboard, and switches it to a steno mode.
    fn open(hid: &HidApi, mode: &str) -> Self {
        /// Usage page and usage of the console.
        const CONSOLE: (u16, u16) = (0xFF31, 0x74);
        let consoles = hid
            .device_list()
            .filter(|d| (d.usage_page(), d.usage()) == CONSOLE)
            .collect::<Vec<_>>();
        let [info] = consoles[..] else {
            panic!("{} Javelin keyboards instead of one", consoles.len());
        };
        let console = info.open_device(hid).unwrap();
        let mut javelin = Self {
            console,
            mode: String::new(),
            touched: Cell::new(false),
        };
        // Drops what an earlier reader left.
        while javelin.read(50).is_some() {}
        assert_eq!(
            javelin.run("get_parameter script_byte_code_version"),
            format!("0x{BYTE_CODE_VERSION}")
        );
        javelin.mode = javelin.run("get_parameter steno_mode");
        assert_eq!(javelin.run(&format!("set_steno_mode {mode}")), "OK");
        // In its embedded mode, the keyboard would type into the focused application.
        assert_eq!(javelin.run("get_parameter steno_mode"), mode);
        assert_eq!(javelin.run("enable_events button_state"), "OK");
        javelin
    }

    /// Reads a report of the console within some milliseconds, without its padding.
    fn read(&self, timeout: i32) -> Option<Vec<u8>> {
        let mut buf = [0; REPORT_LEN];
        let n = self.console.read_timeout(&mut buf, timeout).unwrap();
        (n > 0).then(|| buf[..n].iter().copied().filter(|&b| b != 0).collect())
    }

    /// Sends a command.
    fn send(&self, command: &str) -> HidResult<()> {
        for chunk in format!("{command}\n").as_bytes().chunks(REPORT_LEN) {
            // The first byte is the report ID, which the console does not have.
            let mut report = [0; REPORT_LEN + 1];
            report[1..=chunk.len()].copy_from_slice(chunk);
            self.console.write(&report)?;
        }
        Ok(())
    }

    /// Runs a command, and returns its answer.
    fn run(&self, command: &str) -> String {
        self.send(command).unwrap();
        let start = Instant::now();
        let mut text = Vec::new();
        loop {
            assert!(start.elapsed() < DEADLINE, "no answer to {command}");
            text.extend(self.read(100).unwrap_or_default());
            while let Some(end) = text.windows(2).position(|w| w == b"\n\n") {
                let message = text.drain(..end + 2).collect();
                let message = String::from_utf8(message).unwrap();
                if !message.starts_with("EV ") {
                    return message.trim().to_owned();
                }
                self.touched.set(true);
            }
        }
    }

    /// Presses steno keys one by one, then releases them in the same order.
    ///
    /// One script does both, so that no key stays pressed if the test stops.
    fn stroke(&self, keys: &[u8]) {
        let calls = [PRESS_STENO_KEY, RELEASE_STENO_KEY]
            .into_iter()
            .flat_map(|function| keys.iter().map(move |&key| (function, key)));
        let script = base64(&script(calls));
        assert_eq!(self.run(&format!("run_script {script}")), "OK");
    }
}

impl Drop for Javelin {
    fn drop(&mut self) {
        if self.mode.is_empty() {
            return;
        }
        // A second panic would abort before the message of the first one.
        let restored = self
            .send("disable_events button_state")
            .and_then(|()| self.send(&format!("set_steno_mode {}", self.mode)));
        if let Err(e) = restored {
            eprintln!("plug the keyboard in again to restore its steno mode: {e}");
        }
        let mut buf = [0; REPORT_LEN];
        while let Ok(1..) = self.console.read_timeout(&mut buf, 50) {
            if buf.starts_with(b"EV ") {
                self.touched.set(true);
            }
        }
        if self.touched.get() {
            eprintln!("someone pressed a key of the keyboard, so run the test again");
        }
    }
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
fn reports(javelin: &Javelin, link: &DeviceLink, keys: &[u8]) -> Vec<u64> {
    javelin.stroke(keys);
    receive(2 * keys.len(), || link.try_iter().collect())
        .into_iter()
        .map(|event| match event {
            DeviceEvent::Keys(keys) => keys.0,
            event => panic!("{event:?}"),
        })
        .collect()
}

#[test]
#[ignore = "needs a keyboard with the Javelin firmware"]
fn plover_hid_reports_the_keys_held() {
    let mut hid = HidApi::new().unwrap();
    let javelin = Javelin::open(&hid, "plover_hid");
    let config = MachineConfig {
        machine: Machine::PloverHid,
        serial_port: None,
    };
    let link = connect(&config, &mut hid, &Arc::new(keyboard::Modes::default())).unwrap();

    for key in 0..KEY_COUNT {
        assert_eq!(reports(&javelin, &link, &[key]), [hid_mask(key), 0]);
    }

    let mut runner = TestRunner::new(Config {
        cases: 32,
        failure_persistence: None,
        ..Config::default()
    });
    let keys = prop::collection::btree_set(0..KEY_COUNT, 1..12)
        .prop_map(|keys: BTreeSet<u8>| keys.into_iter().collect::<Vec<_>>())
        .prop_shuffle();
    runner
        .run(&keys, |keys| {
            let mut held = 0;
            let expected = keys
                .iter()
                .chain(&keys)
                .map(|&key| {
                    held ^= hid_mask(key);
                    held
                })
                .collect::<Vec<_>>();
            prop_assert_eq!(reports(&javelin, &link, &keys), expected);
            Ok(())
        })
        .unwrap();
}

/// Checks the strokes that the engine reads from the keyboard in a steno mode.
fn check_strokes(machine: Machine, mode: &str) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/testdata/plugins/test/english/system.toml"
    );
    let system = DataSystem::from_toml(&fs::read_to_string(path).unwrap()).unwrap();
    let layout = system.keyboard().clone();
    let mut hid = HidApi::new().unwrap();
    let javelin = Javelin::open(&hid, mode);
    let mut engine = Engine::new(Box::new(system), ChordMode::FirstUp);
    engine.set_machine(MachineConfig {
        machine,
        serial_port: None,
    });
    engine.connect(&mut hid).unwrap();

    let mut check = |keys: &[&str], steno: &str| {
        javelin.stroke(&keys.iter().map(|name| key(name)).collect::<Vec<_>>());
        let strokes = receive(1, || engine.poll())
            .into_iter()
            .map(|command| match command {
                EngineCommand::Translated { stroke, .. } => layout.parse_stroke(&stroke).unwrap(),
                command => panic!("{command:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(strokes, [layout.parse_stroke(steno).unwrap()], "{keys:?}");
    };

    for name in KEYS {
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
    check(&KEYS, "#STKPWHRAO*EUFRPBLGTSDZ");
}

#[test]
#[ignore = "needs a keyboard with the Javelin firmware"]
fn strokes_come_over_plover_hid() {
    check_strokes(Machine::PloverHid, "plover_hid");
}

#[test]
#[ignore = "needs a keyboard with the Javelin firmware"]
fn strokes_come_over_gemini_pr() {
    check_strokes(Machine::GeminiPr, "gemini");
}
