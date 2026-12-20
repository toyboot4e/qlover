//! End-to-end test that sends input and catches it with a low-level keyboard hook.
//!
//! The hook swallows every injected event while it runs, so that nothing reaches the focused
//! window.

use std::{
    ptr,
    sync::{Mutex, mpsc},
    thread,
};

use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::{VK_LCONTROL, VK_PACKET, VK_RETURN},
        WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLKHF_UP,
            PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
            WH_KEYBOARD_LL, WM_QUIT,
        },
    },
};

use super::WindowsOutput;
use crate::output::{
    Output,
    test::{E2E_STROKES, poll_until},
};

/// Injected keyboard event caught by the hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Caught {
    /// Virtual key going down or up.
    Virtual(u32, bool),
    /// UTF-16 code unit sent as Unicode input, going down or up.
    Unicode(u32, bool),
}

/// Events that [`hook`] caught.
static CAUGHT: Mutex<Vec<Caught>> = Mutex::new(Vec::new());

/// Records and swallows injected keyboard events.
unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for `HC_ACTION`, `lparam` points to the event of a low-level keyboard hook.
        let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if event.flags & LLKHF_INJECTED != 0 {
            let down = event.flags & LLKHF_UP == 0;
            let caught = if event.vkCode == u32::from(VK_PACKET) {
                Caught::Unicode(event.scanCode, down)
            } else {
                Caught::Virtual(event.vkCode, down)
            };
            CAUGHT.lock().unwrap().push(caught);
            return 1;
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

/// Runs [`hook`] on a thread of its own until dropped, as the hook runs in the message loop of the
/// thread that installs it.
struct Hook {
    /// Thread that installed the hook.
    thread_id: u32,
    /// Handle of that thread.
    thread: Option<thread::JoinHandle<()>>,
}

impl Hook {
    /// Installs the hook and waits until it runs.
    fn install() -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            // SAFETY: `hook` matches `HOOKPROC`, and the module is this executable.
            let handle = unsafe {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(ptr::null()), 0)
            };
            assert!(!handle.is_null(), "SetWindowsHookExW failed");
            // SAFETY: the message is written to a local. Peeking creates the message queue, so that
            // `WM_QUIT` can be posted to this thread.
            unsafe {
                let mut msg = std::mem::zeroed();
                PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
            }
            // SAFETY: reads the ID of the current thread.
            tx.send(unsafe { GetCurrentThreadId() }).unwrap();
            // SAFETY: the message is written to a local, and the hook is removed once.
            unsafe {
                let mut msg = std::mem::zeroed();
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {}
                UnhookWindowsHookEx(handle);
            }
        });
        let thread_id = rx.recv().expect("the hook thread panicked");
        Self {
            thread_id,
            thread: Some(thread),
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: the thread has a message queue, created before its ID was sent.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Key down and key up of a virtual key.
fn tap_virtual(vk: u16) -> [Caught; 2] {
    [true, false].map(|down| Caught::Virtual(u32::from(vk), down))
}

/// Key down and key up of a character sent as Unicode input.
fn tap_unicode(c: char) -> [Caught; 2] {
    [true, false].map(|down| Caught::Unicode(u32::from(c), down))
}

#[test]
#[ignore = "sends input to the desktop"]
fn sends_strokes_to_the_desktop() {
    let hook = Hook::install();
    WindowsOutput::new().send_keys(&E2E_STROKES).unwrap();
    poll_until(|| CAUGHT.lock().unwrap().len() >= 12);
    drop(hook);

    // The hook reports the generic `VK_CONTROL` that the backend sends as the left key.
    let ctrl = u32::from(VK_LCONTROL);
    let expected = [
        &tap_unicode('H')[..],
        &tap_unicode('i'),
        &tap_unicode('!'),
        &tap_virtual(VK_RETURN),
        &[Caught::Virtual(ctrl, true)],
        &tap_virtual(u16::from(b'C')),
        &[Caught::Virtual(ctrl, false)],
    ]
    .concat();
    assert_eq!(*CAUGHT.lock().unwrap(), expected);
}
