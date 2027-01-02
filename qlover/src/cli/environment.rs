//! What `doctor` tells of the computer, so that a bug report needs no questions about it.

#[cfg(test)]
mod test;

use std::{
    env, fmt,
    path::{Path, PathBuf},
};

use hidapi::HidApi;

use super::Args;
use crate::{
    config::{
        Config, PluginsDir, Profile, SystemSource,
        plugin::{OptionalSource, Plugin},
    },
    input::{self, DeviceInfo, Inputs, Machine},
    output::layout,
    permission::{self, Permission},
};

/// Plugin, as far as a bug report needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginInfo {
    /// Folder of the plugin.
    pub dir: PathBuf,
    /// Commit that it is at, if it is a git checkout.
    pub commit: Option<String>,
    /// Names of the optional sources that are fetched.
    pub fetched: Vec<String>,
    /// Names of the optional sources that are not fetched.
    pub not_fetched: Vec<String>,
}

impl PluginInfo {
    /// Creates the [`PluginInfo`] of a plugin.
    fn new(plugin: &Plugin) -> Self {
        let (fetched, not_fetched) = plugin
            .optional_sources()
            .partition::<Vec<_>, _>(|s| s.fetched);
        let names = |sources: Vec<OptionalSource<'_>>| {
            sources.into_iter().map(|s| s.name.to_owned()).collect()
        };
        Self {
            dir: plugin.dir().to_owned(),
            commit: plugin.commit(),
            fetched: names(fetched),
            not_fetched: names(not_fetched),
        }
    }
}

/// Computer that qlover runs on, and what the profile in use reads there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    /// Operating system with its version and processor.
    pub os: String,
    /// Kind of session and the desktop, on Linux.
    pub session: Option<String>,
    /// Keyboard layout in use, if the system tells.
    pub layout: Option<String>,
    /// Name of the profile.
    pub profile: String,
    /// Steno system of the profile, by its full name if it is found.
    pub system: SystemSource,
    /// Devices that the profile reads.
    pub inputs: Inputs,
    /// Devices of the [`inputs`](Self::inputs) that are plugged in.
    pub devices: Vec<DeviceInfo>,
    /// Permissions that qlover lacks.
    pub missing: Vec<Permission>,
    /// Folder that plugins install into, and the others with plugins that exist.
    pub plugins_dirs: Vec<PathBuf>,
    /// Valid plugins.
    pub plugins: Vec<PluginInfo>,
    /// File that keeps what the frontends remember, which may not exist.
    pub state: Option<PathBuf>,
}

impl Environment {
    /// Looks at the computer, without opening a device.
    pub fn new(args: &Args) -> Self {
        let config = args.load_config().ok();
        let name = args.profile.as_deref();
        let name = config.as_ref().map(|config| config.profile_name(name));
        let profile = config.as_ref().zip(name);
        let profile = profile.and_then(|(config, name)| config.profile(name).ok());
        let profile = profile.unwrap_or_default();
        let system = config.as_ref().map(|c| c.full_name(&profile.system));
        let inputs = Profile::inputs(&profile);

        let dirs = config
            .as_ref()
            .map(Config::plugins_dirs)
            .into_iter()
            .flatten();
        let dirs = dirs.filter(|dir| matches!(dir, PluginsDir::User(_)) || dir.path().is_dir());
        let plugins = config.as_ref().map(Config::plugins).into_iter().flatten();
        let plugins = plugins.map(|plugin| PluginInfo::new(&plugin));

        let mut missing = Vec::from_iter(permission::missing_for_output());
        let mut devices = Vec::new();
        if let Ok(mut hid) = HidApi::new() {
            devices = input::devices(&mut hid, inputs.serial);
            devices.retain(|device| inputs.has(device));
            if inputs.has_machine(Machine::PloverHid) {
                missing.extend(input::plover_hid::missing(&hid));
            }
        }
        Self {
            os: os(),
            session: session(),
            layout: layout::current(),
            profile: name.unwrap_or_default().to_owned(),
            system: system.unwrap_or_else(|| profile.system.clone()),
            inputs,
            devices,
            missing,
            plugins_dirs: dirs.map(|dir| dir.path().to_owned()).collect(),
            plugins: plugins.collect(),
            state: Config::default_state_path(),
        }
    }
}

/// Writes a list in Markdown, which the [`Report`](super::Report) goes on with.
impl fmt::Display for Environment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "- OS: {}", self.os)?;
        if let Some(session) = &self.session {
            writeln!(f, "- Session: {session}")?;
        }
        if let Some(layout) = &self.layout {
            writeln!(f, "- Keyboard layout: `{layout}`")?;
        }
        writeln!(f, "- Profile: `{}`", self.profile)?;
        writeln!(f, "- Steno system: `{}`", self.system)?;
        writeln!(f, "- Machines: {}", self.inputs.label())?;
        for device in &self.devices {
            writeln!(f, "  - `{device}`")?;
        }
        if !self.missing.is_empty() {
            writeln!(f, "- Missing permissions:")?;
        }
        for permission in &self.missing {
            writeln!(f, "  - {permission}")?;
        }
        if !self.plugins_dirs.is_empty() {
            writeln!(f, "- Plugin folders:")?;
        }
        for dir in &self.plugins_dirs {
            let note = if dir.is_dir() { "" } else { " (not found)" };
            writeln!(f, "  - `{}`{note}", dir.display())?;
        }
        if !self.plugins.is_empty() {
            writeln!(f, "- Plugins:")?;
        }
        for plugin in &self.plugins {
            let dir = plugin.dir.display();
            let commit = plugin
                .commit
                .as_ref()
                .map(|commit| format!(" at `{commit}`"));
            writeln!(f, "  - `{dir}`{}", commit.unwrap_or_default())?;
            for (label, names) in [
                ("Optional sources installed", &plugin.fetched),
                ("Optional sources not installed", &plugin.not_fetched),
            ] {
                if !names.is_empty() {
                    writeln!(f, "    - {label}: `{}`", names.join("`, `"))?;
                }
            }
        }
        if let Some(state) = &self.state {
            writeln!(f, "- State: `{}`", state.display())?;
        }
        Ok(())
    }
}

/// Returns the operating system with its version, if that is known, and the processor.
fn os() -> String {
    let name = os_version().unwrap_or_else(|| env::consts::OS.to_owned());
    format!("{name} ({})", env::consts::ARCH)
}

/// Returns the name and version of the distribution.
#[cfg(target_os = "linux")]
fn os_version() -> Option<String> {
    let text = std::fs::read_to_string("/etc/os-release").ok()?;
    let mut lines = text.lines();
    let name = lines.find_map(|line| line.strip_prefix("PRETTY_NAME="))?;
    Some(name.trim_matches('"').to_owned())
}

/// Returns the name and version of the system, as a command of it prints.
#[cfg(not(target_os = "linux"))]
fn os_version() -> Option<String> {
    let (command, args, name) = if cfg!(windows) {
        ("cmd", ["/C", "ver"].as_slice(), "")
    } else {
        ("sw_vers", ["-productVersion"].as_slice(), "macOS ")
    };
    let output = std::process::Command::new(command).args(args).output();
    let output = output.ok().filter(|output| output.status.success())?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!version.is_empty()).then(|| format!("{name}{version}"))
}

/// Returns the kind of the session, which the output backend depends on, and the desktop.
#[cfg(target_os = "linux")]
fn session() -> Option<String> {
    let var = |name| env::var(name).ok().filter(|value| !value.is_empty());
    let kind = if crate::output::is_x11_session() {
        "X11"
    } else if var("WAYLAND_DISPLAY").is_some() {
        "Wayland"
    } else {
        "no window system"
    };
    let desktop = var("XDG_CURRENT_DESKTOP").map(|desktop| format!(", {desktop}"));
    Some(format!("{kind}{}", desktop.unwrap_or_default()))
}

/// Returns `None`, as there is only one kind of session.
#[cfg(not(target_os = "linux"))]
fn session() -> Option<String> {
    None
}

/// Replaces the home directory in paths by `~`, as its name is often that of the user.
pub(super) fn hide_home(text: &str, home: &Path) -> String {
    // The root would match every path.
    let Some(home) = home.to_str().filter(|_| home.parent().is_some()) else {
        return text.to_owned();
    };
    let home = home.trim_end_matches(std::path::MAIN_SEPARATOR);
    let hidden = text.replace(&format!("{home}{}", std::path::MAIN_SEPARATOR), {
        if cfg!(windows) { "~\\" } else { "~/" }
    });
    // Errors show some paths in quotes, with the backslashes of Windows escaped.
    if cfg!(windows) {
        let escaped = home.replace('\\', "\\\\");
        return hidden.replace(&format!("{escaped}\\\\"), "~\\\\");
    }
    hidden
}
