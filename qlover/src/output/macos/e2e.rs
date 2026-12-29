//! End-to-end test that posts events and catches them with an event tap.
//!
//! The tap drops every keyboard event while it runs, so that nothing reaches the focused
//! application even if the test misreads its own events. It needs the Accessibility permission.

#![expect(
    unsafe_code,
    reason = "reading the caught events needs foreign functions"
)]

use std::{cell::RefCell, ffi::c_ulong, time::Duration};

use core_foundation::runloop::{CFRunLoop, kCFRunLoopDefaultMode};
use core_graphics::{
    event::{
        CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions,
        CGEventTapPlacement, CGEventType, CGKeyCode, CallbackResult, EventField, KeyCode,
    },
    sys::CGEventRef,
};
use foreign_types::ForeignType;

use super::{MacOutput, UNICODE_CARRIER};
use crate::output::{
    Output,
    test::{E2E_STROKES, poll_until},
};

unsafe extern "C" {
    fn CGEventKeyboardGetUnicodeString(
        event: CGEventRef,
        max_len: c_ulong,
        actual_len: *mut c_ulong,
        buf: *mut u16,
    );
}

/// Keyboard event caught by the tap.
#[derive(Debug, PartialEq, Eq)]
struct Caught {
    /// Virtual keycode.
    keycode: CGKeyCode,
    /// Whether the key went down.
    down: bool,
    /// Modifier flags, without the flags that do not name a modifier.
    flags: CGEventFlags,
    /// Unicode string that the event types, if it is the carrier of one.
    text: Option<String>,
}

impl Caught {
    /// Reads a [`Caught`] from a [`CGEvent`].
    fn new(event: &CGEvent) -> Self {
        let modifiers = CGEventFlags::CGEventFlagControl
            | CGEventFlags::CGEventFlagAlternate
            | CGEventFlags::CGEventFlagShift
            | CGEventFlags::CGEventFlagCommand;
        let keycode =
            CGKeyCode::try_from(event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE))
                .expect("keycodes fit in u16");
        // Other keys carry the string that the layout gives them, which this test does not check.
        let text = (keycode == UNICODE_CARRIER).then(|| {
            let mut buf = [0; 8];
            let mut len = 0;
            // SAFETY: the buffer holds `buf.len()` units and the event is a live keyboard event.
            unsafe {
                CGEventKeyboardGetUnicodeString(
                    event.as_ptr(),
                    buf.len() as c_ulong,
                    &mut len,
                    buf.as_mut_ptr(),
                );
            }
            String::from_utf16_lossy(&buf[..len as usize])
        });
        Self {
            keycode,
            down: matches!(event.get_type(), CGEventType::KeyDown),
            flags: event.get_flags() & modifiers,
            text,
        }
    }
}

/// Key down and key up of a keycode.
fn tap(keycode: CGKeyCode, flags: CGEventFlags, text: Option<&str>) -> [Caught; 2] {
    [true, false].map(|down| Caught {
        keycode,
        down,
        flags,
        text: text.map(str::to_owned),
    })
}

#[test]
#[ignore = "posts keyboard events to the session and needs the Accessibility permission"]
fn posts_strokes_to_the_session() {
    let pid = i64::from(std::process::id());
    let caught = RefCell::new(Vec::new());
    let mut output = MacOutput::new().unwrap();

    CGEventTap::with_enabled(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![CGEventType::KeyDown, CGEventType::KeyUp],
        |_proxy, _type, event| {
            if event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID) == pid {
                caught.borrow_mut().push(Caught::new(event));
            }
            CallbackResult::Drop
        },
        || {
            output.send_keys(&E2E_STROKES).unwrap();
            poll_until(|| {
                // SAFETY: CoreFoundation initializes the mode constant before any code runs.
                CFRunLoop::run_in_mode(
                    unsafe { kCFRunLoopDefaultMode },
                    Duration::from_millis(10),
                    false,
                );
                caught.borrow().len() >= 10
            });
        },
    )
    .expect("creating the event tap needs the Accessibility permission");

    let none = CGEventFlags::CGEventFlagNull;
    let expected = [
        tap(UNICODE_CARRIER, none, Some("H")),
        tap(UNICODE_CARRIER, none, Some("i")),
        tap(UNICODE_CARRIER, none, Some("!")),
        tap(KeyCode::RETURN, none, None),
        tap(KeyCode::ANSI_C, CGEventFlags::CGEventFlagControl, None),
    ];
    assert_eq!(
        caught.into_inner(),
        expected.into_iter().flatten().collect::<Vec<_>>()
    );
}
