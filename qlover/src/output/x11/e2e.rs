//! End-to-end test that fakes key events and reads them back from a window of its own.
//!
//! The window takes the input focus, so that the events reach no other client.

use x11rb::{
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME,
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            ConnectionExt as _, CreateWindowAux, EventMask, InputFocus, KeyButMask, WindowClass,
        },
    },
    rust_connection::RustConnection,
};

use super::{X11Output, char_to_keysym, keysym_to_char, layout_name};
use crate::output::{
    Key, Modifiers, Output,
    test::{E2E_STROKES, poll_until},
};

/// Key press that the window received.
#[derive(Debug, PartialEq, Eq)]
struct Press {
    /// Keysym that the key types at the shift level of the press.
    keysym: u32,
    /// Shift and control, as held before the press.
    state: KeyButMask,
}

/// Window that has the input focus.
struct FocusedWindow {
    /// Connection that owns the window.
    conn: RustConnection,
    /// Lowest keycode of the keyboard.
    min_keycode: u8,
    /// Keysyms of each keycode, [`keysyms_per_keycode`](Self::keysyms_per_keycode) at a time.
    keysyms: Vec<u32>,
    /// Number of keysyms of each keycode.
    keysyms_per_keycode: usize,
}

impl FocusedWindow {
    /// Creates and maps a window that receives the key events, and gives it the input focus.
    fn new() -> Self {
        let (conn, screen_num) = RustConnection::connect(None).expect("needs an X11 server");
        let root = conn.setup().roots[screen_num].root;
        let window = conn.generate_id().unwrap();
        let aux = CreateWindowAux::new().override_redirect(1).event_mask(
            EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::STRUCTURE_NOTIFY,
        );
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            64,
            64,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &aux,
        )
        .unwrap()
        .check()
        .unwrap();
        conn.map_window(window).unwrap().check().unwrap();
        while !matches!(conn.wait_for_event().unwrap(), Event::MapNotify(_)) {}
        conn.set_input_focus(InputFocus::PARENT, window, CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();

        let min_keycode = conn.setup().min_keycode;
        let (keysyms, keysyms_per_keycode) = Self::mapping(&conn);
        Self {
            conn,
            min_keycode,
            keysyms,
            keysyms_per_keycode,
        }
    }

    /// Reads the keysyms of the keyboard, and how many each keycode has.
    fn mapping(conn: &RustConnection) -> (Vec<u32>, usize) {
        let setup = conn.setup();
        let count = setup.max_keycode - setup.min_keycode + 1;
        let mapping = conn.get_keyboard_mapping(setup.min_keycode, count);
        let mapping = mapping.unwrap().reply().unwrap();
        (mapping.keysyms, usize::from(mapping.keysyms_per_keycode))
    }

    /// Reads the key events received so far into the presses and the keycodes released.
    fn read_events(&self, presses: &mut Vec<(u8, Press)>, releases: &mut Vec<u8>) {
        while let Some(event) = self.conn.poll_for_event().unwrap() {
            match event {
                Event::KeyPress(e) => {
                    let state = e.state & (KeyButMask::SHIFT | KeyButMask::CONTROL);
                    let level = usize::from(state.contains(KeyButMask::SHIFT));
                    let index = usize::from(e.detail - self.min_keycode) * self.keysyms_per_keycode;
                    let keysym = self.keysyms[index + level];
                    presses.push((e.detail, Press { keysym, state }));
                }
                Event::KeyRelease(e) => releases.push(e.detail),
                _ => {}
            }
        }
    }
}

/// Converts a character to its keysym.
fn char_keysym(c: char) -> u32 {
    let keysym = u32::from(c);
    assert_eq!(keysym_to_char(keysym), Some(c));
    keysym
}

#[test]
#[ignore = "takes the input focus of the X11 display"]
fn fakes_strokes_on_the_display() {
    let window = FocusedWindow::new();
    X11Output::new().unwrap().send_keys(&E2E_STROKES).unwrap();

    let (mut presses, mut releases) = (Vec::new(), Vec::new());
    poll_until(|| {
        window.read_events(&mut presses, &mut releases);
        releases.len() >= 8
    });

    let none = KeyButMask::default();
    let expected = [
        (0xFFE1, none),
        (char_keysym('H'), KeyButMask::SHIFT),
        (char_keysym('i'), none),
        (0xFFE1, none),
        (char_keysym('!'), KeyButMask::SHIFT),
        (0xFF0D, none),
        (0xFFE3, none),
        (char_keysym('c'), KeyButMask::CONTROL),
    ]
    .map(|(keysym, state)| Press { keysym, state });
    let mut pressed: Vec<u8> = presses.iter().map(|&(keycode, _)| keycode).collect();
    let presses: Vec<Press> = presses.into_iter().map(|(_, press)| press).collect();
    assert_eq!(presses, expected);
    pressed.sort_unstable();
    releases.sort_unstable();
    assert_eq!(releases, pressed, "every pressed key is released");
}

/// Checks that characters without a key are typed by spare ones, which are empty again afterwards.
#[test]
#[ignore = "takes the input focus of the X11 display"]
fn spare_keys_type_other_characters() {
    let window = FocusedWindow::new();
    let before = window.keysyms.clone();
    let read = || FocusedWindow::mapping(&window.conn).0;
    let text = "aéあ🙂éb";
    let mut output = X11Output::new().unwrap();
    let keys = text.chars().map(|c| (Key::Char(c), Modifiers::empty()));
    let missing = output.send_keys(&keys.collect::<Vec<_>>()).unwrap();
    assert_eq!(missing, []);

    let (mut presses, mut releases) = (Vec::new(), Vec::new());
    let count = text.chars().count();
    poll_until(|| {
        window.read_events(&mut presses, &mut releases);
        releases.len() >= count
    });
    let keysyms = read();
    let symbol = |&(keycode, _): &(u8, Press)| {
        keysyms[usize::from(keycode - window.min_keycode) * window.keysyms_per_keycode]
    };
    let typed = presses.iter().map(symbol).collect::<Vec<_>>();
    let expected = text.chars().map(|c| char_to_keysym(c).unwrap());
    assert_eq!(typed, expected.collect::<Vec<_>>());
    drop(output);
    assert_eq!(read(), before);
}

/// Checks that keys that type no character reach the window by their keysyms, and that those the
/// keyboard lacks are typed by spare keys.
#[test]
#[ignore = "takes the input focus of the X11 display"]
fn keys_without_characters_have_their_keysyms() {
    let window = FocusedWindow::new();
    let keys = [
        Key::F(24),
        Key::Keypad('+'),
        Key::KeypadEnter,
        Key::Henkan,
        Key::HangulHanja,
        Key::AudioMute,
    ];
    let mut output = X11Output::new().unwrap();
    let taps = keys.map(|key| (key, Modifiers::empty()));
    assert_eq!(output.send_keys(&taps).unwrap(), []);

    let (mut presses, mut releases) = (Vec::new(), Vec::new());
    poll_until(|| {
        window.read_events(&mut presses, &mut releases);
        releases.len() >= keys.len()
    });
    let keysyms = FocusedWindow::mapping(&window.conn).0;
    let symbols = |keycode: u8| {
        let first = usize::from(keycode - window.min_keycode) * window.keysyms_per_keycode;
        &keysyms[first..first + window.keysyms_per_keycode]
    };
    assert_eq!(presses.len(), keys.len());
    for (&(keycode, _), key) in presses.iter().zip(keys) {
        let keysym = key.keysym().unwrap();
        assert!(symbols(keycode).contains(&keysym), "{key:?}");
    }
}

/// Checks that a stroke after another client changes the layout types by the new one.
#[test]
#[ignore = "takes the input focus of the X11 display and changes its layout for a moment"]
fn the_layout_is_read_again_once_it_changes() {
    let mut output = X11Output::new().unwrap();
    let set = |layout| {
        let status = std::process::Command::new("setxkbmap").arg(layout).status();
        assert!(status.unwrap().success());
    };
    let code = |output: &X11Output| output.keys.chars[&'z'].0;
    let us = code(&output);
    set("de");
    let changed = poll_until(|| output.set_layout(None).unwrap());
    let de = code(&output);
    let name = layout_name();
    set("us");
    assert!(changed);
    assert_ne!(de, us);
    assert_eq!(name.as_deref(), Some("de"));
    assert!(poll_until(|| output.set_layout(None).unwrap()));
    assert_eq!(code(&output), us);
}
