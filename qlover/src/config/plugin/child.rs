//! Commands on plugins that a frontend runs in another process, as `git` prints to the terminal.

use std::{
    io::{self, BufRead, BufReader, Read},
    process::{Command, Stdio},
    thread,
};

use thiserror::Error;

/// Error of [`run_command`].
#[derive(Debug, Error)]
pub enum CommandError {
    /// `git` is not there, which the user has to install.
    #[error("git is not installed")]
    NoGit,
    /// The command failed, with what it printed.
    #[error("{0}")]
    Failed(String),
    /// The command cannot run.
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Function that runs a command as [`run_command`] does, which tests replace.
pub type RunCommand = fn(&str, &str, Option<&str>, &dyn Fn(String)) -> Result<(), CommandError>;

/// Returns what a command of [`run_command`] has done to a plugin or a source once it ends.
pub fn done(command: &str) -> &'static str {
    match command {
        "update" => "updated",
        "uninstall" => "uninstalled",
        "fetch" => "downloaded",
        "unfetch" => "removed",
        _ => "installed",
    }
}

/// Keeps Windows from opening a console for a command of the GUI, which has none.
///
/// What the command runs then shares a hidden one.
fn hide_console(command: &mut Command) {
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

/// Returns whether `git` runs.
///
/// On macOS, a program that offers to install it may be in its place.
fn has_git() -> bool {
    let mut git = Command::new("git");
    git.arg("--version").stdin(Stdio::null());
    hide_console(&mut git);
    git.output().is_ok_and(|output| output.status.success())
}

/// Runs a command of `qlover plugin` with this program, passing on each line that it prints.
///
/// It is `install`, `reinstall`, `update` or `uninstall`, on the URL or the name of a plugin, or
/// `fetch` or `unfetch` on its folder and a source. An empty name is that of all plugins. It
/// returns once the command is done, which can take minutes.
///
/// # Errors
///
/// Returns a [`CommandError`] if the command cannot run or fails.
pub fn run_command(
    command: &str,
    target: &str,
    source: Option<&str>,
    print: &dyn Fn(String),
) -> Result<(), CommandError> {
    let mut process = Command::new(std::env::current_exe()?);
    hide_console(&mut process);
    let mut child = process
        .args(["plugin", command])
        .args(Some(target).filter(|target| !target.is_empty()))
        .args(source)
        // The user does not see a terminal that git would ask for a password in.
        .env("GIT_TERMINAL_PROMPT", "0")
        // `ssh` would ask for a passphrase in the terminal, which the TUI reads keys from.
        .env("SSH_ASKPASS_REQUIRE", "force")
        // A download that stalls would go on forever: these are bytes per second, and seconds.
        .env("GIT_HTTP_LOW_SPEED_LIMIT", "1")
        .env("GIT_HTTP_LOW_SPEED_TIME", "30")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    // The command waits while either pipe is full, so both are read at the same time.
    let errors = thread::spawn(move || {
        let mut errors = Vec::new();
        stderr.map(|mut stderr| stderr.read_to_end(&mut errors));
        String::from_utf8_lossy(&errors).trim().to_owned()
    });
    for line in stdout.into_iter().flat_map(|s| BufReader::new(s).lines()) {
        print(line?);
    }
    let errors = errors.join().unwrap_or_default();
    if !child.wait()?.success() {
        return Err(if has_git() {
            CommandError::Failed(errors)
        } else {
            CommandError::NoGit
        });
    }
    errors.lines().for_each(|line| print(line.to_owned()));
    Ok(())
}
