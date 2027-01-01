//! End-to-end tests of the input sent and of the keyboard layouts that it goes by.
//!
//! A low-level keyboard hook catches the input. It swallows every injected event while it runs, so
//! that nothing reaches the focused window.

use std::{
    ptr,
    sync::{Mutex, mpsc},
    thread,
};

use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::{
            ActivateKeyboardLayout, GetKeyboardLayoutList, KLF_NOTELLSHELL, LoadKeyboardLayoutW,
            UnloadKeyboardLayout, VK_DELETE, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN,
            VK_OEM_2, VK_OEM_4, VK_PACKET, VK_RETURN,
        },
        WindowsAndMessaging::{
            CallNextHookEx, CreateWindowExW, DestroyWindow, GetMessageW, HC_ACTION, HWND_MESSAGE,
            KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLKHF_UP, PM_NOREMOVE, PeekMessageW,
            PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_QUIT,
        },
    },
};

use super::{HKL, HWND, Level, WinKey, WindowsOutput, layout_of, typing_key, virtual_key};
use crate::output::{
    Key, Modifiers, Output,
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

/// Key down and key up of each UTF-16 code unit of a character sent as Unicode input.
fn tap_unicode(c: char) -> Vec<Caught> {
    let mut buf = [0; 2];
    let units = &*c.encode_utf16(&mut buf);
    [true, false]
        .iter()
        .flat_map(|&down| {
            units
                .iter()
                .map(move |&u| Caught::Unicode(u32::from(u), down))
        })
        .collect()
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

#[test]
#[ignore = "sends input to the desktop"]
fn sends_any_script_and_modifiers() {
    let text = "éß—Яあ漢한ע😀👍🏽";
    let (ctrl, shift) = (Modifiers::CTRL, Modifiers::SHIFT);
    let all = ctrl | shift | Modifiers::ALT | Modifiers::SUPER;
    let mut strokes = text
        .chars()
        .map(|c| (Key::Char(c), Modifiers::empty()))
        .collect::<Vec<_>>();
    strokes.extend([(Key::Left, ctrl | shift), (Key::Delete, all)]);

    let hook = Hook::install();
    WindowsOutput::new().send_keys(&strokes).unwrap();
    let expected = text.chars().flat_map(tap_unicode).collect::<Vec<_>>();
    let n = expected.len();
    poll_until(|| CAUGHT.lock().unwrap().len() >= n + 12);
    drop(hook);

    let caught = CAUGHT.lock().unwrap();
    assert_eq!(caught[..n], expected);
    // The order of the modifiers does not matter, but what is held with each key does.
    let mut held = std::collections::BTreeSet::new();
    let mut taps = Vec::new();
    for event in &caught[n..] {
        let &Caught::Virtual(vk, down) = event else {
            panic!("{event:?}");
        };
        let vk = u16::try_from(vk).unwrap();
        if [VK_LCONTROL, VK_LSHIFT, VK_LMENU, VK_LWIN].contains(&vk) {
            assert!(if down {
                held.insert(vk)
            } else {
                held.remove(&vk)
            });
        } else if down {
            taps.push((vk, held.clone()));
        }
    }
    assert!(held.is_empty(), "still held: {held:?}");
    assert_eq!(
        taps,
        [
            (VK_LEFT, [VK_LCONTROL, VK_LSHIFT].into()),
            (
                VK_DELETE,
                [VK_LCONTROL, VK_LSHIFT, VK_LMENU, VK_LWIN].into()
            ),
        ]
    );
}

/// Keyboard layout that Windows comes with, unloaded when dropped unless the user has it.
struct Layout {
    /// Handle of the layout.
    handle: HKL,
    /// Whether it was loaded before.
    was_loaded: bool,
}

impl Layout {
    /// Loads a layout by its identifier, such as `00000407` for German.
    fn load(id: &str) -> Self {
        let mut before = [ptr::null_mut(); 64];
        // SAFETY: the function writes at most as many handles as the array has.
        let n = unsafe { GetKeyboardLayoutList(64, before.as_mut_ptr()) };
        let id = id.encode_utf16().chain([0]).collect::<Vec<_>>();
        // SAFETY: the identifier ends with a null character.
        let handle = unsafe { LoadKeyboardLayoutW(id.as_ptr(), KLF_NOTELLSHELL) };
        assert!(!handle.is_null(), "LoadKeyboardLayoutW failed");
        let was_loaded = before[..usize::try_from(n).unwrap()].contains(&handle);
        Self { handle, was_loaded }
    }
}

impl Drop for Layout {
    fn drop(&mut self) {
        if !self.was_loaded {
            // SAFETY: the handle is that of a loaded layout.
            unsafe { UnloadKeyboardLayout(self.handle) };
        }
    }
}

#[test]
#[ignore = "loads keyboard layouts"]
fn keys_are_those_of_the_layout() {
    let (plain, shift) = (Level::PLAIN, Level::SHIFT);
    for (name, id, keys) in [
        (
            "US",
            "00000409",
            &[
                ('a', Some((u16::from(b'A'), plain))),
                ('A', Some((u16::from(b'A'), shift))),
                ('/', Some((VK_OEM_2, plain))),
                ('@', Some((u16::from(b'2'), shift))),
                ('é', None),
                ('😀', None),
            ][..],
        ),
        (
            "German",
            "00000407",
            &[
                ('z', Some((u16::from(b'Z'), plain))),
                ('/', Some((u16::from(b'7'), shift))),
                ('ß', Some((VK_OEM_4, plain))),
                // It needs the right Alt key.
                ('@', None),
            ],
        ),
        (
            "French",
            "0000040c",
            &[
                ('1', Some((u16::from(b'1'), shift))),
                ('é', Some((u16::from(b'2'), plain))),
                ('@', None),
            ],
        ),
    ] {
        let layout = Layout::load(id);
        for &(c, key) in keys {
            let expected = key.map(|(vk, level)| (WinKey::Virtual(vk), level));
            assert_eq!(virtual_key(c, layout.handle), expected, "{c} on {name}");
        }
    }

    // Each key types its character, and the others are sent as Unicode input.
    for (name, id, others) in [
        ("US", "00000409", ""),
        ("British", "00000809", ""),
        ("German", "00000407", "^`´"),
        ("French", "0000040c", "^¨"),
        ("Spanish", "0000040a", "^`¨´"),
        ("Swiss German", "00000807", "^`¨ÀÄÈÉÖÜ"),
        ("Dvorak", "00010409", ""),
        ("Russian", "00000419", ""),
        ("Greek", "00000408", "¨΄"),
        ("Polish", "00000415", "~"),
        ("Japanese", "00000411", ""),
        ("Korean", "00000412", ""),
    ] {
        let layout = Layout::load(id);
        let chars = ('!'..='\u{4ff}').filter(|&c| virtual_key(c, layout.handle).is_some());
        let (typed, refused) =
            chars.partition::<String, _>(|&c| typing_key(c, layout.handle).is_some());
        assert_eq!(refused, others, "{name}");
        assert!(typed.chars().count() > 40, "{name} only has {typed}");
    }
}

/// Checks that a window of another thread is asked for its layout, as the threads of qlover keep
/// their own.
#[test]
#[ignore = "loads a keyboard layout"]
fn the_layout_is_that_of_the_window() {
    let (to_test, window) = mpsc::channel();
    let (done, wait) = mpsc::channel::<()>();
    let thread = thread::spawn(move || {
        // No other test loads Italian, as they run at once and unload their layouts.
        let italian = Layout::load("00000410");
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        // SAFETY: the class name ends with a null character, and the window is destroyed by the
        // thread that created it.
        unsafe {
            let before = ActivateKeyboardLayout(italian.handle, 0);
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            to_test
                .send((window as usize, italian.handle as usize))
                .unwrap();
            let _ = wait.recv();
            DestroyWindow(window);
            ActivateKeyboardLayout(before, 0);
        }
    });
    let (window, italian) = window.recv().unwrap();
    assert_ne!(window, 0, "CreateWindowExW failed");
    let found = layout_of(window as HWND);
    let own = layout_of(ptr::null_mut());
    drop(done);
    thread.join().unwrap();
    assert_ne!(own as usize, italian, "this thread has the layout too");
    assert_eq!(found as usize, italian);
}
