//! Runs the `qlover` binary, only where it exits before opening a device.

#![cfg(test)]

use std::{fs, process::Command};

#[test]
fn doctor_reports_an_invalid_file_and_fails() {
    // The only configuration in reach is invalid, so that the binary cannot go on to open a device
    // and type, even if it ignores its arguments.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("qlover").join("config.toml");
    fs::create_dir(path.parent().unwrap()).unwrap();
    fs::write(&path, "default_profile = 1\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_qlover"))
        .arg("doctor")
        .arg("--config")
        .arg(&path)
        .env("XDG_CONFIG_HOME", dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.starts_with(&format!("config: {}\n", path.display())),
        "{text}"
    );
    assert!(text.ends_with("\n1 problem found\n"), "{text}");
}

#[test]
fn send_command_fails_without_a_running_qlover() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_qlover"))
        .args(["send-command", "lookup", "--config-dir"])
        .arg(dir.path())
        .env("XDG_CONFIG_HOME", dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("no running qlover"), "{text}");
}

#[test]
fn the_version_is_printed_without_running() {
    let output = Command::new(env!("CARGO_BIN_EXE_qlover"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    let version = concat!("qlover ", env!("CARGO_PKG_VERSION"), "\n");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), version);
}
