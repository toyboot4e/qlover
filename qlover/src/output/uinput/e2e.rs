//! End-to-end test that types with the virtual keyboard and reads its events back from evdev.
//!
//! The reader grabs the device, so that the events reach no other client. Opening `/dev/uinput`
//! and the event device needs permission, such as running as root.

use std::io;

use evdev::{Device, EventType, KeyCode};

use xkbcommon::xkb;

use super::{Keys, RIGHT_ALT, UinputOutput, evdev_code, keymap_of, layout_list};
use crate::output::{
    Key, Level, Output, layout,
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
fn keys_without_characters_are_found_by_their_keysyms() {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let flags = xkb::KEYMAP_COMPILE_NO_FLAGS;
    let keymap = |layout| {
        let keymap = xkb::Keymap::new_from_names(&context, "", "", layout, "", None, flags);
        Keys::new(&keymap.unwrap())
    };
    let (us, jp) = (keymap("us"), keymap("jp"));
    let key = |keys: &Keys, key: Key| keys.keysyms.get(&key.keysym().unwrap()).copied();
    assert_eq!(key(&us, Key::ZenkakuHankaku), None);
    assert_eq!(
        key(&jp, Key::ZenkakuHankaku),
        Some(KeyCode::KEY_GRAVE.code())
    );
    assert_eq!(key(&jp, Key::Henkan), Some(KeyCode::KEY_HENKAN.code()));
    assert_eq!(key(&jp, Key::Muhenkan), Some(KeyCode::KEY_MUHENKAN.code()));
    assert_eq!(key(&us, Key::AudioMute), Some(KeyCode::KEY_MUTE.code()));
    // Keymaps give the keys past F12 to launchers, such as `XF86Tools`.
    assert_eq!(key(&us, Key::F(13)), None);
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
        assert!(!Keys::new(&keymap_of(Some(name)).unwrap()).chars.is_empty());
    }
    let error = keymap_of(Some("xx(yy)")).err().unwrap();
    assert_eq!(error.to_string(), "no keyboard layout xx(yy)");
}

#[test]
#[ignore = "reads the keyboard layouts of the system"]
fn characters_are_found_with_altgr_too() {
    let altgr = Level {
        altgr: true,
        ..Level::PLAIN
    };
    let both = Level {
        altgr: true,
        ..Level::SHIFT
    };
    for (layout, c, expected) in [
        ("us", '@', Some((KeyCode::KEY_2, Level::SHIFT))),
        ("us", 'é', None),
        ("de", '@', Some((KeyCode::KEY_Q, altgr))),
        ("de", '€', Some((KeyCode::KEY_E, altgr))),
        ("de", '{', Some((KeyCode::KEY_7, altgr))),
        ("de", 'ß', Some((KeyCode::KEY_MINUS, Level::PLAIN))),
        ("fr", '1', Some((KeyCode::KEY_1, Level::SHIFT))),
        ("fr", 'é', Some((KeyCode::KEY_2, Level::PLAIN))),
        ("pl", 'Ł', Some((KeyCode::KEY_L, both))),
        ("ru", 'я', Some((KeyCode::KEY_Z, Level::PLAIN))),
    ] {
        let keys = Keys::new(&keymap_of(Some(layout)).unwrap());
        let expected = expected.map(|(key, level)| (key.code(), level));
        assert_eq!(keys.chars.get(&c).copied(), expected, "{c} on {layout}");
        let has_altgr = ["de", "fr", "pl"].contains(&layout);
        assert!(!has_altgr || keys.altgr == evdev_code(RIGHT_ALT));
    }
}

/// Checks that the keys of each character type it, as XKB tells for the same presses.
#[test]
#[ignore = "reads the keyboard layouts of the system"]
fn the_keys_of_every_layout_type_their_characters() {
    for layout in layout::parse_list(&layout_list().unwrap()) {
        let Ok(keymap) = keymap_of(Some(&layout)) else {
            continue;
        };
        let keys = Keys::new(&keymap);
        let shift = KeyCode::KEY_LEFTSHIFT.code();
        for (&c, &(code, level)) in &keys.chars {
            let mut state = xkb::State::new(&keymap);
            let held = [(level.shift, Some(shift)), (level.altgr, keys.altgr)];
            for (_, key) in held.into_iter().filter(|&(holds, _)| holds) {
                let keycode = xkb::Keycode::new(u32::from(key.unwrap()) + super::XKB_TO_EVDEV);
                state.update_key(keycode, xkb::KeyDirection::Down);
            }
            let keycode = xkb::Keycode::new(u32::from(code) + super::XKB_TO_EVDEV);
            assert_eq!(state.key_get_utf8(keycode), c.to_string(), "{layout}");
        }
    }
}

/// Checks that characters without a key are spelled only if the user wants that and the layout has
/// the keys to spell them.
#[test]
#[ignore = "creates a virtual keyboard and needs access to /dev/uinput"]
fn code_points_are_spelled_on_demand() {
    let mut output = UinputOutput::new().unwrap();
    let mut device = grab_device(&mut output);
    let e = [(
        crate::output::char_key('é'),
        crate::output::Modifiers::empty(),
    )];
    output.set_layout(Some("us")).unwrap();
    assert_eq!(output.send_keys(&e).unwrap(), [e[0].0]);
    assert!(output.layout_chars().is_some());
    output.set_unicode_input(true);
    assert!(output.layout_chars().is_none());
    assert_eq!(output.send_keys(&e).unwrap(), []);
    output.set_layout(Some("ru")).unwrap();
    assert_eq!(output.send_keys(&e).unwrap(), [e[0].0]);

    let (ctrl, shift) = (KeyCode::KEY_LEFTCTRL, KeyCode::KEY_LEFTSHIFT);
    let expected = [
        &[(ctrl, true), (shift, true)][..],
        &tap(KeyCode::KEY_U),
        &[(ctrl, false), (shift, false)],
        &tap(KeyCode::KEY_E),
        &tap(KeyCode::KEY_9),
        &tap(KeyCode::KEY_SPACE),
    ]
    .concat();
    let mut keys = Vec::new();
    poll_until(|| {
        read_keys(&mut device, &mut keys);
        keys.len() >= expected.len()
    });
    assert_eq!(keys, expected);
}

/// Checks that a window of a compositor with a German layout, which `.github/with-wayland.sh`
/// starts, receives the text by the keymap that the compositor tells.
#[test]
#[ignore = "needs Sway with a German layout, the terminal foot and access to /dev/uinput"]
fn a_wayland_window_receives_the_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("text");
    let mut output = UinputOutput::new().unwrap();
    // The compositor has no other keyboard, and so no layout before.
    assert_eq!(super::layout_name().as_deref(), Some("German"));
    let mut terminal = std::process::Command::new("foot")
        .args(["sh", "-c", "touch \"$0\" && exec cat > \"$0\""])
        .arg(&path)
        .spawn()
        .unwrap();
    assert!(poll_until(|| path.exists()), "the terminal does not start");
    let type_text = |output: &mut UinputOutput, text: &str| {
        let keys = text.chars().map(crate::output::char_key);
        let keys = keys.map(|key| (key, crate::output::Modifiers::empty()));
        output.set_layout(None).unwrap();
        output.send_keys(&keys.collect::<Vec<_>>()).unwrap()
    };
    // The window may have no focus yet.
    let reads = poll_until(|| {
        type_text(&mut output, "\n");
        std::fs::read_to_string(&path).is_ok_and(|text| !text.is_empty())
    });
    let text = "zY@{ß€}";
    let missing = type_text(&mut output, &format!("{text}é\n"));
    let received = poll_until(|| std::fs::read_to_string(&path).unwrap().trim() == text);
    let read = std::fs::read_to_string(&path).unwrap();
    terminal.kill().unwrap();
    terminal.wait().unwrap();
    assert!(reads, "the terminal reads no keys");
    assert!(received, "the terminal reads {read:?}");
    assert_eq!(missing, [crate::output::Key::Char('é')]);
}
