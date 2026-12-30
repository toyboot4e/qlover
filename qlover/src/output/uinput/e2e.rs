//! End-to-end test that types with the virtual keyboard and reads its events back from evdev.
//!
//! The reader grabs the device, so that the events reach no other client. Opening `/dev/uinput`
//! and the event device needs permission, such as running as root.

use std::io;

use evdev::{Device, EventType, KeyCode};

use xkbcommon::xkb;

use super::{UinputOutput, char_to_keycode, ime_off, keymap_of, layout_list};
use crate::output::{
    Output, layout,
    test::{E2E_STROKES, poll_until},
};

/// Opens the event device of the virtual keyboard and grabs it.
fn grab_device(output: &mut UinputOutput) -> Device {
    let path = output
        .device
        .enumerate_dev_nodes_blocking()
        .unwrap()
        .next()
        .expect("the virtual keyboard has an event device")
        .unwrap();
    let mut device = Device::open(&path).unwrap_or_else(|e| panic!("cannot open {path:?}: {e}"));
    device.grab().unwrap();
    device.set_nonblocking(true).unwrap();
    device
}

/// Reads the key events received so far, as keycodes going down or up.
fn read_keys(device: &mut Device, keys: &mut Vec<(KeyCode, bool)>) {
    match device.fetch_events() {
        Ok(events) => keys.extend(
            events
                .filter(|e| e.event_type() == EventType::KEY)
                .map(|e| (KeyCode::new(e.code()), e.value() != 0)),
        ),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
        Err(e) => panic!("cannot read the virtual keyboard: {e}"),
    }
}

/// Key down and key up of a keycode.
fn tap(code: KeyCode) -> [(KeyCode, bool); 2] {
    [(code, true), (code, false)]
}

#[test]
#[ignore = "creates a virtual keyboard and needs access to /dev/uinput"]
fn types_strokes_with_the_virtual_keyboard() {
    let mut output = UinputOutput::new().unwrap();
    let mut device = grab_device(&mut output);
    output.send_keys(&E2E_STROKES).unwrap();

    let mut keys = Vec::new();
    poll_until(|| {
        read_keys(&mut device, &mut keys);
        keys.len() >= 16
    });

    // Characters are looked up in the US layout, as no `XKB_DEFAULT_*` variable is expected.
    let shift = KeyCode::KEY_LEFTSHIFT;
    let ctrl = KeyCode::KEY_LEFTCTRL;
    let expected = [
        &[(shift, true)][..],
        &tap(KeyCode::KEY_H),
        &[(shift, false)],
        &tap(KeyCode::KEY_I),
        &[(shift, true)],
        &tap(KeyCode::KEY_1),
        &[(shift, false)],
        &tap(KeyCode::KEY_ENTER),
        &[(ctrl, true)],
        &tap(KeyCode::KEY_C),
        &[(ctrl, false)],
    ]
    .concat();
    assert_eq!(keys, expected);
}

#[test]
#[ignore = "reads the keyboard layouts of the system"]
fn only_a_japanese_layout_turns_input_methods_off() {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let flags = xkb::KEYMAP_COMPILE_NO_FLAGS;
    let ime_off = |layout| {
        let keymap = xkb::Keymap::new_from_names(&context, "", "", layout, "", None, flags);
        ime_off(&keymap.unwrap())
    };
    assert_eq!(ime_off("us"), None);
    assert_eq!(ime_off("jp"), Some(KeyCode::KEY_GRAVE.code()));
}

#[test]
#[ignore = "creates a virtual keyboard and needs access to /dev/uinput"]
fn types_by_the_layout_of_the_profile() {
    let mut output = UinputOutput::new().unwrap();
    let mut device = grab_device(&mut output);
    let z = [(
        crate::output::char_key('z'),
        crate::output::Modifiers::empty(),
    )];
    let mut expected = Vec::new();
    for (layout, code) in [
        (Some("de"), KeyCode::KEY_Y),
        (Some("us(dvorak)"), KeyCode::KEY_SLASH),
        (None, KeyCode::KEY_Z),
    ] {
        output.set_layout(layout).unwrap();
        assert!(output.set_layout(Some("no-such-layout")).is_err());
        output.send_keys(&z).unwrap();
        expected.extend(tap(code));
    }
    let mut keys = Vec::new();
    poll_until(|| {
        read_keys(&mut device, &mut keys);
        keys.len() >= expected.len()
    });
    assert_eq!(keys, expected);
}

#[test]
#[ignore = "reads the keyboard layouts of the system"]
fn listed_layouts_compile() {
    let names = layout::parse_list(&layout_list().expect("XKB has a list"));
    for name in ["us", "de", "jp", "us(dvorak)"] {
        assert!(
            names.iter().any(|n| n == name),
            "{name} is not in {names:?}"
        );
        assert!(!char_to_keycode(&keymap_of(Some(name)).unwrap()).is_empty());
    }
    let error = keymap_of(Some("xx(yy)")).err().unwrap();
    assert_eq!(error.to_string(), "no keyboard layout xx(yy)");
}
