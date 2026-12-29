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

use super::{X11Output, keysym_to_char};
use crate::output::{
    Output,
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

        let setup = conn.setup();
        let min_keycode = setup.min_keycode;
        let mapping = conn
            .get_keyboard_mapping(min_keycode, setup.max_keycode - min_keycode + 1)
            .unwrap()
            .reply()
            .unwrap();
        Self {
            conn,
            min_keycode,
            keysyms: mapping.keysyms,
            keysyms_per_keycode: usize::from(mapping.keysyms_per_keycode),
        }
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
