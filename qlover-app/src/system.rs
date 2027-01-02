//! Programs of the system that Qlover runs.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

/// Returns a program that the system comes with, which another one in the path may hide.
pub(crate) fn system_program(name: &str) -> PathBuf {
    match env::var_os("SystemRoot") {
        Some(system) if cfg!(windows) => Path::new(&system)
            .join("System32")
            .join(format!("{name}.exe")),
        _ if cfg!(target_os = "macos") => Path::new("/usr/bin").join(name),
        _ => name.into(),
    }
}

/// Keeps Windows from opening a console for a command.
pub(crate) fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        /// Flag of a process that opens no console, `CREATE_NO_WINDOW`.
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}
