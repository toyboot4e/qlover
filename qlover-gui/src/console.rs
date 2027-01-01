//! Console that Windows opens for the program if no terminal starts it.

#![expect(unsafe_code, reason = "consoles need the Win32 API")]

use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};

/// Closes the console if this program is the only one in it, and leaves that of a terminal open.
///
/// Since Windows 11 24H2, the manifest of the program keeps it from opening at all.
pub(crate) fn close_own() {
    let mut processes = [0; 2];
    // SAFETY: the length is that of the list.
    let count = unsafe { GetConsoleProcessList(processes.as_mut_ptr(), processes.len() as u32) };
    if count == 1 {
        // SAFETY: it has no requirements.
        unsafe { FreeConsole() };
    }
}
