use proptest::prelude::*;
use test_strategy::proptest;

use super::{DeviceState, DeviceStatus, Health, summary};
use crate::input::{ConnectError, DeviceInfo};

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
        device: DeviceInfo::serial_port(&port),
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
        (None, None, Some(names)) => (names[..1].to_vec(), Health::Waiting),
        (None, None, None) => (vec!["no steno keyboard".to_owned()], Health::Waiting),
    };
    prop_assert_eq!(health, expected);
    for name in names {
        prop_assert!(text.contains(&name), "{}", text);
    }
}
