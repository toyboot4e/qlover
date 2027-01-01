//! Tests a Uni v4 that runs the engine, which `uni-v4-test/run.ts` puts on it.
//!
//! The firmware of the test presses its own buttons, and tells what it would type instead of typing
//! it. The engine on this computer has to do the same.

use std::{
    env,
    error::Error,
    fs, thread,
    time::{Duration, Instant},
};

use qlover::{
    hidapi::{HidApi, HidDevice},
    input::plover_hid,
};
use qlover_core::{
    keyboard::{Event, Keyboard},
    table::Table,
};

/// Result of a step of the test.
type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

/// Number of bytes of a report of raw HID.
const REPORT_LEN: usize = 32;

/// Most outputs that the firmware tells in a report.
const OUTPUTS_PER_REPORT: usize = 5;

/// Number of bytes of a report of the console of Javelin.
const CONSOLE_LEN: usize = 64;

/// Longest wait for an answer, and for the keyboard to come back.
const DEADLINE: Duration = Duration::from_secs(10);

/// Longest wait for someone to press a key.
const PATIENCE: Duration = Duration::from_secs(60);

/// Steno key of each button, from the top left.
#[rustfmt::skip]
const BUTTONS: [&str; 28] = [
    "S1-", "T-", "P-", "H-", "*1", "*3", "-F", "-P", "-L", "-T", "-D",
    "S2-", "K-", "W-", "R-", "*2", "*4", "-R", "-B", "-G", "-S", "-Z",
    "#1", "A-", "O-", "-E", "-U", "#2",
];

/// What the firmware did, as it tells it: the kind, the modifiers and the value.
type Output = (char, u8, u32);

/// Keyboard with the firmware of the test.
struct Uni {
    /// Raw HID of the firmware.
    device: HidDevice,
    /// Size of the table that it has.
    table_size: usize,
    /// Whether the engine runs.
    is_on: bool,
}

/// Returns four bytes of a report as a number.
fn number(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

impl Uni {
    /// Opens the keyboard if it is plugged in and runs the firmware of the test.
    fn find(hid: &mut HidApi) -> Result<Option<Self>> {
        hid.refresh_devices()?;
        let Some(info) = hid.device_list().find(|d| {
            (d.vendor_id(), d.product_id()) == (0x9000, 0x0001)
                && (d.usage_page(), d.usage()) == (0xFF60, 0x61)
        }) else {
            return Ok(None);
        };
        let mut uni = Self {
            device: info.open_device(hid)?,
            table_size: 0,
            is_on: false,
        };
        let answer = uni.ask(b"I")?;
        if &answer[1..5] != b"QLV1" {
            return Ok(None);
        }
        uni.is_on = answer[5] != 0;
        uni.table_size = number(&answer[6..]) as usize;
        Ok(Some(uni))
    }

    /// Waits until the keyboard is there.
    fn wait(hid: &mut HidApi) -> Result<Self> {
        let start = Instant::now();
        loop {
            // It may not open right after it appears.
            let found = Self::find(hid);
            if let Ok(Some(uni)) = found {
                return Ok(uni);
            }
            if start.elapsed() > DEADLINE {
                return match found {
                    Err(e) => Err(e),
                    Ok(_) => Err("no Uni v4 with the firmware of the test".into()),
                };
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// Sends a command.
    fn send(&self, command: &[u8]) -> Result {
        // The first byte is the report ID, which raw HID does not have.
        let mut report = [0; REPORT_LEN + 1];
        report[1..=command.len()].copy_from_slice(command);
        self.device.write(&report)?;
        Ok(())
    }

    /// Sends a command, and returns its answer.
    fn ask(&self, command: &[u8]) -> Result<[u8; REPORT_LEN]> {
        self.send(command)?;
        let mut answer = [0; REPORT_LEN];
        let timeout = i32::try_from(DEADLINE.as_millis())?;
        let n = self.device.read_timeout(&mut answer, timeout)?;
        if n != REPORT_LEN || answer[0] != command[0] {
            let command = char::from(command[0]);
            return Err(format!("no answer to {command}: {:?}", &answer[..n]).into());
        }
        Ok(answer)
    }

    /// Presses and releases buttons, and returns what the firmware did and how long it took.
    fn act(&self, actions: &[u8]) -> Result<(Vec<Output>, Duration)> {
        let mut command = vec![b'A', u8::try_from(actions.len())?];
        command.extend(actions);
        let answer = self.ask(&command)?;
        let time = Duration::from_micros(number(&answer[1..]).into());
        let count = u16::from_le_bytes([answer[5], answer[6]]);
        if answer[7] != 0 {
            return Err("a key that the keyboard typed is still held".into());
        }
        let mut outputs = Vec::new();
        while outputs.len() < count.into() {
            let [low, high] = u16::try_from(outputs.len())?.to_le_bytes();
            let answer = self.ask(&[b'O', low, high])?;
            let (records, _) = answer[1..].as_chunks();
            let records: Vec<Output> = records
                .iter()
                .take(OUTPUTS_PER_REPORT.min(usize::from(count) - outputs.len()))
                .map(|&[kind, modifiers, low, middle, high]| {
                    let value = u32::from_le_bytes([low, middle, high, 0]);
                    (char::from(kind), modifiers, value)
                })
                .collect();
            if records.iter().any(|r| r.0 == '\0') {
                return Err(format!("{count} outputs are more than the firmware records").into());
            }
            outputs.extend(records);
        }
        Ok((outputs, time))
    }

    /// Starts a new text, and records what the keyboard would type.
    fn prepare(&self) -> Result {
        self.ask(&[b'C', 1])?;
        self.ask(&[b'E', 1])?;
        Ok(())
    }
}

impl Drop for Uni {
    fn drop(&mut self) {
        // It fails if the keyboard restarted, which makes it type again too.
        let _ = self.send(&[b'C', 0]);
    }
}

/// Returns an event as the firmware tells it.
fn output(event: &Event) -> Output {
    match event {
        Event::Tap(tap) if tap.usage >= 0xE0 => ('M', tap.modifiers | 1 << (tap.usage & 7), 0),
        Event::Tap(tap) => ('T', tap.modifiers, tap.usage.into()),
        Event::Char(c) => ('C', 0, u32::from(*c)),
        Event::Command(command) => {
            let hash = command.bytes().fold(2_166_136_261_u32, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
            });
            ('P', 0, hash & 0xFF_FFFF)
        }
    }
}

/// Random numbers, the same for the same seed.
struct Random(u32);

impl Random {
    /// Returns a number below another one.
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % n
    }

    /// Returns some buttons in any order.
    fn buttons(&mut self, count: usize) -> Vec<u8> {
        let mut all: Vec<u8> = (0..28).collect();
        (0..count)
            .map(|_| all.swap_remove(self.below(all.len())))
            .collect()
    }
}

/// Engine of this computer, which gets what the keyboard gets.
struct Desktop<'a> {
    /// Engine.
    engine: Keyboard<'a>,
    /// Keys held, as the bits of a Plover HID report.
    held: u64,
}

impl Desktop<'_> {
    /// Presses and releases buttons, and returns what the engine does.
    fn act(&mut self, actions: &[u8]) -> Vec<Output> {
        let mut events = Vec::new();
        for action in actions {
            let name = BUTTONS[usize::from(action & 0x7F)];
            self.held ^= 1 << plover_hid::key_bit(name).expect("a key of Plover HID");
            events.extend(self.engine.update(self.held));
        }
        events.iter().map(output).collect()
    }
}

/// Strokes random buttons on the keyboard and this computer, and compares what they do.
fn compare(uni: &Uni, table: &[u8], strokes: usize, seed: u32) -> Result {
    let table = Table::new(table).map_err(|e| format!("the table does not load: {e:?}"))?;
    let mut desktop = Desktop {
        engine: Keyboard::new(table),
        held: 0,
    };
    uni.prepare()?;
    let mut random = Random(seed);
    let mut times = Vec::new();
    let mut typed = 0;
    for i in 0..strokes {
        // Few keys make strokes that dictionaries have.
        let pressed = random.buttons(1 + i % 6);
        let mut released = pressed.clone();
        released.rotate_left(random.below(pressed.len()));
        let actions: Vec<u8> = pressed
            .iter()
            .copied()
            .chain(released.iter().map(|b| b | 0x80))
            .collect();
        let expected = desktop.act(&actions);
        let (outputs, time) = uni.act(&actions)?;
        if outputs != expected {
            let keys: Vec<&str> = pressed.iter().map(|&b| BUTTONS[usize::from(b)]).collect();
            return Err(format!(
                "stroke {i} of seed {seed}, {keys:?}:\n keyboard: {outputs:x?}\n computer: {expected:x?}"
            )
            .into());
        }
        typed += outputs.len();
        times.push(time);
    }
    if typed == 0 {
        return Err("no stroke typed anything, so the test compared nothing".into());
    }
    times.sort();
    println!(
        "ok: {strokes} strokes do the same, with {typed} outputs; median {:?}, 99% {:?}, longest {:?}",
        times[strokes / 2],
        times[strokes * 99 / 100],
        times[strokes - 1]
    );
    Ok(())
}

/// Checks that the steno keys do nothing while the engine is off.
fn check_off(uni: &Uni) -> Result {
    uni.ask(&[b'C', 1])?;
    if uni.ask(&[b'E', 0])?[1] != 0 {
        return Err("the engine does not turn off".into());
    }
    for button in 0..28 {
        let (outputs, _) = uni.act(&[button, button | 0x80])?;
        if !outputs.is_empty() {
            return Err(format!("button {button} types while off: {outputs:x?}").into());
        }
    }
    if uni.ask(&[b'E', 1])?[1] != 1 {
        return Err("the engine does not turn on again".into());
    }
    println!("ok: nothing is typed while the engine is off");
    Ok(())
}

/// Restarts the keyboard, and returns it once it is back.
fn restart(hid: &mut HidApi, uni: Uni) -> Result<Uni> {
    uni.send(b"R")?;
    let start = Instant::now();
    while uni.device.read_timeout(&mut [0; REPORT_LEN], 50).is_ok() {
        if start.elapsed() > DEADLINE {
            return Err("the keyboard does not restart".into());
        }
    }
    drop(uni);
    let uni = Uni::wait(hid)?;
    println!(
        "ok: the keyboard is back {:?} after a restart",
        start.elapsed()
    );
    Ok(uni)
}

/// Runs every check that needs no hands.
fn test(hid: &mut HidApi, table: &[u8], strokes: usize, seed: u32) -> Result {
    let uni = Uni::wait(hid)?;
    if uni.table_size != table.len() {
        let size = uni.table_size;
        return Err(format!("the keyboard has another table, of {size} bytes").into());
    }
    if !uni.is_on {
        return Err("the table does not load on the keyboard".into());
    }
    println!("ok: the table of {} bytes loads", table.len());
    compare(&uni, table, strokes, seed)?;
    check_off(&uni)?;
    let uni = restart(hid, uni)?;
    compare(&uni, table, strokes / 10 + 1, seed.wrapping_add(1))
}

/// Asks someone to press every button, in any order.
fn keys(hid: &mut HidApi) -> Result {
    let uni = Uni::wait(hid)?;
    uni.prepare()?;
    let mut left = (1_u32 << 28) - 1;
    let mut last = Instant::now();
    println!("Press every key, in any order.");
    while left != 0 {
        let now = left & !number(&uni.ask(b"M")?[1..]);
        if now != left {
            left = now;
            last = Instant::now();
            let names = (0..28).filter(|i| left >> i & 1 == 1).map(|i| BUTTONS[i]);
            println!("left: {}", names.collect::<Vec<_>>().join(" "));
        }
        if last.elapsed() > PATIENCE {
            return Err("these keys did not work".into());
        }
        thread::sleep(Duration::from_millis(5));
    }
    println!("ok: every key works");
    Ok(())
}

/// Restarts the keyboard into its bootloader, and prints the firmware that it had.
fn bootloader(hid: &mut HidApi) -> Result {
    if let Some(uni) = Uni::find(hid)? {
        uni.send(b"B")?;
        println!("qlover");
        return Ok(());
    }
    let console = hid
        .device_list()
        .find(|d| {
            (d.usage_page(), d.usage()) == (0xFF31, 0x74)
                && d.product_string() == Some("The Uni (Javelin)")
        })
        .ok_or("no Uni v4 with Javelin or the firmware of the test")?
        .open_device(hid)?;
    let command = b"launch_bootloader\n";
    let mut report = [0; CONSOLE_LEN + 1];
    report[1..=command.len()].copy_from_slice(command);
    console.write(&report)?;
    println!("javelin");
    Ok(())
}

fn main() -> Result {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut hid = HidApi::new()?;
    match args[..] {
        ["test", table, strokes, seed] => test(
            &mut hid,
            &fs::read(table)?,
            strokes.parse::<usize>()?.max(1),
            seed.parse()?,
        ),
        ["keys"] => keys(&mut hid),
        ["bootloader"] => bootloader(&mut hid),
        _ => Err("usage: uni-v4-test test <TABLE> <STROKES> <SEED> | keys | bootloader".into()),
    }
}
