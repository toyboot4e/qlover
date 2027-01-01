//! Keyboards with the Javelin firmware.
//!
//! The console of the firmware runs scripts from memory, so that nothing is written to its flash.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use qlover::{
    hidapi::{self, HidApi, HidDevice, HidResult},
    input::{Machine, plover_hid},
};

use crate::keyboards::{Action, Key, TestKeyboard};

/// Longest wait for an answer.
const DEADLINE: Duration = Duration::from_secs(5);

/// Number of bytes of a report of the console.
const REPORT_LEN: usize = 64;

/// Version of the byte code that [`script`] writes.
const BYTE_CODE_VERSION: &str = "4";

/// Number of the script function that presses a steno key.
const PRESS_STENO_KEY: u8 = 4;

/// Number of the script function that releases a steno key.
const RELEASE_STENO_KEY: u8 = 5;

/// Number of the script function that presses a button, which does what the layout tells.
const PRESS_BUTTON: u8 = 0x4E;

/// Number of the script function that releases a button.
const RELEASE_BUTTON: u8 = 0x4F;

/// Names of the steno keys of Javelin by their number, before X1 to X26.
#[rustfmt::skip]
const KEYS: [&str; 38] = [
    "S1-", "S2-", "T-", "K-", "P-", "W-", "H-", "R-", "A-", "O-",
    "*1", "*2", "*3", "*4", "-E", "-U",
    "-F", "-R", "-P", "-B", "-L", "-G", "-T", "-S", "-D", "-Z",
    "#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8", "#9", "#A", "#B", "#C",
];

/// Returns the number of a steno key by its bit in a Plover HID report.
fn steno_key(bit: usize) -> u8 {
    let number = match plover_hid::key_name(bit) {
        Some(name) => KEYS.iter().position(|&k| k == name).unwrap(),
        // X1 has the highest bit without a name.
        None => 63 - bit,
    };
    u8::try_from(number).unwrap()
}

/// Returns a script that calls a function with a number, for each pair of them.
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
    for (function, argument) in calls {
        // Smaller numbers are instructions that push themselves.
        if argument >= PUSH_BYTE {
            code.push(PUSH_BYTE);
        }
        code.extend([argument, CALL_INTERNAL, function]);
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
pub(crate) struct Javelin {
    /// Console of the firmware.
    console: HidDevice,
    /// Product name.
    product: String,
    /// Steno mode to go back to, or `None` if it did not change.
    mode: Option<String>,
    /// Whether someone pressed a key, which adds to the keys of the scripts.
    touched: Cell<bool>,
}

impl Javelin {
    /// Opens every keyboard with the firmware.
    pub(crate) fn find(hid: &HidApi) -> Vec<Self> {
        /// Usage page and usage of the console.
        const CONSOLE: (u16, u16) = (0xFF31, 0x74);
        hid.device_list()
            .filter(|d| (d.usage_page(), d.usage()) == CONSOLE)
            // Other firmware has consoles of the same usage.
            .filter(|d| d.product_string().is_some_and(|p| p.contains("Javelin")))
            .map(|d| Self::open(hid, d))
            .collect()
    }

    /// Opens a keyboard by its console.
    fn open(hid: &HidApi, info: &hidapi::DeviceInfo) -> Self {
        let javelin = Self {
            console: info.open_device(hid).unwrap(),
            product: info.product_string().unwrap_or_default().to_owned(),
            mode: None,
            touched: Cell::new(false),
        };
        // An earlier reader may have left output.
        while javelin.read(50).is_some() {}
        assert_eq!(
            javelin.run("get_parameter script_byte_code_version"),
            format!("0x{BYTE_CODE_VERSION}")
        );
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
}

impl TestKeyboard for Javelin {
    fn product(&self) -> &str {
        &self.product
    }

    fn speak(&mut self, machine: Machine) {
        let mode = match machine {
            Machine::PloverHid => "plover_hid",
            Machine::GeminiPr => "gemini",
            Machine::Keyboard => panic!("the tests do not type"),
        };
        let before = self.run("get_parameter steno_mode");
        self.mode.get_or_insert(before);
        assert_eq!(self.run(&format!("set_steno_mode {mode}")), "OK");
        // In its embedded mode, the keyboard would type into the focused application.
        assert_eq!(self.run("get_parameter steno_mode"), mode);
    }

    fn watch(&self) {
        assert_eq!(self.run("enable_events button_state"), "OK");
    }

    /// Runs one script for all, so that no key stays pressed if the test stops.
    fn act(&self, actions: &[Action]) {
        let button = |index| u8::try_from(index).unwrap();
        let script = script(actions.iter().map(|&action| match action {
            Action::Press(Key::Steno(bit)) => (PRESS_STENO_KEY, steno_key(bit)),
            Action::Release(Key::Steno(bit)) => (RELEASE_STENO_KEY, steno_key(bit)),
            Action::Press(Key::Button(index)) => (PRESS_BUTTON, button(index)),
            Action::Release(Key::Button(index)) => (RELEASE_BUTTON, button(index)),
        }));
        assert_eq!(self.run(&format!("run_script {}", base64(&script))), "OK");
    }

    fn restart(mut self: Box<Self>) {
        self.mode = None;
        // The keyboard may be gone before it takes in the whole report.
        let _ = self.send("restart");
    }

    fn forget(mut self: Box<Self>) {
        self.mode = None;
    }
}

impl Drop for Javelin {
    fn drop(&mut self) {
        let Some(mode) = self.mode.take() else {
            return;
        };
        // A second panic would abort before the message of the first one.
        let restored = self
            .send("disable_events button_state")
            .and_then(|()| self.send(&format!("set_steno_mode {mode}")));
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
