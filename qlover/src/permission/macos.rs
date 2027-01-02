//! The Accessibility permission of macOS.

#![expect(
    unsafe_code,
    reason = "asking for the permission needs foreign functions"
)]

use std::{io, process::Command};

use core_foundation::{
    base::{Boolean, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
};

/// Address of the Accessibility pane of the System Settings.
///
/// Since macOS 27.3 it opens System & App Protection Override.
const SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    /// Option that has [`AXIsProcessTrustedWithOptions`] ask the user.
    static kAXTrustedCheckOptionPrompt: CFStringRef;

    /// Returns whether the process has the permission.
    safe fn AXIsProcessTrusted() -> Boolean;

    /// Returns whether the process has the permission, after what the options ask for.
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> Boolean;
}

/// Returns whether the process has the permission.
pub(super) fn is_trusted() -> bool {
    AXIsProcessTrusted() != 0
}

/// Shows the dialog of macOS that asks for the permission, unless the process has it.
///
/// Since macOS 27.3 there is no dialog.
pub(super) fn prompt() {
    // SAFETY: the constant is a string that the framework never frees.
    let key = unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt) };
    let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
    // SAFETY: the dictionary has the types that the option takes, and outlives the call.
    unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) };
}

/// Opens the Accessibility pane of the System Settings.
pub(super) fn open_settings() -> io::Result<()> {
    let status = Command::new("/usr/bin/open").arg(SETTINGS_URL).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("open failed with {status}")))
    }
}
