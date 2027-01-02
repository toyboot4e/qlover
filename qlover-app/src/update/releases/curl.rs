//! Downloads by the `curl` of the system, which macOS and Windows come with, and which knows their
//! certificates and proxies.

#[cfg(test)]
mod test;

use std::{
    io::{self, Read},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
};

use thiserror::Error;

use crate::system::{hide_console, system_program};

/// Exit code of `curl` for a status of the server that is an error.
const BAD_STATUS: i32 = 22;

/// Seconds to wait for the server to connect or to go on.
const TIMEOUT: &str = "30";

/// Error of a download.
#[derive(Debug, Error)]
pub(crate) enum DownloadError {
    /// `curl` is not there, which some Linux distributions leave out.
    #[error("curl is not installed")]
    NoCurl,
    /// There is no such file.
    #[error("the release has no such file")]
    NotFound,
    /// The server cannot be reached or refuses, as `curl` tells.
    #[error("{0}")]
    Failed(String),
    /// The download cannot be read.
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Returns the `curl` of the system.
fn curl() -> PathBuf {
    system_program("curl")
}

/// Downloads a URL, passing on what it reads from. What `take` returns counts only without an
/// error.
pub(crate) fn get<T>(
    url: &str,
    take: impl FnOnce(&mut dyn Read) -> io::Result<T>,
) -> Result<T, DownloadError> {
    // The tests have a server on this computer.
    let protocol = if url.starts_with("https:") {
        "=https"
    } else {
        "=http"
    };
    let mut command = Command::new(curl());
    // The file `.curlrc` could change what is printed, so `--disable` comes first.
    command
        .args(["--disable", "--fail", "--silent", "--show-error"])
        .args(["--location", "--proto", protocol])
        .args(["--connect-timeout", TIMEOUT])
        .args(["--speed-limit", "1", "--speed-time", TIMEOUT])
        .args(["--", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);
    let mut child = command.spawn().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => DownloadError::NoCurl,
        _ => e.into(),
    })?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    // Read next to the other one, as `curl` waits while either is full.
    let errors = thread::spawn(move || {
        let mut errors = Vec::new();
        stderr.map(|mut stderr| stderr.read_to_end(&mut errors));
        String::from_utf8_lossy(&errors).trim().to_owned()
    });
    let taken = match stdout {
        Some(mut stdout) => take(&mut stdout),
        None => take(&mut io::empty()),
    };
    // `curl` ends once nobody reads what is left, which then is no error of its own.
    let status = child.wait()?;
    let taken = taken?;
    let errors = errors.join().unwrap_or_default();
    if status.success() {
        return Ok(taken);
    }
    if status.code() == Some(BAD_STATUS) && errors.ends_with("404") {
        return Err(DownloadError::NotFound);
    }
    let reason = errors.trim_start_matches("curl: ");
    Err(DownloadError::Failed(reason.to_owned()))
}
