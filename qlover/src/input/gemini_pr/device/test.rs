//! Tests that play the device at the other end of a pseudo terminal.

// Windows has no pseudo terminals that open as serial ports.
#![cfg(unix)]

use std::{
    collections::BTreeSet,
    io::Write,
    thread,
    time::{Duration, Instant},
};

use proptest::prelude::*;
use serialport::{SerialPort, TTYPort};
use test_strategy::proptest;

use super::{BAUD_RATE, READ_TIMEOUT, choices_among, open, open_at};
use crate::{
    EngineCommand,
    input::{
        ConnectError, DeviceEvent, DeviceLink, Machine, MachineConfig,
        gemini_pr::test::{packet, read},
    },
    model::formatting::OutputCommand,
    test::engine,
};

/// Speed to open a pseudo terminal at. macOS cannot set one.
const PTY_BAUD_RATE: u32 = if cfg!(target_os = "macos") {
    0
} else {
    BAUD_RATE
};

/// Longest wait for the thread that reads the port.
const DEADLINE: Duration = Duration::from_secs(10);

/// Creates a device, and returns it with the port that it is plugged in and its name.
///
/// The device goes away with the port on some platforms, so the port should be kept.
fn plug_in() -> (TTYPort, TTYPort, String) {
    let (device, port) = TTYPort::pair().unwrap();
    let name = port.name().unwrap();
    (device, port, name)
}

/// Waits until a function returns something.
fn wait_for<T>(mut f: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = f() {
            return found;
        }
        assert!(start.elapsed() < DEADLINE, "timed out");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Waits for a number of events.
fn receive(link: &DeviceLink, n: usize) -> Vec<DeviceEvent> {
    let mut events = Vec::new();
    wait_for(|| {
        events.extend(link.try_iter());
        (events.len() >= n).then_some(())
    });
    events
}

#[proptest(cases = 16)]
fn chords_arrive_however_the_bytes_are_split(
    #[strategy(prop::collection::vec(packet(), 1..20))] packets: Vec<[u8; 6]>,
    #[strategy(1..20_usize)] len: usize,
) {
    let (mut device, _port, name) = plug_in();
    let link = open_at(&name, PTY_BAUD_RATE).unwrap();
    let bytes = packets.concat();
    for chunk in bytes.chunks(len) {
        device.write_all(chunk).unwrap();
        thread::sleep(Duration::from_micros(200));
    }
    let expected = read(&bytes)
        .into_iter()
        .map(DeviceEvent::Chord)
        .collect::<Vec<_>>();
    prop_assert_eq!(receive(&link, packets.len()), expected);
}

#[test]
fn chords_type_words() {
    let (mut device, _port, name) = plug_in();
    let mut engine = engine();
    engine.set_machine(MachineConfig {
        machine: Machine::GeminiPr,
        serial_port: None,
    });
    engine.attach(open_at(&name, PTY_BAUD_RATE).unwrap());
    // `KAT`, `TKOG`, then `*`.
    device.write_all(&[0x80, 0x08, 0x20, 0, 0x04, 0]).unwrap();
    device.write_all(&[0x80, 0x18, 0x10, 0, 0x08, 0]).unwrap();
    device.write_all(&[0x80, 0, 0x08, 0, 0, 0]).unwrap();
    let mut outputs = Vec::new();
    wait_for(|| {
        for command in engine.poll() {
            let EngineCommand::Translated { stroke, output, .. } = command else {
                panic!("not a stroke");
            };
            outputs.push((stroke, output));
        }
        (outputs.len() >= 3).then_some(())
    });
    let text = |s: &str| vec![OutputCommand::Text(s.to_owned())];
    assert_eq!(outputs[0], ("KAT".to_owned(), text(" cat")));
    assert_eq!(outputs[1], ("TKOG".to_owned(), text(" dog")));
    assert_eq!(outputs[2].0, "*");
    assert_eq!(outputs.len(), 3);
}

#[test]
fn unplugging_disconnects() {
    let (mut device, port, name) = plug_in();
    let link = open_at(&name, PTY_BAUD_RATE).unwrap();
    let packet = [0x80, 0x40, 0, 0, 0, 0];
    device.write_all(&packet).unwrap();
    let chord = DeviceEvent::Chord(read(&packet)[0]);
    assert_eq!(receive(&link, 1), [chord]);
    drop((device, port));
    assert_eq!(receive(&link, 1), [DeviceEvent::Disconnected]);
}

#[test]
fn a_port_is_held_until_its_link_is_dropped() {
    let (_device, _port, name) = plug_in();
    let link = open_at(&name, PTY_BAUD_RATE).unwrap();
    // Root opens a port despite its exclusive mode, but then fails to lock it.
    let Err(ConnectError::Failed(reason)) = open_at(&name, PTY_BAUD_RATE) else {
        panic!("a port in use is there, but cannot be opened");
    };
    assert!(reason.contains(&name), "{reason}");
    assert_eq!(receive(&link, 0), []);
    drop(link);
    wait_for(|| open_at(&name, PTY_BAUD_RATE).ok());
}

#[test]
fn a_missing_port_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ttyACM0");
    assert_eq!(
        open(path.to_str()).unwrap_err(),
        ConnectError::NotFound(Machine::GeminiPr)
    );
}

#[test]
fn a_file_is_no_port() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let error = open(file.path().to_str()).unwrap_err();
    assert!(matches!(error, ConnectError::Failed(_)), "{error}");
}

#[test]
fn an_idle_device_stays_connected() {
    let (mut device, _port, name) = plug_in();
    let link = open_at(&name, PTY_BAUD_RATE).unwrap();
    assert_eq!(link.device().name, name);
    thread::sleep(READ_TIMEOUT + Duration::from_millis(200));
    let packet = [0x80, 0x40, 0, 0, 0, 0];
    device.write_all(&packet).unwrap();
    assert_eq!(receive(&link, 1), [DeviceEvent::Chord(read(&packet)[0])]);
}

#[proptest]
fn port_choices_have_each_port_and_the_current_one_once(
    #[strategy(prop::collection::btree_set("[a-d]", 0..4))] ports: BTreeSet<String>,
    #[strategy(prop::option::of("[a-d]"))] current: Option<String>,
) {
    let choices = choices_among(ports.iter().cloned().collect(), current.as_deref());
    prop_assert_eq!(&choices[0], &None);
    let mut found = choices.into_iter().skip(1).flatten().collect::<Vec<_>>();
    found.sort_unstable();
    let expected = ports.into_iter().chain(current).collect::<BTreeSet<_>>();
    prop_assert_eq!(found, expected.into_iter().collect::<Vec<_>>());
}
