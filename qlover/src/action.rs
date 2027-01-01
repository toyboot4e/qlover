//! Actions that `{@name}` does: keys to tap, or a program to run.
//!
//! The configuration and the plugin of the system name them, as [`ActionConfig`] reads them.
//!
//! [`ActionConfig`]: crate::config::action::ActionConfig

#[cfg(test)]
mod test;

use std::collections::HashMap;

use crate::output::{Key, Modifiers};

/// What an action does on this platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Taps keys, as a key combination does.
    Keys(Vec<(Key, Modifiers)>),
    /// Runs a program with its arguments, without a shell.
    Run(Vec<String>),
}

/// Actions by their names.
pub type Actions = HashMap<String, Action>;

/// Runs a program with its arguments and waits until it ends, for at most a second, so that the
/// keys after it reach what it changed.
///
/// A program that takes longer goes on by itself. It is found on `PATH` and gets no shell, whose
/// start would slow every action.
///
/// # Errors
///
/// Returns an error if the program does not start.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn run(program: &str, args: &[String]) -> std::io::Result<()> {
    use std::{
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    const TIMEOUT: Duration = Duration::from_secs(1);
    const POLL: Duration = Duration::from_millis(5);

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    while start.elapsed() < TIMEOUT {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                log::warn!("{program} of an action ended with {status}");
            }
            return Ok(());
        }
        thread::sleep(POLL);
    }
    log::warn!("{program} of an action still runs after {TIMEOUT:?}; typing goes on");
    // Someone has to wait for it, or it stays a zombie once it ends.
    thread::spawn(move || child.wait());
    Ok(())
}
