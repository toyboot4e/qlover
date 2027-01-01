use core_foundation::{
    array::{CFArray, CFArrayRef},
    dictionary::{CFDictionary, CFDictionaryRef},
    string::CFString,
};
use core_graphics::event::KeyCode;

use super::*;

unsafe extern "C" {
    /// Property of an input source that has its name.
    static kTISPropertyInputSourceID: CFStringRef;

    /// Returns the input sources with some properties, also those that are not enabled.
    fn TISCreateInputSourceList(properties: CFDictionaryRef, all: u8) -> CFArrayRef;
}

/// Reads the keys of layouts that macOS comes with, whatever the one in use.
fn keys(names: &[&str]) -> Keys {
    let mut keys = Keys::default();
    for name in names {
        // SAFETY: the constant is a string that the framework never frees.
        let key = unsafe { CFString::wrap_under_get_rule(kTISPropertyInputSourceID) };
        let id = CFString::new(&format!("com.apple.keylayout.{name}"));
        let filter = CFDictionary::from_CFType_pairs(&[(key, id)]);
        // SAFETY: the dictionary has the types that the function takes, and the array is owned.
        let sources = unsafe {
            let sources = TISCreateInputSourceList(filter.as_concrete_TypeRef(), 1);
            CFArray::<CFType>::wrap_under_create_rule(sources)
        };
        keys.add(&sources.get(0).expect("macOS has the layout"));
    }
    keys
}

#[test]
fn keys_are_those_of_the_layout() {
    let (plain, shift) = (false, true);
    for (names, c, command, expected) in [
        (&["US"][..], 'a', true, Some((KeyCode::ANSI_A, plain))),
        (&["French"], 'a', true, Some((KeyCode::ANSI_Q, plain))),
        (&["French"], '1', false, Some((KeyCode::ANSI_1, shift))),
        (&["French"], 'é', false, Some((KeyCode::ANSI_2, plain))),
        (&["German"], 'z', true, Some((KeyCode::ANSI_Y, plain))),
        // It is a dead key there.
        (&["French"], '^', false, None),
        // It is the US layout with Command only.
        (
            &["DVORAK-QWERTYCMD"],
            's',
            false,
            Some((KeyCode::ANSI_SEMICOLON, plain)),
        ),
        (
            &["DVORAK-QWERTYCMD"],
            's',
            true,
            Some((KeyCode::ANSI_S, plain)),
        ),
        (&["Russian"], 'c', false, None),
        (&["Russian"], 'c', true, Some((KeyCode::ANSI_C, plain))),
        (
            &["Russian", "US"],
            'c',
            false,
            Some((KeyCode::ANSI_C, plain)),
        ),
    ] {
        assert_eq!(keys(names).get(c, command), expected, "{c} on {names:?}");
    }
}

/// Checks that a thread without an answer of the main one goes on, after waiting only once.
#[test]
fn a_busy_main_thread_is_waited_for_once() {
    let mut reader = LayoutReader::default();
    // The main thread of the tests waits for them.
    assert_eq!(reader.keys().get('a', false), None);
    assert!(reader.pending.is_some());
    let start = std::time::Instant::now();
    reader.keys();
    assert!(start.elapsed() < READ_TIME);
}
