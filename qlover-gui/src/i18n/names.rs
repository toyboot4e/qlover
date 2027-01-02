//! What the window calls the values of qlover, whose own names are in English.

use qlover::{
    config::{
        Setting, SpacePlacement,
        app::{AppSetting, Appearance, WindowLayout},
    },
    input::{DeviceRow, DeviceState, Inputs, Machine, chord::ChordMode},
    model::board::BoardShape,
    permission::Permission,
};

use super::fl;

/// Returns the name of a kind of device.
pub(crate) fn machine(machine: Machine) -> String {
    match machine {
        Machine::Keyboard => fl!("machine-keyboard"),
        // These are names in every language.
        _ => machine.label().to_owned(),
    }
}

/// Returns the names of the kinds of devices that are read.
pub(crate) fn inputs(inputs: &Inputs) -> String {
    let machines = Machine::ALL.into_iter().filter(|m| inputs.has_machine(*m));
    let names = machines.map(machine).collect::<Vec<_>>();
    if names.is_empty() {
        fl!("devices-none-on")
    } else {
        names.join(", ")
    }
}

/// Returns the name of a row in the list of the devices.
pub(crate) fn device(row: &DeviceRow<'_>) -> String {
    match row {
        DeviceRow::Machine(kind, _) => machine(*kind),
        DeviceRow::Device(_) => row.label(),
    }
}

/// Returns a few words on the state of a device, or `None` if there is nothing to tell.
pub(crate) fn device_note(row: &DeviceRow<'_>) -> Option<String> {
    row.note()?;
    let (DeviceRow::Machine(_, Some(status)) | DeviceRow::Device(status)) = row else {
        return None;
    };
    match status.state {
        DeviceState::Off => None,
        DeviceState::Connected => Some(fl!("device-connected")),
        DeviceState::Missing => Some(fl!("device-missing")),
        DeviceState::Silent => Some(fl!("device-silent")),
        DeviceState::Failed(_) => Some(fl!("device-failed")),
    }
}

/// Returns what a missing permission is for.
pub(crate) fn permission(permission: &Permission) -> String {
    match permission {
        Permission::Accessibility => fl!("permission-accessibility"),
        Permission::Uinput => fl!("permission-uinput"),
        Permission::InputDevices => fl!("permission-input-devices"),
        Permission::Hidraw { vendor, product } => {
            fl!(
                "permission-hidraw",
                id = format!("{vendor:04x}:{product:04x}")
            )
        }
        Permission::SerialPort { port, .. } => {
            fl!("permission-serial-port", port = port.as_str())
        }
    }
}

/// Returns what the user can do to grant a permission.
pub(crate) fn permission_advice(permission: &Permission) -> String {
    match permission {
        Permission::Accessibility => fl!("permission-accessibility-advice"),
        Permission::Uinput | Permission::Hidraw { .. } => fl!("permission-rule-advice"),
        Permission::InputDevices | Permission::SerialPort { .. } => {
            fl!("permission-group-advice")
        }
    }
}

/// Returns the title of a [section](Setting::section) of the settings of a profile.
pub(crate) fn section(section: &str) -> String {
    match section {
        "Devices" => fl!("section-devices"),
        "System" => fl!("section-system"),
        "Dictionaries" => fl!("section-dictionaries"),
        "Output" => fl!("section-output"),
        "Log files" => fl!("section-log-files"),
        _ => section.to_owned(),
    }
}

/// Returns the name of a setting of a profile.
pub(crate) fn setting(setting: &Setting) -> String {
    match setting {
        Setting::System(_) => fl!("setting-system"),
        Setting::Machine(Machine::Keyboard, _) => fl!("setting-keyboard"),
        Setting::Machine(machine, _) => fl!("setting-protocol", protocol = machine.label()),
        Setting::BaudRate(_) => fl!("setting-baud-rate"),
        Setting::Board(_) => fl!("setting-board"),
        Setting::ChordMode(_) => fl!("setting-chord-mode"),
        Setting::SpacePlacement(_) => fl!("setting-space-placement"),
        Setting::StartCapitalized(_) => fl!("setting-start-capitalized"),
        Setting::StartAttached(_) => fl!("setting-start-attached"),
        Setting::DoubleTapRepeat(_) => fl!("setting-double-tap-repeat"),
        Setting::RepeatDelayMs(_) => fl!("setting-repeat-delay"),
        Setting::RepeatIntervalMs(_) => fl!("setting-repeat-interval"),
        Setting::UndoLevels(_) => fl!("setting-undo-levels"),
        Setting::KeyDelayMs(_) => fl!("setting-key-delay"),
        Setting::KeyboardLayout(_) => fl!("setting-keyboard-layout"),
        Setting::UnicodeInput(_) => fl!("setting-unicode-input"),
        Setting::LogStrokes(_) => fl!("setting-log-strokes"),
        Setting::LogTranslations(_) => fl!("setting-log-translations"),
    }
}

/// Returns the name of the value of a setting of a profile.
pub(crate) fn value(setting: &Setting) -> String {
    match setting {
        Setting::KeyboardLayout(None) => fl!("setting-layout-of-session"),
        Setting::BaudRate(None) => fl!("setting-speed-of-protocol"),
        Setting::Board(shape) => board(*shape),
        Setting::SpacePlacement(SpacePlacement::Before) => fl!("setting-before-words"),
        Setting::SpacePlacement(SpacePlacement::After) => fl!("setting-after-words"),
        Setting::ChordMode(ChordMode::FirstUp) => fl!("setting-first-up"),
        Setting::ChordMode(ChordMode::AllKeysUp) => fl!("setting-all-keys-up"),
        Setting::ChordMode(ChordMode::Arpeggiate) => fl!("setting-arpeggiate"),
        // The others are names, numbers and switches.
        _ => setting.to_string(),
    }
}

/// Returns the name of a shape of the keyboard.
fn board(shape: BoardShape) -> String {
    match shape {
        BoardShape::StenoMachine => fl!("setting-board-steno-machine"),
        _ => shape.label().to_owned(),
    }
}

/// Returns when a stroke ends in a chord mode.
pub(crate) fn chord_mode_hint(mode: ChordMode) -> String {
    match mode {
        ChordMode::FirstUp => fl!("setting-first-up-hint"),
        ChordMode::AllKeysUp => fl!("setting-all-keys-up-hint"),
        ChordMode::Arpeggiate => fl!("setting-arpeggiate-hint"),
    }
}

/// Returns the name of a setting of the application.
pub(crate) fn app_setting(setting: AppSetting) -> String {
    match setting {
        AppSetting::Language(_) => fl!("app-language"),
        AppSetting::Appearance(_) => fl!("app-appearance"),
        AppSetting::Layout(_) => fl!("app-layout"),
        AppSetting::AlwaysOnTop(_) => fl!("app-always-on-top"),
        AppSetting::StartMinimized(_) => fl!("app-start-minimized"),
        AppSetting::KeepRunning(_) => fl!("app-keep-running"),
        AppSetting::CheckUpdates(_) => fl!("app-check-updates"),
    }
}

/// Returns the name of the colors of the window.
pub(crate) fn appearance(appearance: Appearance) -> String {
    match appearance {
        Appearance::System => fl!("appearance-system"),
        Appearance::Light => fl!("appearance-light"),
        Appearance::Dark => fl!("appearance-dark"),
    }
}

/// Returns the name of a layout of the window.
pub(crate) fn layout(layout: WindowLayout) -> String {
    match layout {
        WindowLayout::Auto => fl!("layout-auto"),
        WindowLayout::Columns => fl!("layout-columns"),
        WindowLayout::Rows => fl!("layout-rows"),
    }
}

/// Returns what to know about the [place](qlover::config::portable::OtherPlace::note) of the settings
/// that is not in use, given it in English.
pub(crate) fn place_note(note: &str) -> String {
    match note {
        "Starts with new settings" => fl!("place-new-settings"),
        "Your settings are in the portable folder" => fl!("place-in-portable"),
        "Qlover was started with another configuration" => fl!("place-other-config"),
        "Qlover cannot write next to its program" => fl!("place-not-writable"),
        _ => note.to_owned(),
    }
}

/// Returns what a command did to a plugin, given it in English as
/// [`done`](qlover::config::plugin::child::done) returns it.
pub(crate) fn done(done: &str) -> String {
    match done {
        "updated" => fl!("done-updated"),
        "uninstalled" => fl!("done-uninstalled"),
        "downloaded" => fl!("done-downloaded"),
        "removed" => fl!("done-removed"),
        _ => fl!("done-installed"),
    }
}

/// Returns the sentence that a command did that to a plugin or a source.
pub(crate) fn plugin_done(done: &str, name: &str) -> String {
    match done {
        "updated" => fl!("plugin-updated", name = name),
        "uninstalled" => fl!("plugin-uninstalled", name = name),
        "downloaded" => fl!("plugin-downloaded", name = name),
        "removed" => fl!("plugin-removed", name = name),
        _ => fl!("plugin-installed", name = name),
    }
}
