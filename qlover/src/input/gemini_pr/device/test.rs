//! Tests that play the device at the other end of a pseudo terminal.

// Windows has no pseudo terminals that open as serial ports.
#![cfg(unix)]

use std::{
    io::Write,
    thread,
    time::{Duration, Instant},
};

use proptest::prelude::*;
use serialport::{SerialPort, TTYPort};
use test_strategy::proptest;

use super::{BAUD_RATE, READ_TIMEOUT, describe, open, open_at};
use crate::{
    EngineCommand,
    input::{
        ConnectError, DeviceEvent, DeviceInfo, DeviceLink,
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
    let link = open_at(&DeviceInfo::serial_port(&name), PTY_BAUD_RATE).unwrap();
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
    engine.attach(open_at(&DeviceInfo::serial_port(&name), PTY_BAUD_RATE).unwrap());
    // The packets are `KAT`, `TKOG` and `*`.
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
    let link = open_at(&DeviceInfo::serial_port(&name), PTY_BAUD_RATE).unwrap();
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
    let link = open_at(&DeviceInfo::serial_port(&name), PTY_BAUD_RATE).unwrap();
    // Root opens a port despite its exclusive mode, but then fails to lock it.
    let Err(ConnectError::Failed(reason)) = open_at(&DeviceInfo::serial_port(&name), PTY_BAUD_RATE)
    else {
        panic!("a port in use is there, but cannot be opened");
    };
    assert!(reason.contains(&name), "{reason}");
    assert_eq!(receive(&link, 0), []);
    drop(link);
    wait_for(|| open_at(&DeviceInfo::serial_port(&name), PTY_BAUD_RATE).ok());
}

#[test]
fn a_missing_port_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ttyACM0");
    assert_eq!(
        open(&DeviceInfo::serial_port(path.to_str().unwrap())).unwrap_err(),
        ConnectError::NotFound
    );
}

#[test]
fn a_file_is_no_port() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let error = open(&DeviceInfo::serial_port(file.path().to_str().unwrap())).unwrap_err();
    assert!(matches!(error, ConnectError::Failed(_)), "{error}");
}

#[test]
fn an_idle_device_stays_connected() {
    let (mut device, _port, name) = plug_in();
    let link = open_at(&DeviceInfo::serial_port(&name), PTY_BAUD_RATE).unwrap();
    assert_eq!(link.device().name, name);
    thread::sleep(READ_TIMEOUT + Duration::from_millis(200));
    let packet = [0x80, 0x40, 0, 0, 0, 0];
    device.write_all(&packet).unwrap();
    assert_eq!(receive(&link, 1), [DeviceEvent::Chord(read(&packet)[0])]);
}

#[proptest]
fn a_port_has_a_name_even_without_a_product(
    #[strategy(prop::option::of("[a-z_ ]{0,8}"))] product: Option<String>,
) {
    let device = describe("COM3".to_owned(), product.clone());
    prop_assert_eq!(&device.path, "COM3");
    let words = |name: &str| name.replace('_', " ").trim().to_owned();
    let expected = product
        .map(|name| words(&name))
        .filter(|name| !name.is_empty());
    prop_assert_eq!(device.name, expected.unwrap_or("COM3".to_owned()));
}
