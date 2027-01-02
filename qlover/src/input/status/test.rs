use proptest::prelude::*;
use test_strategy::proptest;

use super::{DeviceRow, DeviceState, DeviceStatus, Health, rows, summary};
use crate::input::{ConnectError, DeviceInfo, Inputs, Machine};

/// Any device with its state.
fn status() -> impl Strategy<Value = DeviceStatus> {
    let state = prop::sample::select(vec![
        DeviceState::Off,
        DeviceState::Missing,
        DeviceState::Connected,
        DeviceState::Silent,
        DeviceState::Failed(ConnectError::Failed("why".to_owned())),
    ]);
    ("[a-z]{4}", state).prop_map(|(port, state)| DeviceStatus {
        device: DeviceInfo::serial_port(Machine::GeminiPr, &port),
        state,
    })
}

/// Checks that a summary names the devices that decide it, and never takes one that cannot stroke
/// for one that can.
#[proptest]
fn a_summary_names_the_devices_that_decide_it(
    #[strategy(prop::collection::vec(status(), 0..5))] devices: Vec<DeviceStatus>,
) {
    let (text, health) = summary(&devices);
    let named = |state: fn(&DeviceState) -> bool| {
        let mut devices = devices.iter().filter(|d| state(&d.state)).peekable();
        devices.peek()?;
        Some(devices.map(|d| d.device.to_string()).collect::<Vec<_>>())
    };
    let connected = named(|s| *s == DeviceState::Connected);
    let failed = named(|s| matches!(s, DeviceState::Failed(_)));
    let silent = named(|s| *s == DeviceState::Silent);
    let (names, expected) = match (connected, failed, silent) {
        (Some(names), ..) => (names, Health::Connected),
        (None, Some(names), _) => (names[..1].to_vec(), Health::Failed),
        (None, None, Some(names)) => (names[..1].to_vec(), Health::Connected),
        (None, None, None) => (vec!["no steno keyboard".to_owned()], Health::Waiting),
    };
    prop_assert_eq!(health, expected);
    for name in names {
        prop_assert!(text.contains(&name), "{}", text);
    }
}

/// Checks that every kind of device can be turned on, and that the devices of those that are on
/// come below their kind, each once.
#[proptest]
fn rows_have_the_devices_below_their_kind(
    #[strategy(prop::collection::vec((prop::sample::select(&Machine::ALL), status()), 1..6))]
    devices: Vec<(Machine, DeviceStatus)>,
    plover_hid: bool,
    keyboard: bool,
    #[strategy(prop::option::of(prop::sample::select(&Machine::SERIAL)))] serial: Option<Machine>,
) {
    let devices = devices.into_iter().map(|(machine, mut status)| {
        status.device.machine = machine;
        status
    });
    let devices = devices.collect::<Vec<_>>();
    let inputs = Inputs {
        plover_hid,
        serial,
        keyboard,
        serial_ports: Vec::new(),
        baud_rate: None,
    };
    let label = inputs.label();
    for machine in Machine::ALL {
        let on = match machine {
            Machine::PloverHid => plover_hid,
            Machine::Keyboard => keyboard,
            _ => serial == Some(machine),
        };
        prop_assert_eq!(label.split(", ").any(|l| l == machine.label()), on);
    }
    let rows = rows(&devices, &inputs);
    let mut kinds = Vec::new();
    let mut listed = Vec::new();
    for row in rows {
        match row {
            DeviceRow::Machine(machine, _) => kinds.push(machine),
            DeviceRow::Device(status) => {
                prop_assert_eq!(kinds.last(), Some(&status.device.machine));
                listed.push(status);
            }
        }
    }
    prop_assert_eq!(kinds, Machine::ALL);
    let expected = devices.iter().filter(|d| match d.device.machine {
        Machine::PloverHid => plover_hid,
        Machine::Keyboard => false,
        machine => serial == Some(machine),
    });
    let mut expected = expected.collect::<Vec<_>>();
    expected.sort_by_key(|d| d.device.machine.is_serial());
    prop_assert_eq!(listed, expected);
}

/// Checks that a device alone is told to work as well in the list as in the summary.
#[test]
fn a_device_works_as_well_in_the_list_as_in_the_summary() {
    let states = [
        DeviceState::Missing,
        DeviceState::Connected,
        DeviceState::Silent,
        DeviceState::Failed(ConnectError::Failed("why".to_owned())),
    ];
    for state in states {
        let device = DeviceInfo::keyboard();
        let status = DeviceStatus { device, state };
        assert_eq!(
            status.health(),
            Some(summary(std::slice::from_ref(&status)).1),
            "{status:?}"
        );
    }
}
