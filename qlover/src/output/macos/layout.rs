//! Keys of the current keyboard layout, by Text Input Source Services.

#![expect(unsafe_code, reason = "reading the layout needs the Carbon API")]

#[cfg(test)]
mod test;

use std::{
    collections::HashMap,
    ffi::c_void,
    ptr,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    data::{CFData, CFDataRef},
    string::{CFString, CFStringRef},
};
use core_graphics::event::CGKeyCode;

/// Time to wait for the main thread to read the layout.
const READ_TIME: Duration = Duration::from_millis(200);

/// Action of [`UCKeyTranslate`] for a key that goes down.
const KEY_DOWN: u16 = 0;

/// Bit of Command in the modifiers of [`UCKeyTranslate`].
const COMMAND: u32 = 1;

/// Bit of shift in the modifiers of [`UCKeyTranslate`].
const SHIFT: u32 = 2;

/// Queue of the system that runs functions on threads.
#[repr(C)]
struct DispatchQueue {
    /// Keeps the type opaque.
    _opaque: [u8; 0],
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    /// Property of an input source that has the data of its layout.
    static kTISPropertyUnicodeKeyLayoutData: CFStringRef;

    /// Property of an input source that has its name.
    static kTISPropertyInputSourceID: CFStringRef;

    /// Returns the layout in use, also under an input method.
    fn TISCopyCurrentKeyboardLayoutInputSource() -> CFTypeRef;

    /// Returns the last layout in use that types ASCII.
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> CFTypeRef;

    /// Returns a property of an input source, which owns it.
    fn TISGetInputSourceProperty(source: CFTypeRef, key: CFStringRef) -> *const c_void;

    /// Returns the type of the keyboard used last.
    fn LMGetKbdType() -> u8;

    /// Translates a key to what it types.
    fn UCKeyTranslate(
        layout: *const u8,
        keycode: u16,
        action: u16,
        modifiers: u32,
        keyboard_type: u32,
        options: u32,
        dead_key_state: *mut u32,
        max_len: usize,
        len: *mut usize,
        text: *mut u16,
    ) -> i32;
}

unsafe extern "C" {
    /// Queue that the main thread runs.
    static _dispatch_main_q: DispatchQueue;

    /// Has a queue call a function with a context, without waiting for it.
    fn dispatch_async_f(
        queue: *const DispatchQueue,
        context: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
    );

    /// Returns whether the thread is the main one.
    safe fn pthread_main_np() -> i32;
}

/// Key of each character, and whether it needs shift.
type CharKeys = HashMap<char, (CGKeyCode, bool)>;

/// Keys of a keyboard layout.
#[derive(Debug, Clone, Default)]
pub(super) struct Keys {
    /// Keys without Command.
    plain: CharKeys,
    /// Keys with Command, for which some layouts switch to another one.
    command: CharKeys,
}

impl Keys {
    /// Reads the keys of the layout in use, and for the characters that it lacks, those of the last
    /// one that types ASCII.
    ///
    /// The system wants this to run on the main thread.
    fn read() -> Self {
        let mut keys = Self::default();
        // SAFETY: the functions take nothing, and the caller owns what they return.
        let sources = unsafe {
            [
                TISCopyCurrentKeyboardLayoutInputSource(),
                TISCopyCurrentASCIICapableKeyboardLayoutInputSource(),
            ]
        };
        for source in sources.into_iter().filter(|source| !source.is_null()) {
            // SAFETY: the source is not null, and owned.
            let source = unsafe { CFType::wrap_under_create_rule(source) };
            keys.add(&source);
        }
        keys
    }

    /// Adds the keys of the characters that an input source types and that have none yet.
    pub(super) fn add(&mut self, source: &CFType) {
        // SAFETY: the source is a live input source, and the property is a constant.
        let data = unsafe {
            TISGetInputSourceProperty(source.as_CFTypeRef(), kTISPropertyUnicodeKeyLayoutData)
        };
        if data.is_null() {
            return;
        }
        // SAFETY: the property is data that the source owns.
        let data = unsafe { CFData::wrap_under_get_rule(data as CFDataRef) };
        add_chars(&mut self.plain, &data, 0);
        add_chars(&mut self.command, &data, COMMAND);
    }

    /// Looks up the key that types a character, and whether it needs shift.
    pub(super) fn get(&self, c: char, with_command: bool) -> Option<(CGKeyCode, bool)> {
        let command = self.command.get(&c).filter(|_| with_command);
        command.or_else(|| self.plain.get(&c)).copied()
    }
}

/// Adds the keys of the characters that the data of a layout has with some modifiers held.
fn add_chars(keys: &mut CharKeys, layout: &CFData, modifiers: u32) {
    for shift in [false, true] {
        let modifiers = modifiers | if shift { SHIFT } else { 0 };
        for keycode in (0..128).filter(|&keycode| !is_keypad(keycode)) {
            if let Some(c) = char_of(layout, keycode, modifiers) {
                keys.entry(c).or_insert((keycode, shift));
            }
        }
    }
}

/// Returns whether a key is of the keypad, which many keyboards lack.
fn is_keypad(keycode: CGKeyCode) -> bool {
    matches!(keycode, 0x41..=0x5C | 0x5F)
}

/// Returns the character that a key types, or `None` if it types none at once, as a dead key.
fn char_of(layout: &CFData, keycode: CGKeyCode, modifiers: u32) -> Option<char> {
    let (mut dead_key_state, mut len, mut text) = (0, 0, [0; 4]);
    // SAFETY: the data is that of a layout, and the text has room for the length.
    let status = unsafe {
        UCKeyTranslate(
            layout.bytes().as_ptr(),
            keycode,
            KEY_DOWN,
            modifiers,
            LMGetKbdType().into(),
            0,
            &mut dead_key_state,
            text.len(),
            &mut len,
            text.as_mut_ptr(),
        )
    };
    if status != 0 || dead_key_state != 0 {
        return None;
    }
    let mut chars = char::decode_utf16(text.iter().copied().take(len));
    let c = chars.next()?.ok()?;
    (chars.next().is_none() && !c.is_control()).then_some(c)
}

/// Returns the name of the layout in use, or `None` on a thread other than the main one.
pub(super) fn name() -> Option<String> {
    if pthread_main_np() == 0 {
        return None;
    }
    // SAFETY: the function takes nothing, and the caller owns what it returns.
    let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() };
    if source.is_null() {
        return None;
    }
    // SAFETY: the source is not null, and owned.
    let source = unsafe { CFType::wrap_under_create_rule(source) };
    // SAFETY: the source is a live input source, and the property is a constant.
    let name =
        unsafe { TISGetInputSourceProperty(source.as_CFTypeRef(), kTISPropertyInputSourceID) };
    if name.is_null() {
        return None;
    }
    // SAFETY: the property is a string that the source owns.
    let name = unsafe { CFString::wrap_under_get_rule(name as CFStringRef) };
    Some(name.to_string())
}

/// Reads the layout in use from any thread.
#[derive(Debug, Default)]
pub(super) struct LayoutReader {
    /// Keys read last.
    keys: Keys,
    /// Keys that the main thread has yet to read.
    pending: Option<Receiver<Keys>>,
}

impl LayoutReader {
    /// Returns the keys of the layout in use, or those read last if the main thread is busy.
    pub(super) fn keys(&mut self) -> &Keys {
        if pthread_main_np() != 0 {
            self.keys = Keys::read();
            return &self.keys;
        }
        // A main thread that did not answer in time may never do, so this waits for it only once.
        let (receiver, wait) = match self.pending.take() {
            Some(receiver) => (receiver, Duration::ZERO),
            None => (read_on_main_thread(), READ_TIME),
        };
        match receiver.recv_timeout(wait) {
            Ok(keys) => self.keys = keys,
            Err(mpsc::RecvTimeoutError::Timeout) => self.pending = Some(receiver),
            Err(mpsc::RecvTimeoutError::Disconnected) => {}
        }
        &self.keys
    }
}

/// Has the main thread read the layout in use.
fn read_on_main_thread() -> Receiver<Keys> {
    /// Sends the keys to the sender that the context is.
    unsafe extern "C" fn read(context: *mut c_void) {
        // SAFETY: the context is the sender below, which only this call takes.
        let sender = unsafe { Box::from_raw(context.cast::<Sender<Keys>>()) };
        // An error only tells that the backend is gone.
        let _ = sender.send(Keys::read());
    }
    let (sender, receiver) = mpsc::channel::<Keys>();
    let context = Box::into_raw(Box::new(sender));
    // SAFETY: the queue lives forever, and the function takes the context that it is given.
    unsafe { dispatch_async_f(ptr::addr_of!(_dispatch_main_q), context.cast(), read) };
    receiver
}
