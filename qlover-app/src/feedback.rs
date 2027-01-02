//! Sends the feedback of users to the server in `feedback/`.

#[cfg(test)]
mod test;

use std::{
    env,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
};

use qlover_gui::{Feedback, SendError};

use crate::system::{hide_console, system_program};

/// URL of the server. Released versions go on sending to it, so it cannot change.
const SERVER: &str = "https://qlover-feedback.toyboot4e.workers.dev/";

/// Environment variable with the URL that debug builds take for [`SERVER`].
const FAKE_SERVER: &str = "QLOVER_FAKE_FEEDBACK";

/// Seconds that sending may take.
const TIMEOUT: &str = "30";

/// Returns what sends feedback to the server.
pub(crate) fn feedback() -> Feedback {
    let fake = env::var(FAKE_SERVER)
        .ok()
        .filter(|_| cfg!(debug_assertions));
    let url = fake.unwrap_or_else(|| SERVER.to_owned());
    Feedback {
        send: Arc::new(move |body| send(&url, body)),
        diagnose: Arc::new(diagnose),
    }
}

/// Sends a body of JSON by the `curl` of the system, which knows its certificates and proxies.
fn send(url: &str, body: &str) -> Result<(), SendError> {
    // The tests have a server on this computer.
    let protocol = if url.starts_with("https:") {
        "=https"
    } else {
        "=http"
    };
    let mut command = Command::new(system_program("curl"));
    // The file `.curlrc` could change what is printed, so `--disable` comes first.
    command
        .args(["--disable", "--silent", "--show-error"])
        .args(["--proto", protocol, "--max-time", TIMEOUT])
        .args(["--header", "Content-Type: application/json"])
        .args(["--data-binary", "@-"])
        // The status is the last line, whatever the server answers.
        .args(["--write-out", "\n%{http_code}"])
        .args(["--", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);
    let failed = |e: io::Error| SendError::Failed(e.to_string());
    let mut child = command.spawn().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => SendError::Failed("curl is not installed".to_owned()),
        _ => failed(e),
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        // If `curl` ends early, its status tells why.
        let _ = stdin.write_all(body.as_bytes());
    }
    let output = child.wait_with_output().map_err(failed)?;
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        let reason = errors.trim().trim_start_matches("curl: ");
        return Err(SendError::Failed(reason.to_owned()));
    }
    let answer = String::from_utf8_lossy(&output.stdout);
    match answer.lines().last().unwrap_or_default() {
        "204" => Ok(()),
        "429" => Err(SendError::TooMany),
        "503" => Err(SendError::Full),
        status => Err(SendError::Failed(format!("the server answered {status}"))),
    }
}

/// Returns what `qlover doctor` prints for a profile of a configuration file.
///
/// It is another process, as the engine reads the devices of this one at the same time.
fn diagnose(config: &Path, profile: &str) -> io::Result<String> {
    let mut command = Command::new(env::current_exe()?);
    command
        .arg("doctor")
        .arg("--config")
        .arg(config)
        .args(["--profile", profile])
        .stdin(Stdio::null());
    hide_console(&mut command);
    // Its status only tells whether the configuration has problems.
    let output = command.output()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if text.is_empty() {
        let errors = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(errors.trim().to_owned()));
    }
    Ok(text)
}
