//! Permissions that the platform has to grant before qlover can type or read a device.
//!
//! | Platform | Permission | Detected by |
//! |----------|------------|-------------|
//! | macOS | Accessibility | `AXIsProcessTrusted` |
//! | Linux | `/dev/uinput`, `/dev/input`, `/dev/hidraw*`, serial ports | opening the file |
//!
//! Windows has none to grant.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(test)]
mod test;

use std::{
    fmt, io,
    time::{Duration, Instant},
};

/// Environment variable that makes debug builds act as if typing lacked its [`Permission`].
const FAKE_MISSING: &str = "QLOVER_FAKE_MISSING_PERMISSION";

/// Documentation of the permissions, without the section of the platform.
const GUIDE: &str = "https://github.com/toyboot4e/qlover/blob/main/docs/trouble_shooting.md";

/// Time between checks of a [`PermissionWatch`].
const CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// Permission that qlover lacks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Permission {
    /// Accessibility permission of macOS, to type and to read the keyboard.
    ///
    /// The System Settings of macOS 27.3 call it System & App Protection Override.
    Accessibility,
    /// Write access to `/dev/uinput` on Linux, to type and to read the keyboard.
    Uinput,
    /// Read access to `/dev/input/event*` on Linux, to read the keyboard.
    InputDevices,
    /// Access to the `/dev/hidraw*` of a USB device on Linux.
    Hidraw {
        /// USB vendor ID.
        vendor: u16,
        /// USB product ID.
        product: u16,
    },
    /// Access to a serial port on Linux.
    SerialPort {
        /// Path of the port.
        port: String,
        /// Group that may use the port.
        group: String,
    },
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Accessibility => f.write_str("no permission to control other applications"),
            Self::Uinput => f.write_str("no write access to /dev/uinput"),
            Self::InputDevices => f.write_str("no read access to the keyboards in /dev/input"),
            Self::Hidraw { vendor, product } => {
                write!(f, "no access to the HID device {vendor:04x}:{product:04x}")
            }
            Self::SerialPort { port, .. } => write!(f, "no access to the serial port {port}"),
        }
    }
}

impl Permission {
    /// Returns what the user can do to grant the permission.
    pub fn advice(&self) -> &'static str {
        match self {
            Self::Accessibility => {
                "in System Settings → Privacy & Security → System & App Protection Override, add Qlover, or the terminal it runs in, with the plus button and choose Override System Protections. Before macOS 27, turn it on in Accessibility there"
            }
            Self::Uinput | Self::Hidraw { .. } => {
                "a possible solution, which may not suit your system, is to add a udev rule:"
            }
            Self::InputDevices | Self::SerialPort { .. } => {
                "a possible solution, which may not suit your system, is to join the group, then log out and in again:"
            }
        }
    }

    /// Returns a shell command that may grant the permission, or `None` if none can.
    pub fn command(&self) -> Option<String> {
        match self {
            Self::Accessibility => None,
            Self::Uinput => {
                let rule = r#"KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput""#;
                let add = add_rule("uinput", rule, "misc");
                Some(format!("sudo modprobe uinput && {add}"))
            }
            Self::InputDevices => Some(join_group("input")),
            Self::Hidraw { vendor, product } => {
                let rule = format!(
                    r#"KERNEL=="hidraw*", ATTRS{{idVendor}}=="{vendor:04x}", ATTRS{{idProduct}}=="{product:04x}", TAG+="uaccess""#
                );
                let name = format!("{vendor:04x}-{product:04x}");
                Some(add_rule(&name, &rule, "hidraw"))
            }
            Self::SerialPort { group, .. } => Some(join_group(group)),
        }
    }

    /// Returns the URL of the documentation that tells what granting the permission does, and how
    /// to undo it.
    pub fn guide(&self) -> String {
        let section = match self {
            Self::Accessibility => "permissions-on-macos",
            _ => "permissions-on-linux",
        };
        format!("{GUIDE}#{section}")
    }

    /// Returns whether [`open_settings`](Self::open_settings) has settings to open.
    pub fn has_settings(&self) -> bool {
        matches!(self, Self::Accessibility)
    }

    /// Has macOS ask the user for the permission, which also lists the application in the settings.
    ///
    /// Does nothing for the other permissions, nor since macOS 27.3, where the user has to add the
    /// application to the list.
    pub fn prompt(&self) {
        #[cfg(target_os = "macos")]
        if self.has_settings() {
            macos::prompt();
        }
    }

    /// Opens the settings of the system that grant the permission, if it has any.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if the settings cannot be started.
    pub fn open_settings(&self) -> io::Result<()> {
        #[cfg(target_os = "macos")]
        if self.has_settings() {
            return macos::open_settings();
        }
        Ok(())
    }
}

/// Returns the command that adds a udev rule and applies it to the devices of a subsystem.
///
/// The name of the file sorts before `73-seat-late.rules`, which reads the tag `uaccess`.
fn add_rule(name: &str, rule: &str, subsystem: &str) -> String {
    format!(
        "echo '{rule}' | sudo tee /etc/udev/rules.d/70-qlover-{name}.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match={subsystem}"
    )
}

/// Returns the command that adds the user to a group.
fn join_group(group: &str) -> String {
    format!("sudo usermod -aG {group} \"$USER\"")
}

/// Returns the [`Permission`] that typing lacks, or `None` if it has what it needs.
///
/// Under Wayland it tells of `/dev/uinput` even if [`output::new`](crate::output::new) falls back
/// to XTEST, which only reaches X11 clients there.
pub fn missing_for_output() -> Option<Permission> {
    if cfg!(debug_assertions) && std::env::var_os(FAKE_MISSING).is_some() {
        return Some(if cfg!(target_os = "macos") {
            Permission::Accessibility
        } else {
            Permission::Uinput
        });
    }
    #[cfg(target_os = "macos")]
    {
        (!macos::is_trusted()).then_some(Permission::Accessibility)
    }
    #[cfg(target_os = "linux")]
    {
        let uses_x11 = cfg!(feature = "x11") && crate::output::is_x11_session();
        let needs_uinput = cfg!(feature = "uinput") && !uses_x11;
        (needs_uinput && is_denied("/dev/uinput", false, true)).then_some(Permission::Uinput)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// Returns the [`Permission`] that reading the keyboard lacks, or `None` if it has what it needs.
#[cfg(target_os = "macos")]
pub(crate) fn missing_for_keyboard() -> Option<Permission> {
    missing_for_output()
}

/// Returns whether the system denies opening a file to read, write or both.
#[cfg(target_os = "linux")]
pub(crate) fn is_denied(path: impl AsRef<std::path::Path>, read: bool, write: bool) -> bool {
    let opened = std::fs::OpenOptions::new()
        .read(read)
        .write(write)
        .open(path);
    opened.is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
}

/// Returns the [`Permission`] to use a serial port, with the group that owns it.
#[cfg(target_os = "linux")]
pub(crate) fn serial_port(port: &str) -> Permission {
    use std::os::unix::fs::MetadataExt as _;

    let groups = std::fs::read_to_string("/etc/group").unwrap_or_default();
    let owner = std::fs::metadata(port).ok().map(|m| m.gid());
    // Joining the group of root would grant far more than the port.
    let group = owner
        .filter(|&gid| gid != 0)
        .and_then(|gid| group_name(&groups, gid));
    Permission::SerialPort {
        port: port.to_owned(),
        group: group.unwrap_or("dialout").to_owned(),
    }
}

/// Looks up the name of a group by its ID in the text of `/etc/group`.
#[cfg_attr(
    not(any(test, target_os = "linux")),
    allow(dead_code, reason = "only Linux grants serial ports by group")
)]
fn group_name(groups: &str, gid: u32) -> Option<&str> {
    groups.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let id = fields.nth(1)?;
        (id.parse() == Ok(gid)).then_some(name)
    })
}

/// Checks again and again for the [`Permission`] that typing lacks, as the user may grant it
/// meanwhile.
#[derive(Debug)]
pub struct PermissionWatch {
    /// Tells the [`Permission`] that typing lacks now.
    check: fn() -> Option<Permission>,
    /// Time between checks.
    interval: Duration,
    /// Time of the last check, or `None` before the first.
    last: Option<Instant>,
    /// Permission that typing lacked at the last check.
    missing: Option<Permission>,
}

impl Default for PermissionWatch {
    fn default() -> Self {
        Self {
            check: missing_for_output,
            interval: CHECK_INTERVAL,
            last: None,
            missing: None,
        }
    }
}

impl PermissionWatch {
    /// Checks if it is time to, and returns whether [`missing`](Self::missing) changed.
    ///
    /// Nothing is missing before the first check.
    pub fn poll(&mut self) -> bool {
        if self.last.is_some_and(|t| t.elapsed() < self.interval) {
            return false;
        }
        self.last = Some(Instant::now());
        let missing = (self.check)();
        let changed = missing != self.missing;
        self.missing = missing;
        changed
    }

    /// Returns the [`Permission`] that typing lacked at the last check, if any.
    pub fn missing(&self) -> Option<&Permission> {
        self.missing.as_ref()
    }
}
