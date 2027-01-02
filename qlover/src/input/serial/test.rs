//! Tests that play the device at the other end of a pseudo terminal.

// Windows has no pseudo terminals that open as serial ports.
#![cfg(unix)]

use std::{
    io::{self, Read, Write},
    thread,
    time::{Duration, Instant},
};

use proptest::prelude::*;
use serialport::{SerialPort, TTYPort};
use test_strategy::proptest;

use super::{baud_rate, describe, open, open_at, read_timeout};
use crate::{
    EngineCommand,
    input::{
        ConnectError, DeviceEvent, DeviceInfo, DeviceLink, Machine,
        gemini_pr::test::{packet, read},
        plover_hid::Bitmask,
        stentura::test::FakeWriter,
    },
    model::formatting::OutputCommand,
    test::engine,
};

/// Speed to open a pseudo terminal at. macOS cannot set one.
const PTY_BAUD_RATE: u32 = if cfg!(target_os = "macos") { 0 } else { 9600 };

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
    let link = open_at(
        &DeviceInfo::serial_port(Machine::GeminiPr, &name),
        PTY_BAUD_RATE,
    )
    .unwrap();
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
    engine.attach(
        open_at(
            &DeviceInfo::serial_port(Machine::GeminiPr, &name),
            PTY_BAUD_RATE,
        )
        .unwrap(),
    );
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
    let link = open_at(
        &DeviceInfo::serial_port(Machine::GeminiPr, &name),
        PTY_BAUD_RATE,
    )
    .unwrap();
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
    let link = open_at(
        &DeviceInfo::serial_port(Machine::GeminiPr, &name),
        PTY_BAUD_RATE,
    )
    .unwrap();
    // Root opens a port despite its exclusive mode, but then fails to lock it.
    let Err(ConnectError::Failed(reason)) = open_at(
        &DeviceInfo::serial_port(Machine::GeminiPr, &name),
        PTY_BAUD_RATE,
    ) else {
        panic!("a port in use is there, but cannot be opened");
    };
    assert!(reason.contains(&name), "{reason}");
    assert_eq!(receive(&link, 0), []);
    drop(link);
    wait_for(|| {
        open_at(
            &DeviceInfo::serial_port(Machine::GeminiPr, &name),
            PTY_BAUD_RATE,
        )
        .ok()
    });
}

#[test]
fn a_missing_port_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ttyACM0");
    assert_eq!(
        open(
            &DeviceInfo::serial_port(Machine::GeminiPr, path.to_str().unwrap()),
            None
        )
        .unwrap_err(),
        ConnectError::NotFound
    );
}

#[test]
fn a_file_is_no_port() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let error = open(
        &DeviceInfo::serial_port(Machine::GeminiPr, file.path().to_str().unwrap()),
        None,
    )
    .unwrap_err();
    assert!(matches!(error, ConnectError::Failed(_)), "{error}");
}

#[test]
fn an_idle_device_stays_connected() {
    let (mut device, _port, name) = plug_in();
    let link = open_at(
        &DeviceInfo::serial_port(Machine::GeminiPr, &name),
        PTY_BAUD_RATE,
    )
    .unwrap();
    assert_eq!(link.device().name, name);
    thread::sleep(read_timeout(Machine::GeminiPr) + Duration::from_millis(200));
    let packet = [0x80, 0x40, 0, 0, 0, 0];
    device.write_all(&packet).unwrap();
    assert_eq!(receive(&link, 1), [DeviceEvent::Chord(read(&packet)[0])]);
}

#[proptest]
fn a_port_has_a_name_even_without_a_product(
    #[strategy(prop::option::of("[a-z_ ]{0,8}"))] product: Option<String>,
) {
    let device = describe(Machine::TxBolt, "COM3".to_owned(), product.clone());
    prop_assert_eq!(&device.path, "COM3");
    prop_assert_eq!(device.machine, Machine::TxBolt);
    let words = |name: &str| name.replace('_', " ").trim().to_owned();
    let expected = product
        .map(|name| words(&name))
        .filter(|name| !name.is_empty());
    prop_assert_eq!(device.name, expected.unwrap_or("COM3".to_owned()));
}

#[test]
fn devices_are_opened_at_the_speed_of_plover() {
    let speeds = Machine::SERIAL.map(baud_rate);
    assert_eq!(speeds, [9600, 9600, 38400, 9600, 9600]);
}

/// Returns the names of the keys of the chords that a device sends by bytes.
fn names_sent(machine: Machine, bytes: &[u8], n: usize) -> Vec<Vec<String>> {
    let (mut device, _port, name) = plug_in();
    let link = open_at(&DeviceInfo::serial_port(machine, &name), PTY_BAUD_RATE).unwrap();
    device.write_all(bytes).unwrap();
    let events = receive(&link, n).into_iter().map(|event| {
        let DeviceEvent::Chord(keys) = event else {
            panic!("not a chord");
        };
        let held = (0..64).filter(|bit| keys.0 & (1 << bit) != 0);
        held.map(|bit| machine.key_name(bit).unwrap()).collect()
    });
    events.collect()
}

#[test]
fn each_protocol_is_read_from_its_port() {
    // Silence ends the last chord.
    assert_eq!(
        names_sent(Machine::TxBolt, &[0x04, 0x42, 0xC1, 0x01], 2),
        [vec!["K-", "A-", "-T"], vec!["S-"]]
    );
    assert_eq!(
        names_sent(Machine::Passport, b"<123/SfT0Yf/x>", 1),
        [["S", "Y"]]
    );
    assert_eq!(
        names_sent(Machine::Procat, &[0x20, 0, 0x08, 0xFF], 1),
        [["S-", "-T"]]
    );
}

#[test]
fn silence_drops_the_start_of_a_procat_packet() {
    let (mut device, _port, name) = plug_in();
    let device_info = DeviceInfo::serial_port(Machine::Procat, &name);
    let link = open_at(&device_info, PTY_BAUD_RATE).unwrap();
    device.write_all(&[0x10]).unwrap();
    thread::sleep(read_timeout(Machine::Procat) + Duration::from_millis(200));
    device.write_all(&[0x20, 0, 0, 0xFF]).unwrap();
    let s = 1 << Machine::Procat.key_bit("S-").unwrap();
    assert_eq!(receive(&link, 1), [DeviceEvent::Chord(Bitmask(s))]);
}

#[test]
fn a_stentura_writer_is_asked_for_its_strokes() {
    let (mut device, _port, name) = plug_in();
    let device_info = DeviceInfo::serial_port(Machine::Stentura, &name);
    let link = open_at(&device_info, PTY_BAUD_RATE).unwrap();
    let new = vec![vec![0xC8, 0xC0, 0xC0, 0xC0]];
    let mut writer = FakeWriter::new(vec![0xFF; 600], new);
    let mut request = Vec::new();
    let mut events = Vec::new();
    wait_for(|| {
        let mut buf = [0; 64];
        if let Ok(n) = device.read(&mut buf) {
            request.extend(&buf[..n]);
        }
        let len = request.get(2).map_or(usize::MAX, |&len| usize::from(len));
        if request.len() >= len {
            let packet = request.drain(..len).collect::<Vec<_>>();
            writer.write_all(&packet).unwrap();
            io::copy(&mut writer.take_output(), &mut device).unwrap();
        }
        events.extend(link.try_iter());
        (!events.is_empty()).then_some(())
    });
    let s = 1 << Machine::Stentura.key_bit("S-").unwrap();
    assert_eq!(events, [DeviceEvent::Chord(Bitmask(s))]);
}

/// Checks that a port that its last thread has yet to close counts as gone for now, not as broken.
#[test]
fn a_port_changes_its_protocol_without_an_error() {
    let (mut device, _port, name) = plug_in();
    let gemini_pr = DeviceInfo::serial_port(Machine::GeminiPr, &name);
    let link = open_at(&gemini_pr, PTY_BAUD_RATE).unwrap();
    device.write_all(&[0x80, 0x40, 0, 0, 0, 0]).unwrap();
    receive(&link, 1);
    drop(link);
    let tx_bolt = DeviceInfo::serial_port(Machine::TxBolt, &name);
    let link = wait_for(|| match open_at(&tx_bolt, PTY_BAUD_RATE) {
        Ok(link) => Some(link),
        Err(e) => {
            assert_eq!(e, ConnectError::NotFound);
            None
        }
    });
    device.write_all(&[0xC1]).unwrap();
    let t = 1 << Machine::TxBolt.key_bit("-T").unwrap();
    assert_eq!(receive(&link, 1), [DeviceEvent::Chord(Bitmask(t))]);
}
