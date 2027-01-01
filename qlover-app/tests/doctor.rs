//! Runs the `qlover` binary, only where it exits before opening a device.

#![cfg(test)]

use std::{
    env,
    ffi::OsStr,
    fs,
    path::{MAIN_SEPARATOR, Path},
    process::Command,
};

use qlover::config::{
    PLUGINS_VAR,
    portable::{FAKE_PROGRAM_DIR, PORTABLE_DIR},
};

/// Returns a path as the doctor prints it, which hides the home directory.
///
/// The temporary directory of Windows is usually in it.
fn shown(path: &Path) -> String {
    match env::home_dir().and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
        None => path.display().to_string(),
    }
}

#[test]
fn doctor_reports_an_invalid_file_and_fails() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("qlover").join("config.toml");
    fs::create_dir(path.parent().unwrap()).unwrap();
    fs::write(&path, "default_profile = 1\n").unwrap();
    fs::create_dir(dir.path().join(PORTABLE_DIR)).unwrap();
    let plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../qlover/testdata/plugins");
    let output = Command::new(env!("CARGO_BIN_EXE_qlover"))
        .arg("doctor")
        .arg("--config")
        .arg(&path)
        // The only configuration in reach is invalid, so that the binary cannot go on to open a
        // device and type, even if it ignores its arguments.
        .env("XDG_CONFIG_HOME", dir.path())
        // The default system is one of the plugins, whatever the computer has installed. Windows
        // has no such variable, but the portable folder takes the place of that of the user.
        .env("XDG_DATA_HOME", dir.path())
        .env(FAKE_PROGRAM_DIR, dir.path())
        .env(PLUGINS_VAR, plugins)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains(&format!("\n- Config: `{}`\n", shown(&path))),
        "{text}"
    );
    assert!(text.contains("\n1 problem found:\n"), "{text}");
}

#[test]
fn the_configuration_commands_print_what_the_doctor_reads() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("other.toml");
    fs::write(&file, "").unwrap();
    let run = |command: &str, options: &[&OsStr]| {
        let output = Command::new(env!("CARGO_BIN_EXE_qlover"))
            .arg(command)
            .args(options)
            .current_dir(dir.path())
            .env("XDG_CONFIG_HOME", dir.path())
            .output()
            .unwrap();
        (
            String::from_utf8(output.stdout).unwrap(),
            output.status.success(),
        )
    };
    let options: [&[&OsStr]; 3] = [
        &[],
        &["--config".as_ref(), file.as_ref()],
        &["--config-dir".as_ref(), dir.path().as_ref()],
    ];
    for options in options {
        let (printed, success) = run("config-file", options);
        assert!(success);
        let path = Path::new(printed.trim_end());
        let (report, _) = run("doctor", options);
        assert!(
            report.contains(&format!("\n- Config: `{}`", shown(path))),
            "{report}"
        );
        let parent = format!("{}\n", path.parent().unwrap().display());
        assert_eq!(run("config-dir", options), (parent, true));
    }
    let (relative, _) = run("config-dir", &["--config".as_ref(), "other.toml".as_ref()]);
    assert!(Path::new(relative.trim_end()).is_absolute(), "{relative}");
}

#[cfg_attr(
    not(debug_assertions),
    ignore = "only debug builds take the folder of the program from a variable"
)]
#[test]
fn a_portable_folder_comes_before_those_of_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("program");
    let portable = program.join(PORTABLE_DIR);
    fs::create_dir(&program).unwrap();
    let run = |args: &[&OsStr]| {
        let output = Command::new(env!("CARGO_BIN_EXE_qlover"))
            .args(args)
            .env("XDG_CONFIG_HOME", dir.path().join("user"))
            .env("XDG_DATA_HOME", dir.path().join("user"))
            .env(FAKE_PROGRAM_DIR, &program)
            .env_remove(PLUGINS_VAR)
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    let printed = |dir: &Path| format!("{}\n", dir.display());
    assert_ne!(run(&["config-dir".as_ref()]), printed(&portable));

    fs::create_dir(&portable).unwrap();
    assert_eq!(run(&["config-dir".as_ref()]), printed(&portable));
    let other = [
        "config-dir".as_ref(),
        "--config-dir".as_ref(),
        dir.path().as_ref(),
    ];
    assert_eq!(run(&other), printed(dir.path()));

    let missing = run(&["doctor".as_ref()]);
    assert!(missing.contains("no system english"), "{missing}");
    let plugin = portable.join("plugins/mine");
    fs::create_dir_all(&plugin).unwrap();
    let file = "[systems]\nenglish = \"missing.toml\"\n";
    fs::write(plugin.join("plugin.toml"), file).unwrap();
    let found = run(&["doctor".as_ref()]);
    assert!(!found.contains("no system english"), "{found}");
}

#[cfg_attr(
    not(debug_assertions),
    ignore = "only debug builds take the folder of the program from a variable"
)]
#[test]
fn a_plugin_installs_into_the_portable_folder() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mine");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("plugin.toml"), "").unwrap();
    for args in [
        &["init", "--quiet"][..],
        &["add", "plugin.toml"],
        &[
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--no-verify",
            "-m",
            "add",
        ],
    ] {
        let mut git = Command::new("git");
        // A git hook sets these, and they win over the folder.
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
            git.env_remove(name);
        }
        let status = git
            .arg("-C")
            .arg(&source)
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    }
    let portable = dir.path().join("program").join(PORTABLE_DIR);
    fs::create_dir_all(&portable).unwrap();
    let run = |command: &str, target: &OsStr| {
        let output = Command::new(env!("CARGO_BIN_EXE_qlover"))
            .args(["plugin", command])
            .arg(target)
            .env("XDG_DATA_HOME", dir.path().join("user"))
            .env(FAKE_PROGRAM_DIR, dir.path().join("program"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    let installed = portable.join("plugins/mine");
    run("install", source.as_ref());
    assert!(installed.join("plugin.toml").exists());
    assert!(!dir.path().join("user").exists());
    run("uninstall", "mine".as_ref());
    assert!(!installed.exists());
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
    assert!(text.contains("no running Qlover"), "{text}");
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
