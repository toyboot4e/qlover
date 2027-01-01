//! Entry of the system that starts Qlover once the user logs in.

#[cfg(test)]
mod test;

use std::{
    env,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use qlover::cli::{Args, ConfigLocation};

/// Name of the entry for macOS, also that of its file.
const LABEL: &str = "io.github.toyboot4e.qlover";

/// Where the entry is, with the command that it runs.
#[derive(Debug, Clone)]
pub(crate) struct Startup {
    /// Place of the entry.
    place: Place,
    /// Program with its arguments.
    command: Vec<String>,
}

/// Where a system reads what to start.
#[derive(Debug, Clone)]
#[allow(dead_code, reason = "each system has one of them")]
pub(crate) enum Place {
    /// Property list in the folder of the launch agents of macOS.
    LaunchAgent(PathBuf),
    /// Desktop entry in the autostart folder of the desktops of Linux.
    DesktopEntry(PathBuf),
    /// Value in the registry of Windows.
    #[cfg(windows)]
    Registry,
}

impl Startup {
    /// Returns the entry of the user, which starts this program with the configuration and profile
    /// that the [`Args`] pick, or `None` if there is no place for one.
    pub(crate) fn of_user(args: &Args) -> Option<Self> {
        let program = program().ok()?;
        Some(Self::new(Place::of_user()?, &program, args))
    }

    /// Returns an entry that starts a program as the [`Args`] tell.
    pub(crate) fn new(place: Place, program: &Path, args: &Args) -> Self {
        // The system starts it in another directory.
        let text = |path: &Path| {
            let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
            path.display().to_string()
        };
        let mut command = vec![text(program)];
        match &args.config {
            Some(ConfigLocation::File(file)) => command.extend(["--config".to_owned(), text(file)]),
            Some(ConfigLocation::Dir(dir)) => {
                command.extend(["--config-dir".to_owned(), text(dir)])
            }
            None => {}
        }
        if let Some(profile) = &args.profile {
            command.extend(["--profile".to_owned(), profile.clone()]);
        }
        Self { place, command }
    }

    /// Returns whether the entry is there.
    pub(crate) fn is_on(&self) -> bool {
        match &self.place {
            Place::LaunchAgent(path) | Place::DesktopEntry(path) => path.exists(),
            #[cfg(windows)]
            Place::Registry => registry::has(),
        }
    }

    /// Adds the entry, or removes it.
    ///
    /// # Errors
    ///
    /// Returns an error if the system refuses that.
    pub(crate) fn set(&self, on: bool) -> io::Result<()> {
        let (path, text) = match &self.place {
            Place::LaunchAgent(path) => (path, launch_agent(&self.command)),
            Place::DesktopEntry(path) => (path, desktop_entry(&self.command)),
            #[cfg(windows)]
            Place::Registry => return registry::set(on.then_some(&self.command)),
        };
        if on {
            fs::create_dir_all(path.parent().unwrap_or(path))?;
            return fs::write(path, text);
        }
        match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

impl Place {
    /// Returns the place for the user of this system.
    #[cfg(target_os = "macos")]
    fn of_user() -> Option<Self> {
        let agents = env::home_dir()?.join("Library/LaunchAgents");
        Some(Self::LaunchAgent(agents.join(format!("{LABEL}.plist"))))
    }

    /// Returns the place for the user of this system.
    #[cfg(windows)]
    #[allow(clippy::unnecessary_wraps, reason = "other systems may have none")]
    fn of_user() -> Option<Self> {
        Some(Self::Registry)
    }

    /// Returns the place for the user of this system.
    #[cfg(not(any(target_os = "macos", windows)))]
    fn of_user() -> Option<Self> {
        let given = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let config = given.filter(|dir| dir.is_absolute());
        let config = config.or_else(|| Some(env::home_dir()?.join(".config")))?;
        Some(Self::DesktopEntry(config.join("autostart/qlover.desktop")))
    }
}

/// Returns the path that starts this program, which is that of its wrapper if it has one.
///
/// # Errors
///
/// Returns an error if the path of the program is unknown.
pub(crate) fn program() -> io::Result<PathBuf> {
    let wrapper = env::args_os().next().and_then(|name| wrapper(&name));
    Ok(stable_path(wrapper.map_or_else(env::current_exe, Ok)?))
}

/// Returns the program that the first argument names by a path, if any.
///
/// The wrappers of Nix, which set the plugins, pass their own path there.
fn wrapper(name: &OsStr) -> Option<PathBuf> {
    let path = Path::new(name);
    path.parent().filter(|dir| *dir != Path::new(""))?;
    let path = std::path::absolute(path).ok()?;
    path.is_file().then_some(path)
}

/// Returns the path in `PATH` that leads to a program, if any, or else its own.
///
/// Package managers such as Nix keep each version at a path of its own, which goes away later.
fn stable_path(program: PathBuf) -> PathBuf {
    let Some((name, actual)) = program.file_name().zip(program.canonicalize().ok()) else {
        return program;
    };
    let dirs = env::var_os("PATH").unwrap_or_default();
    let found = env::split_paths(&dirs)
        .map(|dir| dir.join(name))
        .find(|path| path.is_absolute() && path.canonicalize().is_ok_and(|path| path == actual));
    found.unwrap_or(program)
}

/// Returns the property list that runs a command once the user logs in.
fn launch_agent(command: &[String]) -> String {
    let escaped = |text: &String| {
        let text = text.replace('&', "&amp;").replace('<', "&lt;");
        format!("    <string>{}</string>\n", text.replace('>', "&gt;"))
    };
    let command = command.iter().map(escaped).collect::<String>();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
{command}  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#
    )
}

/// Returns the desktop entry that runs a command.
pub(crate) fn desktop_entry(command: &[String]) -> String {
    let quoted = |text: &String| {
        let mut quoted = String::from("\"");
        for c in text.chars() {
            match c {
                // A backslash is escaped as part of an argument, and both are again as part of a
                // value.
                '\\' => quoted.push_str(r"\\\\"),
                '"' | '`' | '$' => quoted.extend([r"\\", c.encode_utf8(&mut [0; 4])]),
                '%' => quoted.push_str("%%"),
                c => quoted.push(c),
            }
        }
        quoted + "\""
    };
    let command = command.iter().map(quoted).collect::<Vec<_>>().join(" ");
    format!("[Desktop Entry]\nType=Application\nName=Qlover\nExec={command}\nTerminal=false\n")
}

/// Entry in the registry of Windows.
#[cfg(windows)]
mod registry {
    use std::{
        io,
        os::windows::process::CommandExt,
        process::{Command, Output},
    };

    /// Key whose values Windows runs once the user logs in.
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

    /// Flag of a process that opens no console, `CREATE_NO_WINDOW`.
    const NO_WINDOW: u32 = 0x0800_0000;

    /// Runs `reg` for the value.
    fn reg(verb: &str, args: &[&str]) -> io::Result<Output> {
        Command::new("reg")
            .args([verb, KEY, "/v", "Qlover"])
            .args(args)
            .creation_flags(NO_WINDOW)
            .output()
    }

    /// Returns whether the value is there.
    pub(super) fn has() -> bool {
        reg("query", &[]).is_ok_and(|output| output.status.success())
    }

    /// Sets the value to a command, or removes it.
    pub(super) fn set(command: Option<&Vec<String>>) -> io::Result<()> {
        let output = match command {
            Some(command) => {
                // No path has a quote in it, and a backslash before the last one would escape it.
                let quoted = command.iter().map(|text| {
                    let end = text.len() - text.trim_end_matches('\\').len();
                    format!("\"{text}{}\"", "\\".repeat(end))
                });
                let command = quoted.collect::<Vec<_>>().join(" ");
                reg("add", &["/t", "REG_SZ", "/d", &command, "/f"])?
            }
            None if !has() => return Ok(()),
            None => reg("delete", &["/f"])?,
        };
        if output.status.success() {
            return Ok(());
        }
        let error = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::other(error.trim().to_owned()))
    }
}
