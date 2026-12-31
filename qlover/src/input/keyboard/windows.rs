//! Captures the keyboard with a low-level keyboard hook.

#![expect(unsafe_code, reason = "keyboard hooks need the Win32 API")]

use std::{
    cell::RefCell,
    io, ptr,
    sync::{Arc, mpsc},
};

use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP,
            MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
            SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
        },
    },
};

use super::{CaptureError, KeyFilter, Modes, index_of_scan_code};
use crate::input::{DeviceInfo, DeviceLink, link::EventSender};

/// Milliseconds between checks for whether the [`DeviceLink`] is gone.
const CHECK_INTERVAL_MS: u32 = 200;

/// State of the hook, which Windows calls on the thread that set it.
struct Hook {
    /// Sends the steno keys held.
    events: EventSender,
    /// How to treat the keys.
    modes: Arc<Modes>,
    /// Tells strokes from typing.
    filter: KeyFilter,
}

thread_local! {
    /// State of the hook of the thread, if it has one.
    static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
}

/// Starts the hook on a thread of its own.
pub(super) fn capture(modes: Arc<Modes>) -> Result<DeviceLink, CaptureError> {
    let (ready, started) = mpsc::channel();
    let link = DeviceLink::spawn(DeviceInfo::keyboard(), move |events| {
        run(events, modes, &ready);
        Ok::<_, CaptureError>(())
    });
    match started.recv() {
        Ok(Ok(())) => Ok(link),
        Ok(Err(e)) => Err(CaptureError::Refused(io::Error::to_string(&e))),
        Err(e) => Err(CaptureError::Refused(e.to_string())),
    }
}

/// Runs the hook until the [`DeviceLink`] is gone, telling first whether it could start.
fn run(events: &EventSender, modes: Arc<Modes>, ready: &mpsc::Sender<io::Result<()>>) {
    HOOK.set(Some(Hook {
        events: events.clone(),
        modes,
        filter: KeyFilter::default(),
    }));
    // SAFETY: the callback lives as long as the program, and a null name is its own module.
    let hook = unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_hook),
            GetModuleHandleW(ptr::null()),
            0,
        )
    };
    if hook.is_null() {
        let _ = ready.send(Err(io::Error::last_os_error()));
        return;
    }
    let _ = ready.send(Ok(()));
    let mut message = MSG::default();
    while events.is_alive() {
        // SAFETY: there are no handles to wait for, and the message is valid to write to. Windows
        // calls the hook while the thread waits for messages.
        unsafe {
            MsgWaitForMultipleObjects(0, ptr::null(), 0, CHECK_INTERVAL_MS, QS_ALLINPUT);
            while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {}
        }
    }
    // SAFETY: the hook was set above.
    unsafe { UnhookWindowsHookEx(hook) };
}

/// Returns whether a modifier is held that makes a key a shortcut or plain typing.
fn is_modified() -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        // SAFETY: the function only reads its argument. The sign bit tells whether the key is down.
        .any(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
}

/// Takes in a key event, returning a value other than 0 to keep it from other applications.
unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows passes a pointer to this structure with the code.
        let key = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        // Keys typed by programs such as qlover are injected. Extended keys share the scan codes of
        // others, as the slash of the numeric keypad does.
        if key.flags & (LLKHF_INJECTED | LLKHF_EXTENDED) == 0 && !handle(key) {
            return 1;
        }
    }
    // SAFETY: the arguments are those of the hook.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

/// Sends the steno keys that a key event changes, and returns whether to pass it on.
fn handle(key: &KBDLLHOOKSTRUCT) -> bool {
    let Some(index) = u16::try_from(key.scanCode)
        .ok()
        .and_then(index_of_scan_code)
    else {
        return true;
    };
    HOOK.with_borrow_mut(|hook| {
        let Some(hook) = hook else {
            return true;
        };
        let press = key.flags & LLKHF_UP == 0;
        let modified = is_modified();
        let filtered = hook.filter.key_in(&hook.modes, index, press, modified);
        if let Some(event) = filtered.event() {
            hook.events.send(event);
        }
        filtered.pass
    })
}
