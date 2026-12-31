//! User configuration, read from a TOML file with one profile per setup.
//!
//! The file is `config.toml` in the qlover directory, which [`Args`] can pick and which defaults to
//! `<config dir>/qlover`, where the config directory is `$XDG_CONFIG_HOME` if set to an absolute
//! path on Linux or macOS, or else `~/.config` on Linux, `~/Library/Application Support` on macOS
//! and `%APPDATA%` on Windows. A [`portable`] folder next to the program comes before that:
//!
//! ```toml
//! default_profile = "main"
//!
//! [profiles.main]
//! system = "english"
//! plover_hid = true
//! gemini_pr = false
//! serial_ports = []
//! keyboard = false
//! board = "steno-machine"
//! chord_mode = "first-up"
//! double_tap_repeat = false
//! repeat_delay_ms = 200
//! repeat_interval_ms = 30
//! dictionaries = ["user.json", { path = "main.json", enabled = false }, "builtin:numbers"]
//! space_placement = "before"
//! start_capitalized = false
//! start_attached = false
//! log_strokes = false
//! log_translations = false
//! log_file = "strokes.log"
//!
//! [keymap.english.keyboard]
//! "*" = ["t", "g", "b"]
//!
//! [app]
//! appearance = "system"
//! layout = "rows"
//! always_on_top = false
//! start_minimized = false
//! keep_running = true
//! ```
//!
//! `plover_hid` reads every Plover HID device, `gemini_pr` every USB serial port and those of
//! `serial_ports`, such as `/dev/ttyS0`, and `keyboard` every ordinary one, as in [`Inputs`].
//! `board` is the keyboard that strokes show on, `steno-machine`, `uni-v4`, `polyglot`,
//! `asterisk`, which is Picosteno too, `leversteno`, `multisteno`, `ecosteno`, `jarne`, `jaffle`,
//! `mejiro-31` or `keyboard`.
//!
//! `system` names a system file as in [`data`](crate::model::systems::data): one of a
//! [`plugin`], as `<plugin>/<system>` or `<system>` alone, or one of the user, as
//! [`Config::load_system`] finds it. Dictionary paths are relative to the directory of the file,
//! and earlier dictionaries take precedence. `system:<path>` names a dictionary in the folder of
//! the system, which is only read, and `builtin:<name>` a [`Builtin`] one. A dictionary written as
//! a table with `enabled = false` is read but does not translate, as a dictionary unchecked in
//! Plover. Every field is optional: the system defaults to [`DEFAULT_SYSTEM`], and missing
//! dictionaries are read as the default dictionaries of the system. The output settings are
//! Plover's: spaces `before` or `after` words, and whether the first word is capitalized or
//! attached to the text before it, all off by default. Double-tap repeat is Plover HID's: a chord
//! stroked, then pressed again and held past the delay, repeats at each interval. Strokes and
//! translations are logged to `log_file` as Plover does.
//!
//! `keymap` has a table for each system, by its name as in a profile, which all profiles with the
//! system share. It changes which keys of `plover-hid`, `gemini-pr` or `keyboard` press the steno
//! keys it lists, as in [`DeviceKeys::remap`](crate::model::keymap::DeviceKeys::remap).
//!
//! `app` holds the [`AppSettings`], which all profiles share and only the GUI follows.

pub mod app;
pub mod command;
mod lenient;
pub mod plugin;
pub mod portable;
mod schema;
#[cfg(test)]
pub(crate) mod test;

use std::{
    ffi::OsString,
    fmt, fs, io,
    num::NonZeroUsize,
    panic,
    path::{Path, PathBuf},
    process,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use indexmap::IndexMap;
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor, value::MapAccessDeserializer},
};
use thiserror::Error;

use crate::{
    config::{
        app::{AppSetting, AppSettings},
        plugin::{PLUGIN_FILE, Plugin, PluginCommand, PluginError},
    },
    input::{
        Inputs, Machine,
        chord::{ChordMode, Repeat},
    },
    model::{
        board::BoardShape,
        dictionary::{self, Builtin, Dictionaries, EntryChange, StenoDictionary},
        formatting::FormatOptions,
        keymap::{Keymap, Keymaps},
        keys::StenoKeyboardLayout,
        orthography::OrthographyError,
        program::wasm::ProgramError,
        systems::{
            StenoSystem,
            data::{DataSystem, SystemError, SystemFiles},
        },
        translation::UNDO_LEVELS,
    },
    stroke_log::LogOptions,
};

/// Name of the file that defines a system in its folder.
pub const SYSTEM_FILE: &str = "system.toml";

/// System of a profile that names none.
pub const DEFAULT_SYSTEM: &str = "english";

/// Environment variable with a folder of plugins to look in before the others.
pub const PLUGINS_VAR: &str = "QLOVER_PLUGINS";

/// Whether [`Config::take_plugins_beside`] was called.
static PLUGINS_BESIDE: AtomicBool = AtomicBool::new(false);

/// Name of the folders that hold a folder for each plugin.
const PLUGINS_DIR: &str = "plugins";

/// Name of the file of the [`AppState`](crate::state::AppState).
const STATE_FILE: &str = "state.toml";

/// Name of the folder with the dictionaries of the user, next to the configuration file.
const DICTIONARIES_DIR: &str = "dict";

/// Name of the folder with the systems of the user, next to the configuration file.
const SYSTEMS_DIR: &str = "systems";

/// Name of the plugin with [`DEFAULT_SYSTEM`], the last part of its URL.
pub const DEFAULT_PLUGIN: &str = "qlover-defaults";

/// URL that [`DEFAULT_PLUGIN`] installs from.
pub const DEFAULT_PLUGIN_URL: &str = "https://github.com/toyboot4e/qlover-defaults";

/// Name of the profile used when the file names no default profile.
pub const DEFAULT_PROFILE: &str = "default";

/// Name of the configuration file in its directory.
pub const CONFIG_FILE: &str = "config.toml";

/// Error of reading or writing the configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The platform has no configuration directory, and no file was given.
    #[error("no configuration directory on this platform")]
    NoConfigDir,

    /// Reading a file failed.
    #[error("cannot read {}", path.display())]
    Read {
        /// File that was read.
        path: PathBuf,
        /// Error of the read.
        #[source]
        source: io::Error,
    },

    /// The configuration file is not valid.
    #[error("invalid configuration in {}", path.display())]
    Parse {
        /// Configuration file.
        path: PathBuf,
        /// Error of the parser.
        #[source]
        source: toml::de::Error,
    },

    /// A field or an element of a list in the configuration file is not valid, and reads as if it
    /// was not there.
    #[error("line {line} of {} is ignored: {message}", path.display())]
    Ignored {
        /// Configuration file.
        path: PathBuf,
        /// Line of the error, from 1.
        line: usize,
        /// What is wrong.
        message: String,
    },

    /// The configuration file is not valid TOML, found while editing it.
    #[error("invalid configuration in {}", path.display())]
    Edit {
        /// Configuration file.
        path: PathBuf,
        /// Error of the parser.
        #[source]
        source: toml_edit::TomlError,
    },

    /// The profile is not in the configuration.
    #[error("no profile named {name:?} in {}", path.display())]
    UnknownProfile {
        /// Name of the profile.
        name: String,
        /// Configuration file.
        path: PathBuf,
    },

    /// A dictionary is not a valid Plover JSON dictionary.
    #[error("invalid dictionary {}", path.display())]
    Dictionary {
        /// Dictionary file.
        path: PathBuf,
        /// Error of the parser.
        #[source]
        source: serde_json::Error,
    },

    /// A `system.toml` file does not define a valid system.
    #[error("invalid system {}", path.display())]
    System {
        /// System file.
        path: PathBuf,
        /// Error of the system.
        #[source]
        source: SystemError,
    },

    /// The program of a system cannot run.
    #[error("invalid program {}", path.display())]
    Program {
        /// WebAssembly module.
        path: PathBuf,
        /// Error of the program.
        #[source]
        source: ProgramError,
    },

    /// A `plugin.toml` file does not define a valid plugin.
    #[error("invalid plugin {}", path.display())]
    Plugin {
        /// Plugin file.
        path: PathBuf,
        /// Error of the plugin.
        #[source]
        source: PluginError,
    },

    /// A source of a plugin, which a system or dictionary needs, is not in the folder of the
    /// plugin.
    #[error(
        "source {name} is missing: run `qlover plugin fetch \"{}\"{}`",
        plugin.display(),
        if *is_optional { format!(" {name}") } else { String::new() }
    )]
    MissingSource {
        /// Name of the source.
        name: String,
        /// Folder of the plugin.
        plugin: PathBuf,
        /// Whether it is fetched only when asked for by its name.
        is_optional: bool,
    },

    /// Neither the user nor a plugin has the system of a profile.
    #[error("no system {name}{}", install_hint(*install))]
    UnknownSystem {
        /// System that the profile names.
        name: SystemSource,
        /// Whether the plugin with the default system is missing.
        install: bool,
    },

    /// Several plugins have a system that a profile names without the plugin.
    #[error("several plugins have a system {name}: pick one of {}", among.join(", "))]
    AmbiguousSystem {
        /// System that the profile names.
        name: SystemSource,
        /// Full names of the systems.
        among: Vec<String>,
    },

    /// No plugin has a dictionary of a profile.
    #[error("no plugin has a dictionary {0}")]
    UnknownDictionary(String),

    /// Several plugins have a dictionary that a profile names without the plugin.
    #[error("several plugins have a dictionary {name}: pick one of {}", among.join(", "))]
    AmbiguousDictionary {
        /// Dictionary that the profile names.
        name: String,
        /// Full names of the dictionaries.
        among: Vec<String>,
    },

    /// The user has a system both as a file and as a folder.
    #[error("system {name} is both {} and {}", file.display(), folder.display())]
    SystemTwice {
        /// System that the profile names.
        name: SystemSource,
        /// System file with the name of the system.
        file: PathBuf,
        /// System file in the folder with the name of the system.
        folder: PathBuf,
    },

    /// What the user changed in the keymaps of a system does not fit it.
    #[error("invalid keymap of the system {system}")]
    Keymap {
        /// System of the keymap.
        system: SystemSource,
        /// Error of the keymap.
        #[source]
        source: SystemError,
    },

    /// A word list of an orthography is not valid.
    #[error("invalid word list {}", path.display())]
    WordList {
        /// Word list file.
        path: PathBuf,
        /// Error of the word list.
        #[source]
        source: OrthographyError,
    },

    /// A key that should hold a table holds something else, found while editing the file.
    #[error("{key} in {} is not a table", path.display())]
    NotATable {
        /// Configuration file.
        path: PathBuf,
        /// Dotted key of the value.
        key: String,
    },

    /// A profile to add or rename has a blank name.
    #[error("a profile needs a name")]
    NoProfileName,

    /// A profile to add or rename has the name of another.
    #[error("there is a profile named {0:?} already")]
    ProfileTwice(String),

    /// The only profile cannot be removed.
    #[error("{0:?} is the only profile")]
    OnlyProfile(String),

    /// A dictionary to add has a name that no [`Builtin`] has.
    #[error("{0}")]
    UnknownBuiltin(String),

    /// A dictionary to add is in the profile already.
    #[error("{0} is in the profile already")]
    DictionaryTwice(DictionarySource),

    /// The new name of a dictionary is no name of a file.
    #[error("invalid name of a dictionary: {0:?}")]
    DictionaryName(String),

    /// The dictionary is not a file next to the configuration, so that others may use it.
    #[error("{0} is not in the configuration folder")]
    ForeignDictionary(DictionarySource),

    /// Another file has the new name of a dictionary.
    #[error("{} exists already", .0.display())]
    FileExists(PathBuf),

    /// Renaming a dictionary failed.
    #[error("cannot rename {}", path.display())]
    Rename {
        /// File to rename.
        path: PathBuf,
        /// Error of the system.
        #[source]
        source: io::Error,
    },

    /// Writing the configuration file or a dictionary failed.
    #[error("cannot write {}", path.display())]
    Write {
        /// File written.
        path: PathBuf,
        /// Error of the write.
        #[source]
        source: io::Error,
    },
}

impl ConfigError {
    /// Returns the folder of the plugin that cannot be read, if that is the error.
    pub fn plugin_dir(&self) -> Option<&Path> {
        match self {
            Self::Read { path, .. } | Self::Plugin { path, .. } if path.ends_with(PLUGIN_FILE) => {
                path.parent()
            }
            _ => None,
        }
    }
}

/// Returns the system that a source names among those of plugins, or `None` if there is none.
///
/// # Errors
///
/// Returns [`ConfigError::AmbiguousSystem`] if there are several.
fn only(
    source: &SystemSource,
    mut systems: Vec<FoundSystem>,
) -> Result<Option<FoundSystem>, ConfigError> {
    if systems.len() > 1 {
        return Err(ConfigError::AmbiguousSystem {
            name: source.clone(),
            among: systems.iter().map(|s| s.name.to_string()).collect(),
        });
    }
    Ok(systems.pop())
}

/// Returns the end of [`ConfigError::UnknownSystem`]: how to get the plugin with the default
/// system, if it is missing.
fn install_hint(install: bool) -> String {
    if !install {
        return String::new();
    }
    format!(": run `qlover plugin install {DEFAULT_PLUGIN_URL}`")
}

/// Contents of the configuration file.
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    /// Profile used when none is given, [`DEFAULT_PROFILE`] if `None`.
    #[cfg_attr(
        test,
        schemars(description = "Profile used when none is given, `default` if left out.")
    )]
    default_profile: Option<String>,
    /// Settings of the application.
    #[serde(default)]
    app: AppSettings,
    /// Profiles by name, in the order of the file.
    #[serde(default)]
    profiles: IndexMap<String, Profile>,
    /// Keys of each kind of device for the steno keys that differ from those of a system, by the
    /// name of the system.
    #[serde(default)]
    keymap: IndexMap<String, Keymaps>,
}

/// Settings of one setup.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct Profile {
    /// Steno system.
    pub system: SystemSource,
    /// Whether strokes come from every Plover HID device.
    pub plover_hid: bool,
    /// Whether strokes come from Gemini PR devices, by opening every USB serial port.
    pub gemini_pr: bool,
    /// Serial ports of Gemini PR devices that are not at USB, such as `/dev/ttyS0`.
    pub serial_ports: Vec<String>,
    /// Whether strokes come from every ordinary keyboard too, which then types no letters.
    pub keyboard: bool,
    /// Keyboard that strokes show on.
    pub board: BoardShape,
    /// When chords are reported.
    pub chord_mode: ChordMode,
    /// Whether a chord stroked and then held repeats.
    pub double_tap_repeat: bool,
    /// Milliseconds a chord is held before it repeats.
    pub repeat_delay_ms: u64,
    /// Milliseconds between repeats.
    pub repeat_interval_ms: u64,
    /// Dictionaries, the first taking precedence, or `None` for the defaults of the system.
    #[cfg_attr(
        test,
        schemars(
            description = "Dictionaries, the first taking precedence. Those of the system if left out."
        )
    )]
    pub dictionaries: Option<Vec<DictionaryConfig>>,
    /// Whether spaces go before or after words.
    pub space_placement: SpacePlacement,
    /// Whether the first word is capitalized.
    pub start_capitalized: bool,
    /// Whether the first word attaches to the text before it.
    pub start_attached: bool,
    /// Number of strokes that undo can erase at least.
    pub undo_levels: NonZeroUsize,
    /// Milliseconds to wait after each key typed.
    pub key_delay_ms: u64,
    /// Keyboard layout of the session, such as `de` or `de(neo)`, or `None` for that of
    /// `XKB_DEFAULT_LAYOUT`.
    ///
    /// Only output through uinput on Linux depends on it.
    #[cfg_attr(
        test,
        schemars(
            description = "Keyboard layout of the session, such as `de` or `de(neo)`, that of `XKB_DEFAULT_LAYOUT` if left out. Only output through uinput on Linux depends on it."
        )
    )]
    pub keyboard_layout: Option<String>,
    /// Whether strokes are logged to the file.
    pub log_strokes: bool,
    /// Whether translations are logged to the file.
    pub log_translations: bool,
    /// File that strokes and translations are logged to.
    pub log_file: PathBuf,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            system: SystemSource::default(),
            plover_hid: true,
            gemini_pr: false,
            serial_ports: Vec::new(),
            keyboard: false,
            board: BoardShape::default(),
            chord_mode: ChordMode::default(),
            double_tap_repeat: false,
            repeat_delay_ms: 200,
            repeat_interval_ms: 30,
            dictionaries: None,
            space_placement: SpacePlacement::Before,
            start_capitalized: false,
            start_attached: false,
            undo_levels: const { NonZeroUsize::new(UNDO_LEVELS).unwrap() },
            key_delay_ms: 0,
            keyboard_layout: None,
            log_strokes: false,
            log_translations: false,
            log_file: "strokes.log".into(),
        }
    }
}

/// Value of one of the settings of a [`Profile`] that a user interface changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    /// Steno system.
    System(SystemSource),
    /// Whether strokes come from every Plover HID device.
    PloverHid(bool),
    /// Whether strokes come from the Gemini PR devices at the serial ports.
    GeminiPr(bool),
    /// Whether strokes come from every ordinary keyboard too.
    Keyboard(bool),
    /// Keyboard that strokes show on.
    Board(BoardShape),
    /// When chords are reported.
    ChordMode(ChordMode),
    /// Whether spaces go before or after words.
    SpacePlacement(SpacePlacement),
    /// Whether the first word is capitalized.
    StartCapitalized(bool),
    /// Whether the first word attaches to the text before it.
    StartAttached(bool),
    /// Whether a chord stroked and then held repeats.
    DoubleTapRepeat(bool),
    /// Milliseconds a chord is held before it repeats.
    RepeatDelayMs(u64),
    /// Milliseconds between repeats.
    RepeatIntervalMs(u64),
    /// Number of strokes that undo can erase at least.
    UndoLevels(NonZeroUsize),
    /// Milliseconds to wait after each key typed.
    KeyDelayMs(u64),
    /// Keyboard layout to type by, or `None` for that of the environment.
    KeyboardLayout(Option<String>),
    /// Whether strokes are logged to the file.
    LogStrokes(bool),
    /// Whether translations are logged to the file.
    LogTranslations(bool),
}

impl Setting {
    /// Returns the key of the setting in the configuration file.
    pub fn key(&self) -> &'static str {
        match self {
            Self::System(_) => "system",
            Self::PloverHid(_) => "plover_hid",
            Self::GeminiPr(_) => "gemini_pr",
            Self::Keyboard(_) => "keyboard",
            Self::Board(_) => "board",
            Self::ChordMode(_) => "chord_mode",
            Self::SpacePlacement(_) => "space_placement",
            Self::StartCapitalized(_) => "start_capitalized",
            Self::StartAttached(_) => "start_attached",
            Self::DoubleTapRepeat(_) => "double_tap_repeat",
            Self::RepeatDelayMs(_) => "repeat_delay_ms",
            Self::RepeatIntervalMs(_) => "repeat_interval_ms",
            Self::UndoLevels(_) => "undo_levels",
            Self::KeyDelayMs(_) => "key_delay_ms",
            Self::KeyboardLayout(_) => "keyboard_layout",
            Self::LogStrokes(_) => "log_strokes",
            Self::LogTranslations(_) => "log_translations",
        }
    }

    /// Returns what a user interface calls the setting.
    pub fn label(&self) -> &'static str {
        match self {
            Self::System(_) => "System",
            Self::PloverHid(_) => "Use Plover HID keyboards",
            Self::GeminiPr(_) => "Use Gemini PR keyboards",
            Self::Keyboard(_) => "Use ordinary keyboards",
            Self::Board(_) => "Keyboard display",
            Self::ChordMode(_) => "Chord mode",
            Self::SpacePlacement(_) => "Spaces go",
            Self::StartCapitalized(_) => "Capitalize the first word",
            Self::StartAttached(_) => "Attach the first word",
            Self::DoubleTapRepeat(_) => "Repeat a chord tapped and held",
            Self::RepeatDelayMs(_) => "Delay before repeating (ms)",
            Self::RepeatIntervalMs(_) => "Time between repeats (ms)",
            Self::UndoLevels(_) => "Strokes to undo",
            Self::KeyDelayMs(_) => "Delay after each key (ms)",
            Self::KeyboardLayout(_) => "Keyboard layout",
            Self::LogStrokes(_) => "Log strokes to a file",
            Self::LogTranslations(_) => "Log translations to a file",
        }
    }

    /// Returns the title of the settings that a user interface shows this one with.
    pub fn section(&self) -> &'static str {
        match self {
            Self::PloverHid(_) | Self::GeminiPr(_) | Self::Keyboard(_) | Self::Board(_) => {
                "Devices"
            }
            Self::System(_)
            | Self::ChordMode(_)
            | Self::DoubleTapRepeat(_)
            | Self::RepeatDelayMs(_)
            | Self::RepeatIntervalMs(_) => "System",
            Self::SpacePlacement(_)
            | Self::StartCapitalized(_)
            | Self::StartAttached(_)
            | Self::UndoLevels(_)
            | Self::KeyDelayMs(_)
            | Self::KeyboardLayout(_) => "Output",
            Self::LogStrokes(_) | Self::LogTranslations(_) => "Log files",
        }
    }

    /// Returns the setting that turns a kind of device on or off.
    pub fn of_machine(machine: Machine, on: bool) -> Self {
        match machine {
            Machine::PloverHid => Self::PloverHid(on),
            Machine::GeminiPr => Self::GeminiPr(on),
            Machine::Keyboard => Self::Keyboard(on),
        }
    }

    /// Returns which devices the setting has no effect on, for a user interface to tell, or `None`
    /// if it does not depend on the device.
    pub fn note(&self) -> Option<&'static str> {
        match self {
            Self::ChordMode(_) => {
                Some("No effect on Gemini PR. Arpeggiate is for ordinary keyboards only.")
            }
            Self::DoubleTapRepeat(_) | Self::RepeatDelayMs(_) | Self::RepeatIntervalMs(_) => {
                Some("No effect on Gemini PR.")
            }
            _ => None,
        }
    }

    /// Returns the keyboard layouts to pick from: that of the environment, those of the system, and
    /// the one in use if the system does not list it.
    pub fn keyboard_layouts(current: Option<&str>) -> Vec<Option<String>> {
        let mut layouts = crate::output::layout::installed();
        if let Some(current) = current
            && !layouts.iter().any(|layout| layout == current)
        {
            layouts.insert(0, current.to_owned());
        }
        [None]
            .into_iter()
            .chain(layouts.into_iter().map(Some))
            .collect()
    }

    /// Changes the setting of a [`Profile`].
    pub fn apply(self, profile: &mut Profile) {
        match self {
            Self::System(source) => profile.system = source,
            Self::PloverHid(on) => profile.plover_hid = on,
            Self::GeminiPr(on) => profile.gemini_pr = on,
            Self::Keyboard(on) => profile.keyboard = on,
            Self::Board(shape) => profile.board = shape,
            Self::ChordMode(mode) => profile.chord_mode = mode,
            Self::SpacePlacement(placement) => profile.space_placement = placement,
            Self::StartCapitalized(on) => profile.start_capitalized = on,
            Self::StartAttached(on) => profile.start_attached = on,
            Self::DoubleTapRepeat(on) => profile.double_tap_repeat = on,
            Self::RepeatDelayMs(ms) => profile.repeat_delay_ms = ms,
            Self::RepeatIntervalMs(ms) => profile.repeat_interval_ms = ms,
            Self::UndoLevels(levels) => profile.undo_levels = levels,
            Self::KeyDelayMs(ms) => profile.key_delay_ms = ms,
            Self::KeyboardLayout(layout) => profile.keyboard_layout = layout,
            Self::LogStrokes(on) => profile.log_strokes = on,
            Self::LogTranslations(on) => profile.log_translations = on,
        }
    }

    /// Returns the value as the configuration file has it, or `None` for one that is left out.
    fn to_toml(&self) -> Option<toml_edit::Value> {
        // TOML has no larger numbers.
        let number = |n: u64| i64::try_from(n).unwrap_or(i64::MAX).into();
        Some(match *self {
            Self::System(ref source) => source.to_string().into(),
            Self::KeyboardLayout(ref layout) => layout.as_deref()?.into(),
            Self::Board(shape) => shape.name().into(),
            Self::ChordMode(mode) => mode.name().into(),
            Self::SpacePlacement(placement) => placement.name().into(),
            Self::PloverHid(on)
            | Self::GeminiPr(on)
            | Self::Keyboard(on)
            | Self::StartCapitalized(on)
            | Self::StartAttached(on)
            | Self::DoubleTapRepeat(on)
            | Self::LogStrokes(on)
            | Self::LogTranslations(on) => on.into(),
            Self::RepeatDelayMs(n) | Self::RepeatIntervalMs(n) | Self::KeyDelayMs(n) => number(n),
            Self::UndoLevels(n) => number(n.get() as u64),
        })
    }
}

impl fmt::Display for Setting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System(source) => write!(f, "{source}"),
            Self::KeyboardLayout(layout) => {
                f.write_str(layout.as_deref().unwrap_or("of the environment"))
            }
            Self::Board(shape) => f.write_str(shape.label()),
            Self::ChordMode(mode) => f.write_str(mode.name()),
            Self::SpacePlacement(placement) => write!(f, "{} words", placement.name()),
            Self::PloverHid(on)
            | Self::GeminiPr(on)
            | Self::Keyboard(on)
            | Self::StartCapitalized(on)
            | Self::StartAttached(on)
            | Self::DoubleTapRepeat(on)
            | Self::LogStrokes(on)
            | Self::LogTranslations(on) => f.write_str(if *on { "on" } else { "off" }),
            Self::RepeatDelayMs(n) | Self::RepeatIntervalMs(n) | Self::KeyDelayMs(n) => {
                write!(f, "{n}")
            }
            Self::UndoLevels(n) => write!(f, "{n}"),
        }
    }
}

/// Sets a value of a TOML table, keeping the space and the comments around it.
fn set_value(table: &mut dyn toml_edit::TableLike, key: &str, mut value: toml_edit::Value) {
    match table.get_mut(key).and_then(toml_edit::Item::as_value_mut) {
        Some(old) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        None => {
            table.insert(key, toml_edit::Item::Value(value));
        }
    }
}

/// Sorts the tables of the profiles in a file by a list of their names, with others at the end.
///
/// The profiles take the places of each other, so that what is between them stays there.
fn order_profiles(doc: &mut toml_edit::DocumentMut, names: &[&str]) {
    let place = |key: &toml_edit::Key| {
        let place = names.iter().position(|n| *n == key.get());
        place.unwrap_or(names.len())
    };
    let profiles = match doc.get_mut("profiles") {
        Some(toml_edit::Item::Table(profiles)) => profiles,
        Some(toml_edit::Item::Value(toml_edit::Value::InlineTable(profiles))) => {
            profiles.sort_values_by(|a, _, b, _| place(a).cmp(&place(b)));
            return;
        }
        _ => return,
    };
    let order = |profiles: &toml_edit::Table| {
        let names = profiles.iter().map(|(name, _)| name.to_owned());
        names.collect::<Vec<_>>()
    };
    let before = order(profiles);
    profiles.sort_values_by(|a, _, b, _| place(a).cmp(&place(b)));
    if order(profiles) == before {
        return;
    }
    let mut positions = Vec::new();
    let mut headers = Vec::new();
    for name in &before {
        if let Some(table) = profiles.get(name).and_then(toml_edit::Item::as_table) {
            let start = positions.len();
            list_positions(table, &mut positions);
            if !table.is_implicit() {
                // A new table goes to the end.
                let position = positions[start..].iter().min().copied();
                headers.push((position.unwrap_or(isize::MAX), blank_lines(table).0));
            }
        }
    }
    positions.sort_unstable();
    headers.sort_by_key(|(position, _)| *position);
    let mut positions = positions.into_iter();
    let mut headers = headers.into_iter();
    for (_, item) in profiles.iter_mut() {
        if let Some(table) = item.as_table_mut() {
            set_positions(table, &mut positions);
            if !table.is_implicit()
                && let Some((_, blank)) = headers.next()
            {
                let prefix = blank + &blank_lines(table).1;
                table.decor_mut().set_prefix(prefix);
            }
        }
    }
}

/// Splits what is above the header of a TOML table into its first line breaks and the comments.
fn blank_lines(table: &toml_edit::Table) -> (String, String) {
    let prefix = table.decor().prefix();
    let prefix = prefix.map_or("\n", |prefix| prefix.as_str().unwrap_or_default());
    let comments = prefix.trim_start_matches(['\r', '\n']);
    let blank = &prefix[..prefix.len() - comments.len()];
    (blank.to_owned(), comments.to_owned())
}

/// Lists the places in the file of a TOML table and the tables in it.
fn list_positions(table: &toml_edit::Table, positions: &mut Vec<isize>) {
    positions.extend(table.position());
    for (_, item) in table {
        for table in tables_of(item) {
            list_positions(table, positions);
        }
    }
}

/// Gives a TOML table and the tables in it the next places in the file, if they had any.
fn set_positions(table: &mut toml_edit::Table, positions: &mut impl Iterator<Item = isize>) {
    if table.position().is_some() {
        table.set_position(positions.next());
    }
    for (_, item) in table.iter_mut() {
        for table in tables_of_mut(item) {
            set_positions(table, positions);
        }
    }
}

/// Returns the tables that an item of a TOML table is or lists, but no inline ones.
fn tables_of(item: &toml_edit::Item) -> Vec<&toml_edit::Table> {
    match item {
        toml_edit::Item::Table(table) => vec![table],
        toml_edit::Item::ArrayOfTables(tables) => tables.iter().collect(),
        _ => Vec::new(),
    }
}

/// Returns the tables of [`tables_of`] to change.
fn tables_of_mut(item: &mut toml_edit::Item) -> Vec<&mut toml_edit::Table> {
    match item {
        toml_edit::Item::Table(table) => vec![table],
        toml_edit::Item::ArrayOfTables(tables) => tables.iter_mut().collect(),
        _ => Vec::new(),
    }
}

/// Drops the places in the file of a TOML table and the tables in it, so that they stay together.
fn forget_positions(table: &mut toml_edit::Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        for table in tables_of_mut(item) {
            forget_positions(table);
        }
    }
}

/// Where spaces go between words, as Plover's space placement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema, serde::Serialize))]
#[serde(rename_all = "lowercase")]
pub enum SpacePlacement {
    /// Before each word, Plover's default.
    #[default]
    Before,
    /// After each word.
    After,
}

impl SpacePlacement {
    /// Every [`SpacePlacement`], in the order that a user interface lists them.
    pub const ALL: [Self; 2] = [Self::Before, Self::After];

    /// Returns the name of the placement in the configuration file, such as `before`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

impl Profile {
    /// Returns the settings that a user interface changes, in the order that it lists them.
    ///
    /// The keyboard layout is among them only where
    /// [`layout::is_used`](crate::output::layout::is_used).
    pub fn settings(&self) -> Vec<Setting> {
        let keyboard_layout = crate::output::layout::is_used()
            .then(|| Setting::KeyboardLayout(self.keyboard_layout.clone()));
        [
            Setting::PloverHid(self.plover_hid),
            Setting::GeminiPr(self.gemini_pr),
            Setting::Keyboard(self.keyboard),
            Setting::Board(self.board),
            Setting::System(self.system.clone()),
            Setting::ChordMode(self.chord_mode),
            Setting::DoubleTapRepeat(self.double_tap_repeat),
            Setting::RepeatDelayMs(self.repeat_delay_ms),
            Setting::RepeatIntervalMs(self.repeat_interval_ms),
            Setting::SpacePlacement(self.space_placement),
            Setting::StartCapitalized(self.start_capitalized),
            Setting::StartAttached(self.start_attached),
            Setting::UndoLevels(self.undo_levels),
            Setting::KeyDelayMs(self.key_delay_ms),
        ]
        .into_iter()
        .chain(keyboard_layout)
        .chain([
            Setting::LogStrokes(self.log_strokes),
            Setting::LogTranslations(self.log_translations),
        ])
        .collect()
    }

    /// Returns the devices to connect to.
    pub fn inputs(&self) -> Inputs {
        Inputs {
            plover_hid: self.plover_hid,
            gemini_pr: self.gemini_pr,
            keyboard: self.keyboard,
            serial_ports: self.serial_ports.clone(),
        }
    }

    /// Returns the double-tap [`Repeat`], or `None` if off.
    pub fn repeat(&self) -> Option<Repeat> {
        self.double_tap_repeat.then(|| Repeat {
            delay: Duration::from_millis(self.repeat_delay_ms),
            interval: Duration::from_millis(self.repeat_interval_ms),
        })
    }

    /// Returns what to log, with the path of the file resolved against a directory.
    pub fn log_options(&self, dir: &Path) -> LogOptions {
        LogOptions {
            path: dir.join(&self.log_file),
            strokes: self.log_strokes,
            translations: self.log_translations,
        }
    }

    /// Returns the [`FormatOptions`] of the output settings.
    pub fn format_options(&self) -> FormatOptions {
        FormatOptions {
            spaces_after: self.space_placement == SpacePlacement::After,
            start_capitalized: self.start_capitalized,
            start_attached: self.start_attached,
        }
    }
}

/// Steno system as a [`Profile`] names it, which [`Config::load_system`] finds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema, serde::Serialize))]
#[serde(transparent)]
#[cfg_attr(
    test,
    schemars(
        description = "Steno system: `<plugin>/<system>`, the name of a system, or the path of its file."
    )
)]
pub struct SystemSource(pub PathBuf);

impl Default for SystemSource {
    fn default() -> Self {
        Self(DEFAULT_SYSTEM.into())
    }
}

impl fmt::Display for SystemSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}

/// System file that a [`SystemSource`] names.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FoundSystem {
    /// Full name of the system: with its plugin, if it is of one.
    name: SystemSource,
    /// System file.
    path: PathBuf,
    /// Plugin of the system, or `None` for a system of the user.
    plugin: Option<Arc<Plugin>>,
}

impl FoundSystem {
    /// Returns the systems of a [`Plugin`].
    fn of_plugin(plugin: &Arc<Plugin>) -> impl Iterator<Item = Self> {
        plugin.systems.iter().map(|(name, path)| Self {
            name: SystemSource(format!("{}/{name}", plugin.name).into()),
            path: plugin.dir.join(path),
            plugin: Some(Arc::clone(plugin)),
        })
    }

    /// Returns whether the system needs no optional source that is not fetched.
    ///
    /// One that is not valid is ready too, so that its error shows.
    fn is_ready(&self) -> bool {
        let lacks_some = |plugin: &Arc<Plugin>| plugin.optional_sources().any(|s| !s.fetched);
        // Most plugins have all, and need no reading.
        !self.plugin.as_ref().is_some_and(lacks_some)
            || !matches!(
                self.read(),
                Err(ConfigError::MissingSource {
                    is_optional: true,
                    ..
                })
            )
    }

    /// Reads the system.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not valid, or if it names a file
    /// out of its plugin or in a missing source.
    fn read(&self) -> Result<DataSystem, ConfigError> {
        let text = fs::read_to_string(&self.path).map_err(|source| ConfigError::Read {
            path: self.path.clone(),
            source,
        })?;
        let invalid = |source| ConfigError::System {
            path: self.path.clone(),
            source,
        };
        let mut system = DataSystem::from_toml(&text).map_err(invalid)?;
        system.files.dir = self.path.parent().unwrap_or(Path::new("")).to_owned();
        let Some(plugin) = &self.plugin else {
            return Ok(system);
        };
        system.files.sources = plugin.source_dirs();
        let dir = system.files.dir.strip_prefix(&plugin.dir);
        let dir = dir.unwrap_or(Path::new(""));
        let dictionaries = system.default_dictionaries().iter().map(String::as_str);
        for file in dictionaries
            .filter(|name| !name.starts_with("builtin:"))
            .chain(system.word_list())
            .chain(system.program_file())
        {
            let in_source = system.files.in_source(file);
            let leaves = match in_source {
                Some((_, path)) => plugin::leaves(Path::new(path)),
                None => plugin::leaves(&dir.join(file)),
            };
            if leaves {
                return Err(invalid(SystemError::Outside(file.to_owned())));
            }
            if let Some((source, _)) = in_source
                && !source.is_dir()
            {
                let name = source.file_name().unwrap_or_default().to_string_lossy();
                return Err(ConfigError::MissingSource {
                    is_optional: plugin.is_optional(&name),
                    name: name.into_owned(),
                    plugin: plugin.dir.clone(),
                });
            }
        }
        Ok(system)
    }
}

/// Dictionary of a [`Profile`]: a file, one of the system or of a plugin, or a [`Builtin`] one.
///
/// # Serialization format
///
/// A source is serialized as `builtin:<name>`, `system:<path>`, `plugin:<plugin>/<name>`, or
/// `plugin:<name>` if only one plugin has it, or the path of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum DictionarySource {
    /// File in Plover JSON format, a `.modal` one of the plugin `plover-modal-dictionary`, or a
    /// `.banks` one, as [`StenoDictionary::from_banks_json`] reads it.
    File(PathBuf),
    /// File of the system, as [`SystemFiles::path`] finds it, which is only read.
    System(PathBuf),
    /// Dictionary of a [`Plugin`] by its name, which is only read.
    Plugin(String),
    /// Dictionary built into qlover.
    Builtin(Builtin),
}

impl TryFrom<String> for DictionarySource {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        if let Some(path) = s.strip_prefix("system:") {
            return Ok(Self::System(path.into()));
        }
        if let Some(name) = s.strip_prefix("plugin:") {
            return Ok(Self::Plugin(name.to_owned()));
        }
        match s.strip_prefix("builtin:") {
            Some(name) => Builtin::from_name(name)
                .map(Self::Builtin)
                .ok_or_else(|| format!("unknown builtin dictionary: {name}")),
            None => Ok(Self::File(PathBuf::from(s))),
        }
    }
}

impl fmt::Display for DictionarySource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path) => write!(f, "{}", path.display()),
            Self::System(path) => write!(f, "system:{}", path.display()),
            Self::Plugin(name) => write!(f, "plugin:{name}"),
            Self::Builtin(builtin) => write!(f, "builtin:{}", builtin.name()),
        }
    }
}

/// Format of a dictionary file, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DictionaryFormat {
    /// Plover JSON, that of any other extension.
    Json,
    /// `.modal` file of the plugin `plover-modal-dictionary`.
    Modal,
    /// `.banks` file, as [`StenoDictionary::from_banks_json`] reads it.
    Banks,
}

impl DictionaryFormat {
    /// Returns the format of a file.
    fn of(path: &Path) -> Self {
        match path.extension().and_then(|e| e.to_str()) {
            Some("modal") => Self::Modal,
            Some("banks") => Self::Banks,
            _ => Self::Json,
        }
    }
}

impl DictionarySource {
    /// Returns the path of the file if it is in Plover JSON format, which new entries can go to.
    pub fn writable(&self) -> Option<&Path> {
        match self {
            Self::File(path) if DictionaryFormat::of(path) == DictionaryFormat::Json => Some(path),
            _ => None,
        }
    }

    /// Returns the names of the dictionary files right in a folder, sorted, or none if it cannot be
    /// read.
    pub(crate) fn names_in(dir: &Path) -> Vec<PathBuf> {
        let is_dictionary = |path: &Path| {
            let extension = path.extension().and_then(|e| e.to_str());
            matches!(extension, Some("json" | "modal" | "banks"))
        };
        let mut names = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| PathBuf::from(entry.file_name()))
            .filter(|name| is_dictionary(name))
            .collect::<Vec<_>>();
        names.sort_unstable();
        names
    }

    /// Returns the dictionary files in the folder of a system, sorted by name, then its default
    /// ones from elsewhere.
    pub fn of_system(system: &DataSystem) -> Vec<Self> {
        let mut names = Self::names_in(system.files().dir());
        for name in system.default_dictionaries() {
            let path = PathBuf::from(name);
            let is_elsewhere = ["builtin:", "plugin:"].iter().any(|p| name.starts_with(p));
            if !is_elsewhere && !names.contains(&path) {
                names.push(path);
            }
        }
        names.into_iter().map(Self::System).collect()
    }

    /// Returns the path of the file, given those of the system, or `None` if there is none.
    pub(crate) fn path(&self, files: &SystemFiles) -> Option<PathBuf> {
        match self {
            Self::File(path) => Some(path.clone()),
            Self::System(path) => Some(files.path(path)),
            Self::Plugin(name) => Some(files.plugin_dictionary(name).ok()?.1.path.clone()),
            Self::Builtin(_) => None,
        }
    }

    /// Reads or generates the dictionary, normalizing its outlines for a [`StenoKeyboardLayout`],
    /// given the files of the system.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not valid, or if no plugin, or
    /// more than one, has the dictionary.
    pub fn load(
        &self,
        layout: &StenoKeyboardLayout,
        files: &SystemFiles,
    ) -> Result<StenoDictionary, ConfigError> {
        let path = match self {
            Self::File(path) => path.clone(),
            Self::System(path) => files.path(path),
            Self::Plugin(name) => {
                let found = files.plugin_dictionary(name).map_err(|among| {
                    let name = name.clone();
                    if among.is_empty() {
                        ConfigError::UnknownDictionary(name)
                    } else {
                        ConfigError::AmbiguousDictionary { name, among }
                    }
                });
                let (_, dictionary) = found?;
                if let Some(source) = &dictionary.source
                    && !plugin::source_dir(&dictionary.plugin, source).is_dir()
                {
                    return Err(ConfigError::MissingSource {
                        name: source.clone(),
                        plugin: dictionary.plugin.clone(),
                        is_optional: dictionary.is_optional,
                    });
                }
                dictionary.path.clone()
            }
            Self::Builtin(builtin) => return Ok(builtin.load(layout)),
        };
        let text = fs::read_to_string(&path).map_err(|source| ConfigError::Read {
            path: path.clone(),
            source,
        })?;
        let dict = match DictionaryFormat::of(&path) {
            DictionaryFormat::Json => StenoDictionary::from_plover_json(&text, layout),
            DictionaryFormat::Modal => StenoDictionary::from_modal_json(&text, layout),
            DictionaryFormat::Banks => StenoDictionary::from_banks_json(&text, layout),
        };
        dict.map_err(|source| ConfigError::Dictionary { path, source })
    }
}

/// Dictionary of a [`Profile`], with whether it translates, as in Plover's dictionary list.
///
/// # Serialization format
///
/// A dictionary is serialized as its [`DictionarySource`] when enabled, or else as the table
/// `{ path = "<source>", enabled = false }`. `enabled` defaults to `true`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictionaryConfig {
    /// Where the dictionary comes from.
    pub source: DictionarySource,
    /// Whether the dictionary translates.
    pub enabled: bool,
}

impl From<DictionarySource> for DictionaryConfig {
    fn from(source: DictionarySource) -> Self {
        Self {
            source,
            enabled: true,
        }
    }
}

impl<'de> Deserialize<'de> for DictionaryConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        /// Table form of a [`DictionaryConfig`].
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Table {
            /// Where the dictionary comes from.
            path: DictionarySource,
            /// Whether the dictionary translates.
            #[serde(default = "enabled")]
            enabled: bool,
        }

        /// Default of [`Table::enabled`].
        fn enabled() -> bool {
            true
        }

        /// Reads a [`DictionaryConfig`] from a string or a table.
        struct ConfigVisitor;

        impl<'de> Visitor<'de> for ConfigVisitor {
            type Value = DictionaryConfig;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a dictionary path or a table of `path` and `enabled`")
            }

            fn visit_str<E: de::Error>(self, s: &str) -> Result<Self::Value, E> {
                DictionarySource::try_from(s.to_owned())
                    .map(DictionaryConfig::from)
                    .map_err(E::custom)
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                let table = Table::deserialize(MapAccessDeserializer::new(map))?;
                Ok(DictionaryConfig {
                    source: table.path,
                    enabled: table.enabled,
                })
            }
        }

        deserializer.deserialize_any(ConfigVisitor)
    }
}

impl DictionaryConfig {
    /// Reads or generates the dictionary as [`DictionarySource::load`] does, enabled or not.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not valid.
    pub fn load(
        &self,
        layout: &StenoKeyboardLayout,
        files: &SystemFiles,
    ) -> Result<StenoDictionary, ConfigError> {
        let mut dict = self.source.load(layout, files)?;
        dict.enabled = self.enabled;
        Ok(dict)
    }

    /// Reads or generates dictionaries as [`load`](Self::load) does, all at the same time, as each
    /// can take long.
    ///
    /// The results are in the order of the dictionaries.
    pub(crate) fn load_all(
        dictionaries: &[Self],
        layout: &StenoKeyboardLayout,
        files: &SystemFiles,
    ) -> Vec<Result<StenoDictionary, ConfigError>> {
        thread::scope(|scope| {
            let threads = dictionaries
                .iter()
                .map(|d| scope.spawn(|| d.load(layout, files)))
                .collect::<Vec<_>>();
            threads
                .into_iter()
                .map(|t| t.join().unwrap_or_else(|e| panic::resume_unwind(e)))
                .collect()
        })
    }

    /// Returns the TOML value that the dictionary is written as in a profile, with the source
    /// written as given.
    fn to_toml(&self, source: &str) -> toml_edit::Value {
        if self.enabled {
            return source.into();
        }
        let mut table = toml_edit::InlineTable::new();
        table.insert("path", source.into());
        table.insert("enabled", false.into());
        toml_edit::Value::InlineTable(table)
    }
}

impl Profile {
    /// Returns the dictionaries of the profile, or else the default dictionaries of its system,
    /// enabled.
    pub fn dictionary_sources(&self, system: &DataSystem) -> Vec<DictionaryConfig> {
        if let Some(dictionaries) = &self.dictionaries {
            return dictionaries.clone();
        }
        let defaults = system.default_dictionaries().iter();
        defaults
            .map(|d| match DictionarySource::try_from(d.clone()) {
                Ok(DictionarySource::File(path)) => DictionarySource::System(path).into(),
                Ok(source) => source.into(),
                Err(e) => unreachable!("systems check their default dictionaries: {e}"),
            })
            .collect()
    }

    /// Returns the first enabled dictionary file of the profile, which takes new entries as
    /// Plover's add-translation window picks one, with its index among the
    /// [dictionaries](Self::dictionary_sources).
    pub fn writable_dictionary(&self, system: &DataSystem) -> Option<(usize, PathBuf)> {
        Self::writable_of(&self.dictionary_sources(system))
    }

    /// Returns the first enabled dictionary file of a list, with its index.
    pub fn writable_of(dictionaries: &[DictionaryConfig]) -> Option<(usize, PathBuf)> {
        dictionaries
            .iter()
            .enumerate()
            .filter(|(_, d)| d.enabled)
            .find_map(|(i, d)| Some((i, d.source.writable()?.to_owned())))
    }

    /// Reads or generates the [dictionaries](Self::dictionary_sources) in order, disabled ones
    /// included, normalizing their outlines for the system.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if a dictionary cannot be read or is not valid.
    pub fn load_dictionaries(&self, system: &DataSystem) -> Result<Dictionaries, ConfigError> {
        let sources = self.dictionary_sources(system);
        let stack = DictionaryConfig::load_all(&sources, system.keyboard(), system.files())
            .into_iter()
            .collect::<Result<_, _>>()?;
        Ok(Dictionaries { stack })
    }
}

/// Returns whether two paths are of the same file, as some systems ignore the case of names.
fn is_same_but_case(a: &Path, b: &Path) -> bool {
    let is_like = a.as_os_str().eq_ignore_ascii_case(b);
    is_like && matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Changes entries of a Plover JSON dictionary file, as
/// [`edit_plover_json`](crate::model::dictionary::edit_plover_json) does, and returns the changes
/// that undo these.
///
/// # Errors
///
/// Returns a [`ConfigError`] if the file cannot be read or written, or is not valid.
pub fn edit_entries(
    path: &Path,
    changes: &[EntryChange],
    layout: &StenoKeyboardLayout,
) -> Result<Vec<EntryChange>, ConfigError> {
    let json = fs::read_to_string(path).map_err(|source| ConfigError::Read {
        path: path.to_owned(),
        source,
    })?;
    let (text, undo) = dictionary::edit_plover_json(&json, changes, layout).map_err(|source| {
        ConfigError::Dictionary {
            path: path.to_owned(),
            source,
        }
    })?;
    fs::write(path, text).map_err(|source| ConfigError::Write {
        path: path.to_owned(),
        source,
    })?;
    Ok(undo)
}

/// Returns a path typed by the user, with a leading `~` component read as the home directory.
///
/// `~user` and a `~` without a home directory are read as they are.
pub fn expand_home(path: &str) -> PathBuf {
    let rest = match path.strip_prefix('~') {
        Some("") => "",
        Some(rest) if rest.starts_with(std::path::is_separator) => &rest[1..],
        _ => return PathBuf::from(path),
    };
    match dirs::home_dir() {
        Some(home) if rest.is_empty() => home,
        Some(home) => home.join(rest),
        None => PathBuf::from(path),
    }
}

/// Returns a path to show to the user, with `~` for the home directory, which [`expand_home`]
/// reads.
///
/// Windows does not know `~`, and gets the path in full.
pub fn shorten_home(path: &Path) -> String {
    let home = dirs::home_dir().filter(|_| !cfg!(windows));
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// Returns the value of an XDG variable if it is an absolute path outside Windows, or else the
/// directory of the platform.
fn xdg_dir(value: Option<OsString>, platform: Option<PathBuf>) -> Option<PathBuf> {
    // The XDG spec says to ignore relative paths. `dirs` reads the variables only on Linux.
    value
        .map(PathBuf::from)
        .filter(|dir| !cfg!(windows) && dir.is_absolute())
        .or(platform)
}

/// Configuration read from a file.
#[derive(Debug, Clone)]
pub struct Config {
    /// File that the configuration was read from, which may not exist.
    path: PathBuf,
    /// Contents of the file, without what is not valid.
    file: ConfigFile,
    /// Errors of what is not valid in the file, which [`take_problems`](Self::take_problems)
    /// takes.
    problems: Vec<Arc<ConfigError>>,
}

/// Folder that holds a folder for each plugin, by where it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginsDir {
    /// Folder that [`PLUGINS_VAR`] names.
    Variable(PathBuf),
    /// Folder that `qlover plugin install` installs into.
    User(PathBuf),
    /// Folder installed with the program.
    Program(PathBuf),
}

impl PluginsDir {
    /// Returns the path of the folder.
    pub fn path(&self) -> &Path {
        match self {
            Self::Variable(path) | Self::User(path) | Self::Program(path) => path,
        }
    }
}

impl Config {
    /// Returns the [`portable`] folder if it exists, or else the qlover directory in the
    /// configuration directory of the user.
    pub fn default_dir() -> Option<PathBuf> {
        portable::dir().or_else(|| {
            xdg_dir(std::env::var_os("XDG_CONFIG_HOME"), dirs::config_dir())
                .map(|dir| dir.join("qlover"))
        })
    }

    /// Returns the folder of plugins in the [`portable`] folder if that exists, or else in the data
    /// directory of the user.
    pub fn default_plugins_dir() -> Option<PathBuf> {
        let dir = portable::dir().or_else(|| {
            xdg_dir(std::env::var_os("XDG_DATA_HOME"), dirs::data_dir())
                .map(|dir| dir.join("qlover"))
        });
        dir.map(|dir| dir.join(PLUGINS_DIR))
    }

    /// Returns the file of the [`AppState`](crate::state::AppState) in the [`portable`] folder if
    /// that exists, or else in the state directory of the user, or in the local data directory on
    /// platforms without one.
    pub fn default_state_path() -> Option<PathBuf> {
        let dir = portable::dir().or_else(|| {
            let platform = dirs::state_dir().or_else(dirs::data_local_dir);
            xdg_dir(std::env::var_os("XDG_STATE_HOME"), platform).map(|dir| dir.join("qlover"))
        });
        dir.map(|dir| dir.join(STATE_FILE))
    }

    /// Returns the path of the configuration file in [`Config::default_dir`].
    pub fn default_path() -> Option<PathBuf> {
        Self::default_dir().map(|dir| file_in(&dir))
    }

    /// Reads the configuration from a file, or from [`Config::default_path`] if `None`.
    ///
    /// A missing file at the default path reads as an empty configuration. A field that is unknown
    /// or has a value that is not valid reads as if it was not there, and so does such an element
    /// of a list, which [`take_problems`](Self::take_problems) tells.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not TOML.
    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        match path {
            Some(path) => Self::read(path.to_owned(), true),
            None => Self::read(Self::default_path().ok_or(ConfigError::NoConfigDir)?, false),
        }
    }

    /// Reads the [`CONFIG_FILE`] of a directory as [`Config::load`] does.
    ///
    /// A missing one reads as an empty configuration.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the directory is missing or is not one, or if the file cannot
    /// be read or is not TOML.
    pub fn load_dir(dir: &Path) -> Result<Self, ConfigError> {
        let read_error = |source| ConfigError::Read {
            path: dir.to_owned(),
            source,
        };
        let metadata = fs::metadata(dir).map_err(read_error)?;
        if !metadata.is_dir() {
            return Err(read_error(io::ErrorKind::NotADirectory.into()));
        }
        Self::read(file_in(dir), false)
    }

    /// Reads a configuration file, which reads as an empty configuration if missing and optional.
    fn read(path: PathBuf, required: bool) -> Result<Self, ConfigError> {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if !required && e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(source) => return Err(ConfigError::Read { path, source }),
        };
        let (file, errors) = lenient::read(&text).map_err(|source| ConfigError::Parse {
            path: path.clone(),
            source,
        })?;
        let ignored = |e: toml::de::Error| ConfigError::Ignored {
            path: path.clone(),
            line: 1 + e.span().map_or(0, |span| {
                text.bytes()
                    .take(span.start)
                    .filter(|b| *b == b'\n')
                    .count()
            }),
            message: e.message().to_owned(),
        };
        let problems = errors.into_iter().map(ignored).map(Arc::new).collect();
        Ok(Self {
            path,
            file,
            problems,
        })
    }

    /// Returns the errors of what was left out of the configuration since the last call.
    pub fn take_problems(&mut self) -> Vec<Arc<ConfigError>> {
        std::mem::take(&mut self.problems)
    }

    /// Reads the file of the configuration again, which reads as an empty configuration if it is
    /// gone.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not TOML.
    pub fn reload(&self) -> Result<Self, ConfigError> {
        Self::read(self.path.clone(), false)
    }

    /// Reads the [`CONFIG_FILE`] of a directory as [`load_dir`](Self::load_dir) does, but reads a
    /// missing directory as an empty configuration too.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not TOML.
    pub fn load_new_dir(dir: &Path) -> Result<Self, ConfigError> {
        Self::read(file_in(dir), false)
    }

    /// Reads the dictionaries of a profile from their files again, as Plover's
    /// `reload_dictionaries`, and returns them with their [`DictionaryConfig`]s.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the profile is unknown, or its system or a dictionary cannot be
    /// read or is not valid.
    pub fn load_dictionaries(
        &self,
        profile: &str,
    ) -> Result<(Vec<DictionaryConfig>, Dictionaries), ConfigError> {
        let profile = self.profile(profile)?;
        let system = self.load_system(&profile)?;
        let dicts = profile.load_dictionaries(&system)?;
        Ok((profile.dictionary_sources(&system), dicts))
    }

    /// Returns the file that the configuration was read from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the directory of the file, which system and dictionary paths are relative to.
    pub fn dir(&self) -> &Path {
        dir_of(&self.path)
    }

    /// Returns the directory with the dictionaries of the user, which may not exist.
    pub fn dictionaries_dir(&self) -> PathBuf {
        self.dir().join(DICTIONARIES_DIR)
    }

    /// Returns the name of the profile to use: the given one, or else the default one.
    pub fn profile_name<'a>(&'a self, name: Option<&'a str>) -> &'a str {
        name.or(self.file.default_profile.as_deref())
            .unwrap_or(DEFAULT_PROFILE)
    }

    /// Returns a profile with its dictionary paths resolved against the directory of the file.
    ///
    /// [`DEFAULT_PROFILE`] reads as an empty profile when the file does not define it.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::UnknownProfile`] if the file does not define the profile.
    pub fn profile(&self, name: &str) -> Result<Profile, ConfigError> {
        match self.file.profiles.get(name) {
            Some(profile) => Ok(self.resolve(profile)),
            None if name == DEFAULT_PROFILE => Ok(Profile::default()),
            None => Err(ConfigError::UnknownProfile {
                name: name.to_owned(),
                path: self.path.clone(),
            }),
        }
    }

    /// Has every configuration take the plugins of the user from beside its file, so that the tests
    /// of a frontend do not depend on those installed on the computer.
    #[doc(hidden)]
    pub fn take_plugins_beside() {
        PLUGINS_BESIDE.store(true, Ordering::Relaxed);
    }

    /// Returns the folder that the user puts plugins into.
    fn user_plugins_dir(&self) -> Option<PathBuf> {
        if cfg!(test) || PLUGINS_BESIDE.load(Ordering::Relaxed) {
            return Some(self.dir().join(PLUGINS_DIR));
        }
        Self::default_plugins_dir()
    }

    /// Returns the folders that hold a folder for each plugin, the first taking precedence.
    ///
    /// They may not exist.
    pub fn plugins_dirs(&self) -> Vec<PluginsDir> {
        let user = self.user_plugins_dir().map(PluginsDir::User);
        if cfg!(test) {
            let installed = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/plugins");
            let installed = PluginsDir::Program(installed.into());
            return user.into_iter().chain([installed]).collect();
        }
        let var = std::env::var_os(PLUGINS_VAR).map(|dir| PluginsDir::Variable(dir.into()));
        let mut dirs = var.into_iter().chain(user).collect::<Vec<_>>();
        if let Some(dir) = portable::program_dir() {
            dirs.push(PluginsDir::Program(dir.join(PLUGINS_DIR)));
            if let Some(prefix) = dir.parent() {
                for data in ["share/qlover", "Resources"] {
                    dirs.push(PluginsDir::Program(prefix.join(data).join(PLUGINS_DIR)));
                }
            }
        }
        dirs
    }

    /// Returns the errors of the plugins that are not valid and of the folders of plugins that
    /// cannot be read.
    pub fn plugin_errors(&self) -> Vec<ConfigError> {
        plugin::read_plugins(&self.plugins_dirs()).1
    }

    /// Returns the valid plugins, sorted by name.
    pub fn plugins(&self) -> Vec<Arc<Plugin>> {
        plugin::read_plugins(&self.plugins_dirs()).0
    }

    /// Returns the systems to pick from by their full names: those in `systems` next to the file,
    /// and those of the plugins as `<plugin>/<system>`.
    pub fn systems(&self) -> Vec<SystemSource> {
        let plugins = self.plugins();
        let of_plugins = plugins.iter().flat_map(FoundSystem::of_plugin);
        let of_plugins = of_plugins.filter(FoundSystem::is_ready);
        let mut names = self.user_systems();
        names.extend(of_plugins.map(|system| system.name));
        names
    }

    /// Returns the names of the systems in `systems` next to the file.
    fn user_systems(&self) -> Vec<SystemSource> {
        let mut names = fs::read_dir(self.dir().join(SYSTEMS_DIR))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                if path.join(SYSTEM_FILE).is_file() {
                    return Some(PathBuf::from(entry.file_name()));
                }
                // The folder may be a checkout of a plugin.
                let is_system = path.extension().is_some_and(|e| e == "toml")
                    && entry.file_name() != plugin::PLUGIN_FILE
                    && path.is_file();
                is_system.then(|| path.file_stem().map(PathBuf::from))?
            })
            .collect::<Vec<_>>();
        names.sort_unstable();
        names.dedup();
        names.into_iter().map(SystemSource).collect()
    }

    /// Returns the system of the user that a source names, or `None` if there is none.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::SystemTwice`] if it is both a file and a folder in `systems`.
    fn find_user_system(&self, source: &SystemSource) -> Result<Option<FoundSystem>, ConfigError> {
        let relative = self.dir().join(&source.0);
        let in_systems = self.dir().join(SYSTEMS_DIR).join(&source.0);
        let mut file = in_systems.clone().into_os_string();
        file.push(".toml");
        let file = PathBuf::from(file);
        let folder = in_systems.join(SYSTEM_FILE);

        let mut relatives = [relative.join(SYSTEM_FILE), relative].into_iter();
        let path = match relatives.find(|path| path.is_file()) {
            Some(path) => path,
            None => match (file.is_file(), folder.is_file()) {
                (true, true) => {
                    return Err(ConfigError::SystemTwice {
                        name: source.clone(),
                        file,
                        folder,
                    });
                }
                (true, false) => file,
                (false, true) => folder,
                (false, false) => return Ok(None),
            },
        };
        Ok(Some(FoundSystem {
            name: source.clone(),
            path,
            plugin: None,
        }))
    }

    /// Finds the file of a system, as [`load_system`](Self::load_system) tells.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if there is none or no single one, or that of an invalid plugin,
    /// which may have the system.
    fn find_system(&self, source: &SystemSource) -> Result<FoundSystem, ConfigError> {
        if let Some(system) = self.find_user_system(source)? {
            return Ok(system);
        }
        let (plugins, errors) = plugin::read_plugins(&self.plugins_dirs());
        let systems = plugins
            .iter()
            .flat_map(FoundSystem::of_plugin)
            .collect::<Vec<_>>();
        if let Some(system) = systems.iter().find(|s| s.name == *source) {
            return Ok(system.clone());
        }

        let name = source.0.to_str();
        let by_key = plugins
            .iter()
            .flat_map(|p| p.systems.keys())
            .zip(&systems)
            .filter(|(key, _)| Some(key.as_str()) == name)
            .map(|(_, system)| system.clone())
            .collect::<Vec<_>>();
        if let Some(system) = only(source, by_key)? {
            return Ok(system);
        }

        let has_name = |system: &FoundSystem| system.read().is_ok_and(|s| Some(s.name()) == name);
        let mut of_user = self
            .user_systems()
            .into_iter()
            .filter_map(|s| self.find_user_system(&s).ok().flatten());
        if let Some(system) = of_user.find(has_name) {
            return Ok(system);
        }
        if let Some(system) = only(source, systems.into_iter().filter(has_name).collect())? {
            return Ok(system);
        }

        Err(errors.into_iter().next().unwrap_or_else(|| {
            let has_default = plugins.iter().any(|p| p.name == DEFAULT_PLUGIN);
            ConfigError::UnknownSystem {
                name: source.clone(),
                install: !has_default,
            }
        }))
    }

    /// Returns the full name of a system, as [`systems`](Self::systems) lists it, or the source as
    /// it is if there is no such system.
    pub fn full_name(&self, source: &SystemSource) -> SystemSource {
        self.find_system(source)
            .map_or_else(|_| source.clone(), |system| system.name)
    }

    /// Reads the system of a profile with the word list of its orthography, if found.
    ///
    /// The profile names, in order:
    ///
    /// 1. a system file, or the folder of a [`SYSTEM_FILE`], relative to the directory of the
    ///    configuration file
    /// 2. `<name>.toml` or the folder `<name>` in `systems` there
    /// 3. a system of a plugin, as `<plugin>/<system>`
    /// 4. the only system of all plugins with that name
    /// 5. a system by the name in its file, as Plover names systems, those of the user first
    ///
    /// The word list is looked up in the configuration directory, then in the folder of the
    /// system, as Plover looks in its configuration directory before the system assets. A missing
    /// word list leaves the orthography without one.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the system is not found, it, its program or its word list
    /// cannot be read or is not valid, or what the file changes in its keymaps does not fit
    /// it.
    pub fn load_system(&self, profile: &Profile) -> Result<DataSystem, ConfigError> {
        let mut unfit = Vec::new();
        let system = self.clone().fit_system(profile, &mut unfit)?;
        unfit.into_iter().next().map_or(Ok(system), Err)
    }

    /// Reads the system of a profile as [`Config::load_system`] does, but leaves out what does not
    /// fit it in the keymaps, as [`take_problems`](Self::take_problems) tells.
    pub(crate) fn load_fitting_system(
        &mut self,
        profile: &Profile,
    ) -> Result<DataSystem, ConfigError> {
        let mut unfit = Vec::new();
        let system = self.fit_system(profile, &mut unfit);
        self.problems.extend(unfit.into_iter().map(Arc::new));
        system
    }

    /// Reads the system of a profile as [`Config::load_system`] does, but leaves out the steno keys
    /// in the keymaps of the file that do not fit it, whose errors it adds to the others.
    fn fit_system(
        &mut self,
        profile: &Profile,
        problems: &mut Vec<ConfigError>,
    ) -> Result<DataSystem, ConfigError> {
        let found = self.find_system(&profile.system)?;
        let mut system = found.read()?;
        let plugins = self.plugins();
        let dictionaries = plugins.iter().flat_map(|p| p.plugin_dictionaries());
        system.files.plugin_dictionaries = dictionaries.collect();
        let name = self.keymaps_name(&found.name).map(str::to_owned);
        if let Some(keymaps) = name.and_then(|name| self.file.keymap.get_mut(&name)) {
            for source in system.fit(keymaps) {
                problems.push(ConfigError::Keymap {
                    system: found.name.clone(),
                    source,
                });
            }
        }
        if let Some(name) = system.program_file() {
            let path = system.files().path(Path::new(name));
            let module = fs::read(&path).map_err(|source| ConfigError::Read {
                path: path.clone(),
                source,
            })?;
            system
                .load_program(&module)
                .map_err(|source| ConfigError::Program { path, source })?;
        }
        let Some(name) = system.word_list() else {
            return Ok(system);
        };
        let paths = [self.dir().join(name), system.files().path(Path::new(name))];
        let Some(path) = paths.into_iter().find(|p| p.is_file()) else {
            return Ok(system);
        };
        let text = fs::read_to_string(&path).map_err(|source| ConfigError::Read {
            path: path.clone(),
            source,
        })?;
        system
            .load_word_list(&text)
            .map_err(|source| ConfigError::WordList { path, source })?;
        Ok(system)
    }

    /// Returns a profile of the file with its dictionary paths resolved against the directory of
    /// the file.
    fn resolve(&self, profile: &Profile) -> Profile {
        let mut profile = profile.clone();
        for d in profile.dictionaries.iter_mut().flatten() {
            d.source = self.resolve_source(d.source.clone());
        }
        profile
    }

    /// Returns the [`ConfigError`]s of the profile to run with, of every plugin, and of every
    /// system and dictionary in the file.
    ///
    /// The profile is the given name, or else the default one, as in [`Config::profile_name`]. A
    /// system or dictionary shared by profiles is reported once.
    pub fn check(&self, profile: Option<&str>) -> Vec<ConfigError> {
        let mut config = self.clone();
        let mut problems = Vec::new();
        if let Err(e) = self.profile(self.profile_name(profile)) {
            problems.push(e);
        }
        problems.extend(self.plugin_errors());
        let mut checked_systems = Vec::new();
        let mut checked = Vec::new();
        // The file may leave out the default profile, or not exist.
        let unlisted = !self.file.profiles.contains_key(DEFAULT_PROFILE)
            && self.profile_name(profile) == DEFAULT_PROFILE;
        let unlisted = unlisted.then(Profile::default);
        let listed = self.file.profiles.values().map(|p| self.resolve(p));
        for profile in listed.chain(unlisted) {
            let seen = checked_systems.contains(&profile.system);
            // The keymap of a system fits from the first time on.
            let system = match config.fit_system(&profile, &mut problems) {
                Ok(system) => system,
                Err(e) => {
                    if !seen {
                        // An invalid plugin is reported already.
                        if problems.iter().all(|p| p.to_string() != e.to_string()) {
                            problems.push(e);
                        }
                        checked_systems.push(profile.system);
                    }
                    continue;
                }
            };
            if !seen {
                checked_systems.push(profile.system.clone());
            }
            for source in profile
                .dictionary_sources(&system)
                .into_iter()
                .map(|d| d.source)
            {
                let path = source.path(system.files());
                // Finding one of a plugin can fail.
                let is_missing = path.is_none() && matches!(source, DictionarySource::Plugin(_));
                if !is_missing && (path.is_none() || checked.contains(&path)) {
                    continue;
                }
                if let Err(e) = source.load(system.keyboard(), system.files()) {
                    problems.push(e);
                }
                checked.push(path);
            }
        }
        problems
    }

    /// Writes a [`Setting`] of a profile to the file, keeping the rest of it as written.
    ///
    /// Creates the file and the profile if they do not exist.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written.
    pub fn save_setting(&mut self, profile: &str, setting: Setting) -> Result<(), ConfigError> {
        self.edit_profile(profile, |table| match setting.to_toml() {
            Some(value) => set_value(table, setting.key(), value),
            None => {
                table.remove(setting.key());
            }
        })?;
        setting.apply(self.profile_mut(profile));
        Ok(())
    }

    /// Returns the name that the file has the [`Keymaps`] of a system by: its full name, or else
    /// the first one that means the same system.
    fn keymaps_name(&self, system: &SystemSource) -> Option<&str> {
        let full = self.full_name(system);
        let names = || self.file.keymap.keys().map(String::as_str);
        let is_full = |name: &&str| full.0 == Path::new(name);
        let is_same = |name: &&str| self.full_name(&SystemSource(name.into())) == full;
        names().find(is_full).or_else(|| names().find(is_same))
    }

    /// Returns what the user changed in the keymaps of a system.
    pub fn keymaps(&self, system: &SystemSource) -> Keymaps {
        let name = self.keymaps_name(system);
        name.map_or_else(Keymaps::default, |name| self.file.keymap[name].clone())
    }

    /// Writes the [`Keymap`] of a kind of device in a system to the file, keeping the rest of it as
    /// written.
    ///
    /// An empty one is left out. Creates the file if it does not exist. The keymap holds even if it
    /// cannot be written.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written.
    pub fn save_keymap(
        &mut self,
        system: &SystemSource,
        machine: Machine,
        keymap: &Keymap,
    ) -> Result<(), ConfigError> {
        const KEY: &str = "keymap";
        let name = self.keymaps_name(system).map(str::to_owned);
        let name = name.unwrap_or_else(|| self.full_name(system).to_string());
        let keymaps = self.file.keymap.entry(name.clone()).or_default();
        *keymaps.get_mut(machine) = keymap.clone();
        if *keymaps == Keymaps::default() {
            self.file.keymap.shift_remove(&name);
        }
        self.edit(|doc| {
            let not_a_table = |key: &str| self.not_a_table(key);
            let new_table = || {
                let mut table = toml_edit::Table::new();
                table.set_implicit(true);
                toml_edit::Item::Table(table)
            };
            let systems = doc.entry(KEY).or_insert_with(new_table);
            let systems = systems
                .as_table_like_mut()
                .ok_or_else(|| not_a_table(KEY))?;
            let machines = systems.entry(&name).or_insert_with(new_table);
            let machines = machines
                .as_table_like_mut()
                .ok_or_else(|| not_a_table(&format!("{KEY}.{name}")))?;
            let keys = machines.entry(machine.name()).or_insert_with(new_table);
            let keys = keys
                .as_table_like_mut()
                .ok_or_else(|| not_a_table(&format!("{KEY}.{name}.{}", machine.name())))?;
            let written = keys.iter().map(|(key, _)| key.to_owned());
            for key in written.collect::<Vec<_>>() {
                if !keymap.contains_key(&key) {
                    keys.remove(&key);
                }
            }
            for (key, device_keys) in keymap {
                let value = device_keys.iter().collect::<toml_edit::Array>();
                set_value(keys, key, value.into());
            }
            if keymap.is_empty() {
                machines.remove(machine.name());
            }
            if machines.is_empty() {
                systems.remove(&name);
            }
            if systems.is_empty() {
                doc.remove(KEY);
            }
            Ok(())
        })
    }

    /// Returns the settings of the application.
    pub fn app(&self) -> AppSettings {
        self.file.app
    }

    /// Changes an [`AppSetting`] without writing it to the file, as while another thread reads
    /// that.
    pub fn show_app_setting(&mut self, setting: AppSetting) {
        setting.apply(&mut self.file.app);
    }

    /// Writes an [`AppSetting`] to the file, keeping the rest of it as written.
    ///
    /// Creates the file if it does not exist. The setting holds even if it cannot be written.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written.
    pub fn save_app_setting(&mut self, setting: AppSetting) -> Result<(), ConfigError> {
        self.show_app_setting(setting);
        self.edit(|doc| {
            let table = doc
                .entry("app")
                .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
                .as_table_like_mut()
                .ok_or_else(|| self.not_a_table("app"))?;
            set_value(table, setting.key(), setting.to_toml());
            Ok(())
        })
    }

    /// Writes which profile is used when none is given to the file, keeping the rest of it as
    /// written.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file does not define the profile, or cannot be read, parsed
    /// or written.
    pub fn save_default_profile(&mut self, profile: &str) -> Result<(), ConfigError> {
        self.profile(profile)?;
        self.edit(|doc| {
            set_value(doc.as_table_mut(), "default_profile", profile.into());
            Ok(())
        })?;
        self.file.default_profile = Some(profile.to_owned());
        Ok(())
    }

    /// Adds a profile to the file with the settings of another one, or else the default settings,
    /// keeping the rest of the file as written.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the name is blank or taken, the file does not define the other
    /// profile, or it cannot be read, parsed or written.
    pub fn add_profile(&mut self, name: &str, from: Option<&str>) -> Result<(), ConfigError> {
        let name = self.new_profile_name(name)?;
        let taken = || ConfigError::ProfileTwice(name.to_owned());
        if let Some(from) = from {
            self.profile(from)?;
        }
        self.edit(|doc| {
            let profiles = self.profiles_table(doc)?;
            if profiles.contains_key(name) {
                return Err(taken());
            }
            let copy = match from.and_then(|from| profiles.get(from)) {
                Some(toml_edit::Item::Table(table)) => {
                    let mut table = table.clone();
                    // A new table goes to the end of the file, without the comments above the old.
                    forget_positions(&mut table);
                    *table.decor_mut() = toml_edit::Decor::default();
                    toml_edit::Item::Table(table)
                }
                Some(item) => item.clone(),
                None => toml_edit::Item::Table(toml_edit::Table::new()),
            };
            profiles.insert(name, copy);
            Ok(())
        })?;
        let copy = from
            .and_then(|from| self.file.profiles.get(from))
            .cloned()
            .unwrap_or_default();
        self.file.profiles.insert(name.to_owned(), copy);
        Ok(())
    }

    /// Returns the profile that qlover starts with once a profile is removed, or `None` if there is
    /// no other.
    pub fn default_without(&self, name: &str) -> Option<&str> {
        let default = self.profile_name(None);
        if default != name {
            return Some(default);
        }
        self.profile_names().into_iter().find(|n| *n != name)
    }

    /// Removes a profile from the file, keeping the rest of it as written.
    ///
    /// If it was the default one, [`default_without`](Self::default_without) tells which takes its
    /// place.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if there is no such profile or no other one, or if the file cannot
    /// be read, parsed or written.
    pub fn remove_profile(&mut self, name: &str) -> Result<(), ConfigError> {
        self.profile(name)?;
        let default = self
            .default_without(name)
            .ok_or_else(|| ConfigError::OnlyProfile(name.to_owned()))?
            .to_owned();
        let moved = default != self.profile_name(None);
        self.edit(|doc| {
            self.profiles_table(doc)?.remove(name);
            if moved {
                set_value(doc.as_table_mut(), "default_profile", (&default).into());
            }
            Ok(())
        })?;
        self.file.profiles.shift_remove(name);
        if moved {
            self.file.default_profile = Some(default);
        }
        Ok(())
    }

    /// Renames a profile in the file, keeping its place and the rest of the file as written.
    ///
    /// qlover still starts with it if it did before.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if there is no such profile, the new name is blank or taken, or
    /// the file cannot be read, parsed or written.
    pub fn rename_profile(&mut self, name: &str, new: &str) -> Result<(), ConfigError> {
        let profile = self.profile(name)?;
        if new.trim() == name {
            return Ok(());
        }
        let new = self.new_profile_name(new)?;
        let is_default = self.profile_name(None) == name;
        let order = self.profile_names().into_iter();
        let order = order
            .map(|n| if n == name { new } else { n })
            .collect::<Vec<_>>();
        self.edit(|doc| {
            let profiles = self.profiles_table(doc)?;
            if profiles.contains_key(new) {
                return Err(ConfigError::ProfileTwice(new.to_owned()));
            }
            let mut key = toml_edit::Key::new(new);
            if let Some(old) = profiles.key(name) {
                *key.leaf_decor_mut() = old.leaf_decor().clone();
                *key.dotted_decor_mut() = old.dotted_decor().clone();
            }
            let item = profiles
                .remove(name)
                .unwrap_or_else(|| toml_edit::Item::Table(toml_edit::Table::new()));
            profiles.entry_format(&key).or_insert(item);
            order_profiles(doc, &order);
            if is_default {
                set_value(doc.as_table_mut(), "default_profile", new.into());
            }
            Ok(())
        })?;
        let order = order.into_iter().map(str::to_owned).collect::<Vec<_>>();
        let profile = self.file.profiles.shift_remove(name).unwrap_or(profile);
        self.file.profiles.insert(new.to_owned(), profile);
        if is_default {
            self.file.default_profile = Some(new.to_owned());
        }
        self.sort_profiles(&order);
        Ok(())
    }

    /// Moves a profile to an index of [`profile_names`](Self::profile_names), or to the end if it is
    /// past it, keeping the settings and comments of each profile with it.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if there is no such profile, or if the file cannot be read, parsed
    /// or written.
    pub fn move_profile(&mut self, name: &str, to: usize) -> Result<(), ConfigError> {
        self.profile(name)?;
        let names = self.profile_names().into_iter();
        let mut order = names.filter(|n| *n != name).collect::<Vec<_>>();
        order.insert(to.min(order.len()), name);
        self.edit(|doc| {
            let profiles = self.profiles_table(doc)?;
            // A place in the file needs a table, which the default profile can lack.
            for name in &order {
                profiles
                    .entry(name)
                    .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
            }
            order_profiles(doc, &order);
            Ok(())
        })?;
        let order = order.into_iter().map(str::to_owned).collect::<Vec<_>>();
        for name in &order {
            self.file.profiles.entry(name.clone()).or_default();
        }
        self.sort_profiles(&order);
        Ok(())
    }

    /// Returns the names of the profiles, in the order of the file.
    ///
    /// The one used when none is given is the first if the file does not define it.
    pub fn profile_names(&self) -> Vec<&str> {
        let default = self.profile_name(None);
        let missing = !self.file.profiles.contains_key(default);
        let names = self.file.profiles.keys().map(String::as_str);
        missing
            .then_some(default)
            .into_iter()
            .chain(names)
            .collect()
    }

    /// Returns the name typed for a profile without the spaces around it.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the name is blank or taken.
    fn new_profile_name<'a>(&self, name: &'a str) -> Result<&'a str, ConfigError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ConfigError::NoProfileName);
        }
        if self.profile_names().contains(&name) {
            return Err(ConfigError::ProfileTwice(name.to_owned()));
        }
        Ok(name)
    }

    /// Returns a profile to change, adding it in its place of
    /// [`profile_names`](Self::profile_names) if the file did not define it.
    fn profile_mut(&mut self, name: &str) -> &mut Profile {
        if !self.file.profiles.contains_key(name) {
            let names = self.profile_names();
            let end = self.file.profiles.len();
            let index = names.iter().position(|n| *n == name).unwrap_or(end);
            let profile = Profile::default();
            self.file
                .profiles
                .shift_insert(index, name.to_owned(), profile);
        }
        self.file.profiles.entry(name.to_owned()).or_default()
    }

    /// Sorts the profiles read from the file by a list of their names.
    fn sort_profiles(&mut self, order: &[String]) {
        let place = |name: &String| order.iter().position(|n| n == name);
        self.file
            .profiles
            .sort_by(|a, _, b, _| place(a).cmp(&place(b)));
    }

    /// Writes the dictionaries of a profile to the file, in order and with whether each is enabled,
    /// keeping the rest of the file as written.
    ///
    /// Dictionaries that the profile lists already keep their paths as written. Others are written
    /// relative to the directory of the file if they are in it.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written.
    pub fn save_dictionaries(
        &mut self,
        profile: &str,
        dictionaries: &[DictionaryConfig],
    ) -> Result<(), ConfigError> {
        self.edit_profile(profile, |table| {
            let array = table
                .get_mut("dictionaries")
                .and_then(toml_edit::Item::as_array_mut);
            let Some(array) = array else {
                let array = dictionaries
                    .iter()
                    .map(|d| d.to_toml(&self.source_name(&d.source)))
                    .collect::<toml_edit::Array>();
                table.insert("dictionaries", toml_edit::value(array));
                return;
            };
            let old = array
                .iter()
                .filter_map(|value| {
                    let written = value
                        .as_str()
                        .or_else(|| value.as_inline_table()?.get("path")?.as_str())?;
                    let source = DictionarySource::try_from(written.to_owned()).ok()?;
                    let source = self.resolve_source(source);
                    Some((source, written.to_owned(), value.decor().clone()))
                })
                .collect::<Vec<_>>();
            let same_order = old.len() == array.len()
                && old.len() == dictionaries.len()
                && old.iter().zip(dictionaries).all(|(o, d)| o.0 == d.source);
            // Comments and line breaks between entries belong to the entries.
            let multiline = array.to_string().contains('\n');
            array.clear();
            for (i, d) in dictionaries.iter().enumerate() {
                let old = old.iter().find(|o| o.0 == d.source);
                let written = old.map_or_else(|| self.source_name(&d.source), |o| o.1.clone());
                let mut value = d.to_toml(&written);
                *value.decor_mut() = match old {
                    Some(old) if same_order || multiline => old.2.clone(),
                    None if multiline => toml_edit::Decor::new("\n  ", ""),
                    _ => toml_edit::Decor::new(if i == 0 { "" } else { " " }, ""),
                };
                array.push_formatted(value);
            }
        })?;
        self.profile_mut(profile).dictionaries = Some(dictionaries.to_vec());
        Ok(())
    }

    /// Returns whether a dictionary is a file in the directory of the configuration file, which
    /// [`rename_dictionary`](Self::rename_dictionary) takes.
    pub fn can_rename(&self, source: &DictionarySource) -> bool {
        matches!(source, DictionarySource::File(path) if path.starts_with(self.dir()))
    }

    /// Renames the file of a dictionary in its folder, also in every profile that has it, and
    /// returns the dictionary by its new name.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] and changes nothing if the dictionary is not in the directory of
    /// the configuration file, the name is not valid or taken, or a file cannot be written.
    pub fn rename_dictionary(
        &mut self,
        source: &DictionarySource,
        name: &str,
    ) -> Result<DictionarySource, ConfigError> {
        let from = match source {
            DictionarySource::File(path) if self.can_rename(source) => path,
            _ => return Err(ConfigError::ForeignDictionary(source.clone())),
        };
        let is_invalid = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
        if name.trim() != name
            || name.starts_with('.')
            || name.is_empty()
            || name.contains(is_invalid)
        {
            return Err(ConfigError::DictionaryName(name.to_owned()));
        }
        let to = from.with_file_name(name);
        if to == *from {
            return Ok(source.clone());
        }
        if to.symlink_metadata().is_ok() && !is_same_but_case(from, &to) {
            return Err(ConfigError::FileExists(to));
        }
        let rename = |from: &Path, to: &Path| {
            fs::rename(from, to).map_err(|source| ConfigError::Rename {
                path: from.to_owned(),
                source,
            })
        };
        rename(from, &to)?;
        let new = DictionarySource::File(to.clone());
        let written = self.source_name(&new);
        let edited = self.edit(|doc| {
            for (_, profile) in self.profiles_table(doc)?.iter_mut() {
                let array = profile.get_mut("dictionaries");
                let array = array.and_then(toml_edit::Item::as_array_mut);
                for value in array.into_iter().flat_map(toml_edit::Array::iter_mut) {
                    self.rename_value(value, source, &written);
                }
            }
            Ok(())
        });
        if let Err(e) = edited {
            rename(&to, from)?;
            return Err(e);
        }
        let dir = self.dir().to_owned();
        let profiles = self.file.profiles.values_mut();
        for d in profiles.flat_map(|p| p.dictionaries.iter_mut().flatten()) {
            if matches!(&d.source, DictionarySource::File(path) if dir.join(path) == *from) {
                d.source = new.clone();
            }
        }
        Ok(new)
    }

    /// Changes the path in the TOML value of a dictionary, if it is that of a source.
    fn rename_value(&self, value: &mut toml_edit::Value, source: &DictionarySource, to: &str) {
        let path = match value {
            toml_edit::Value::InlineTable(table) => match table.get_mut("path") {
                Some(path) => path,
                None => return,
            },
            value => value,
        };
        let old = path.as_str().map(str::to_owned);
        let old = old.and_then(|old| DictionarySource::try_from(old).ok());
        if old.is_some_and(|old| self.resolve_source(old) == *source) {
            let decor = path.decor().clone();
            *path = to.into();
            *path.decor_mut() = decor;
        }
    }

    /// Resolves the path of a [`DictionarySource`] against the directory of the file.
    pub fn resolve_source(&self, source: DictionarySource) -> DictionarySource {
        match source {
            DictionarySource::File(path) => DictionarySource::File(self.dir().join(path)),
            source => source,
        }
    }

    /// Returns a [`DictionarySource`] as the file names it, relative to its directory if in it.
    pub fn source_name(&self, source: &DictionarySource) -> String {
        match source {
            DictionarySource::File(path) => path.strip_prefix(self.dir()).map_or_else(
                |_| path.display().to_string(),
                // Any system reads slashes, and the file may be shared with others.
                |inside| {
                    let parts = inside.iter().map(|part| part.to_string_lossy());
                    parts.collect::<Vec<_>>().join("/")
                },
            ),
            source => source.to_string(),
        }
    }

    /// Returns the table of the profiles of the file, creating it if there is none.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::NotATable`] if it is not a table.
    fn profiles_table<'a>(
        &self,
        doc: &'a mut toml_edit::DocumentMut,
    ) -> Result<&'a mut dyn toml_edit::TableLike, ConfigError> {
        doc.entry("profiles")
            .or_insert_with(|| {
                let mut profiles = toml_edit::Table::new();
                profiles.set_implicit(true);
                toml_edit::Item::Table(profiles)
            })
            .as_table_like_mut()
            .ok_or_else(|| self.not_a_table("profiles"))
    }

    /// Returns the error of a dotted key that is not a table.
    fn not_a_table(&self, key: &str) -> ConfigError {
        ConfigError::NotATable {
            path: self.path.clone(),
            key: key.to_owned(),
        }
    }

    /// Edits the table of a profile in the file, keeping the rest of it as written, and writes
    /// the file.
    ///
    /// Creates the file and the profile if they do not exist.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written.
    fn edit_profile(
        &self,
        profile: &str,
        edit: impl FnOnce(&mut dyn toml_edit::TableLike),
    ) -> Result<(), ConfigError> {
        self.edit(|doc| {
            let profiles = self.profiles_table(doc)?;
            if !profiles.contains_key(profile) {
                let table = toml_edit::Table::new();
                profiles.insert(profile, toml_edit::Item::Table(table));
                order_profiles(doc, &self.profile_names());
            }
            let table = self
                .profiles_table(doc)?
                .entry(profile)
                .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
                .as_table_like_mut()
                .ok_or_else(|| self.not_a_table(&format!("profiles.{profile}")))?;
            edit(table);
            Ok(())
        })
    }

    /// Edits the file, creating it if it does not exist.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written, or that of the
    /// edit, which then writes nothing.
    fn edit(
        &self,
        edit: impl FnOnce(&mut toml_edit::DocumentMut) -> Result<(), ConfigError>,
    ) -> Result<(), ConfigError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => schema::CONFIG_LINE.to_owned(),
            Err(source) => {
                return Err(ConfigError::Read {
                    path: self.path.clone(),
                    source,
                });
            }
        };
        let (schema_line, rest) = schema::split_line(&text);
        // The whole text is parsed too, for the line numbers of its errors.
        let mut doc = text
            .parse::<toml_edit::DocumentMut>()
            .and_then(|_| rest.parse::<toml_edit::DocumentMut>())
            .map_err(|source| ConfigError::Edit {
                path: self.path.clone(),
                source,
            })?;
        edit(&mut doc)?;

        let write = |path: &Path| -> io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(path, format!("{schema_line}{doc}"))
        };
        write(&self.path).map_err(|source| ConfigError::Write {
            path: self.path.clone(),
            source,
        })
    }
}

/// [`Config`] with a profile picked, and the system and dictionaries of the profile read.
#[derive(Debug)]
pub struct Setup {
    /// Configuration that the profile comes from.
    pub config: Config,
    /// Name of the profile.
    pub profile_name: String,
    /// Profile, with its paths resolved.
    pub profile: Profile,
    /// System of the profile.
    pub system: DataSystem,
    /// Dictionaries of the profile, normalized for its system.
    pub dicts: Dictionaries,
    /// Whether a placeholder stands in for the system of the profile, which cannot be read.
    pub(crate) system_missing: bool,
    /// Why the system of the profile cannot be read, if so.
    pub(crate) system_error: Option<Arc<ConfigError>>,
    /// Dictionaries of the profile that cannot be read, and are empty, with why.
    pub(crate) broken: Vec<(DictionarySource, Arc<ConfigError>)>,
}

impl Setup {
    /// Picks a profile as [`Setup::load`] does, but reads as much of a broken one as it can, and
    /// returns its problems for the user.
    ///
    /// A dictionary that cannot be read is empty. Without its system, the profile has only empty
    /// dictionaries and keys that no device presses. The first profile of the file takes the place
    /// of a default one that the file does not define, or of the given one if the file has other
    /// problems. Those are among the problems too.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::UnknownProfile`] if the file is valid but does not define the given
    /// profile.
    pub fn start(
        mut config: Config,
        profile: Option<&str>,
    ) -> Result<(Self, Vec<Arc<ConfigError>>), ConfigError> {
        let known = config.take_problems();
        let mut problems = Vec::new();
        let mut profile_name = config.profile_name(profile).to_owned();
        let read = match config.profile(&profile_name) {
            Err(e) if profile.is_none() || !known.is_empty() => {
                problems.push(e);
                let first = config.file.profiles.keys().next();
                profile_name = first.map_or(DEFAULT_PROFILE, String::as_str).to_owned();
                config.profile(&profile_name)?
            }
            read => read?,
        };
        let system = config.fit_system(&read, &mut problems);
        let mut problems = problems.into_iter().map(Arc::new).collect::<Vec<_>>();
        let system_missing = system.is_err();
        let mut system_error = None;
        let system = system.unwrap_or_else(|e| {
            let e = Arc::new(e);
            system_error = Some(e.clone());
            problems.push(e);
            DataSystem::placeholder()
        });
        let mut broken = Vec::new();
        let mut sources = read.dictionary_sources(&system);
        let empty = DictionarySource::Builtin(Builtin::Empty);
        if system_missing {
            // Without the system, every dictionary would fail for the same reason.
            for d in &mut sources {
                let source = std::mem::replace(&mut d.source, empty.clone());
                broken.extend(system_error.clone().map(|e| (source, e)));
            }
        }
        let loaded = DictionaryConfig::load_all(&sources, system.keyboard(), system.files());
        let mut stack = Vec::new();
        for (d, dict) in sources.iter().zip(loaded) {
            stack.push(dict.or_else(|e| {
                let e = Arc::new(e);
                broken.push((d.source.clone(), e.clone()));
                problems.push(e);
                let empty = DictionaryConfig {
                    source: empty.clone(),
                    enabled: d.enabled,
                };
                empty.load(system.keyboard(), system.files())
            })?);
        }
        let setup = Self {
            config,
            profile_name,
            profile: read,
            system,
            dicts: Dictionaries { stack },
            system_missing,
            system_error,
            broken,
        };
        Ok((setup, known.into_iter().chain(problems).collect()))
    }

    /// Picks a profile of a [`Config`] by name, or else its default one, and reads its system
    /// and dictionaries.
    ///
    /// What does not fit the system in its keymaps is left out, as [`Config::take_problems`] tells.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the profile is unknown, or its system or a dictionary cannot be
    /// read or is not valid.
    pub fn load(mut config: Config, profile: Option<&str>) -> Result<Self, ConfigError> {
        let profile_name = config.profile_name(profile).to_owned();
        let profile = config.profile(&profile_name)?;
        let system = config.load_fitting_system(&profile)?;
        let dicts = profile.load_dictionaries(&system)?;
        Ok(Self {
            config,
            profile_name,
            profile,
            system,
            dicts,
            system_missing: false,
            system_error: None,
            broken: Vec::new(),
        })
    }

    /// Reads the file of a [`Config`] again and the profile of the name, as Plover's
    /// `reload_config`.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::reload`] and [`Setup::load`] do.
    pub fn reload(config: &Config, profile: &str) -> Result<Self, ConfigError> {
        Self::load(config.reload()?, Some(profile))
    }

    /// Reads the configuration of a directory as [`Config::load_dir`] does, and its default
    /// profile as [`Setup::load`] does.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::load_dir`] and [`Setup::load`] do.
    pub fn load_dir(dir: &Path) -> Result<Self, ConfigError> {
        Self::load(Config::load_dir(dir)?, None)
    }
}

/// Outcome of checking the configuration that [`Args`] pick, as `doctor` prints it.
#[derive(Debug)]
pub struct Report {
    /// Configuration file, if the platform has a configuration directory or one was given.
    pub path: Option<PathBuf>,
    /// Whether the file exists.
    ///
    /// A missing file at the default path reads as an empty one.
    pub exists: bool,
    /// Problems found, from [`Config::load`] and [`Config::check`].
    pub problems: Vec<Arc<ConfigError>>,
}

impl Report {
    /// Loads and checks the configuration that [`Args`] pick.
    pub fn new(args: &Args) -> Self {
        let (path, problems) = match args.load_config() {
            Ok(mut config) => {
                let mut problems = config.take_problems();
                let found = config.check(args.profile.as_deref());
                problems.extend(found.into_iter().map(Arc::new));
                (Some(config.path), problems)
            }
            Err(e) => (args.config_path(), vec![Arc::new(e)]),
        };
        let exists = path.as_deref().is_some_and(Path::exists);
        Self {
            path,
            exists,
            problems,
        }
    }

    /// Returns whether no problem was found.
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }

    /// Prints the report and exits, with status 1 if a problem was found.
    pub fn print_and_exit(&self) -> ! {
        print!("{self}");
        process::exit(if self.is_ok() { 0 } else { 1 });
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.path {
            Some(path) if self.exists => writeln!(f, "config: {}", path.display())?,
            Some(path) => writeln!(f, "config: {} (not found, using defaults)", path.display())?,
            None => writeln!(f, "config: none")?,
        }
        for problem in &self.problems {
            writeln!(f, "error: {problem}")?;
            let mut source = std::error::Error::source(&**problem);
            while let Some(e) = source {
                writeln!(f, "  caused by: {e}")?;
                source = e.source();
            }
        }
        match self.problems.len() {
            0 => writeln!(f, "no problems found"),
            1 => writeln!(f, "1 problem found"),
            n => writeln!(f, "{n} problems found"),
        }
    }
}

/// Exits after a subcommand, printing its error and the causes of that, if any.
#[cfg(not(target_family = "wasm"))]
fn exit_with<E: Into<Box<dyn std::error::Error>>>(result: Result<(), E>) -> ! {
    let Err(e) = result.map_err(Into::into) else {
        process::exit(0);
    };
    eprintln!("error: {e}");
    let mut source = e.source();
    while let Some(e) = source {
        eprintln!("  caused by: {e}");
        source = e.source();
    }
    process::exit(1);
}

/// Returns the configuration file of a directory.
fn file_in(dir: &Path) -> PathBuf {
    dir.join(CONFIG_FILE)
}

/// Returns the directory of a configuration file.
fn dir_of(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

/// Subcommand of qlover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Runs in the terminal, even if there is a GUI.
    Tui,
    /// Runs without a window, printing strokes and messages.
    Headless,
    /// Checks the configuration and prints a [`Report`] instead of running.
    Doctor,
    /// Prints the directory of the configuration.
    ConfigDir,
    /// Prints the configuration file, which may not exist.
    ConfigFile,
    /// Sends a command to the qlover that runs with the configuration.
    SendCommand(String),
    /// Installs or updates plugins.
    Plugin(PluginCommand),
    /// Writes the profile as a [table](crate::table) for a keyboard.
    Export(PathBuf),
    /// Prints [`Args::VERSION`].
    Version,
}

/// Where [`Args`] read the configuration from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigLocation {
    /// Configuration file, which must exist.
    File(PathBuf),
    /// Directory of a [`CONFIG_FILE`], as in [`Config::load_dir`].
    Dir(PathBuf),
}

/// Command line of qlover, with the options that pick the configuration.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Subcommand, if any.
    pub command: Option<Command>,
    /// Configuration, instead of [`Config::default_path`].
    pub config: Option<ConfigLocation>,
    /// Profile to use, instead of the default one of the configuration.
    pub profile: Option<String>,
    /// Whether [`Command::Export`] leaves out the word list of the orthography.
    pub no_word_list: bool,
}

impl Args {
    /// Name of the command with its version.
    pub const VERSION: &str = concat!("qlover ", env!("CARGO_PKG_VERSION"));

    /// Name of the application with its version, as the frontends show it.
    pub const TITLE: &str = concat!("Qlover ", env!("CARGO_PKG_VERSION"));

    /// Help text of the commands and options.
    pub const USAGE: &str = "\
Commands:
  tui                 Run in the terminal
  headless            Run without a window, printing strokes and messages
  doctor              Check the configuration and its dictionaries, then exit
  config-dir          Print the directory of the configuration, then exit
  config-file         Print the path of the configuration file, then exit
  send-command <CMD>  Have the running Qlover do {PLOVER:<CMD>}, such as lookup
  export <FILE>       Write the system and dictionaries for the firmware of a keyboard
  plugin install <URL>    Clone a plugin and fetch its sources, with git
  plugin reinstall <URL>  Install a plugin in place of the one there, with its changes lost;
                          the name of an installed one works too
  plugin update [<NAME>]  Pull the installed plugins, or one, and fetch their sources
  plugin uninstall <NAME> Remove an installed plugin, with its changes lost
  plugin fetch <PLUGIN> [<SOURCE>...]
                          Fetch the sources of a plugin, given its name or folder, or only
                          those named, as optional ones have to be
  plugin unfetch <PLUGIN> <SOURCE>
                          Remove an optional source of a plugin

Options:
  --config <FILE>     Configuration file, instead of <config dir>/qlover/config.toml
  --config-dir <DIR>  Directory of config.toml, instead of <config dir>/qlover
  --profile <NAME>    Profile to use, instead of the default one
  --no-word-list      Leave the word list out of an export, which takes 4 bytes for each word
  -h, --help          Print this help
  -V, --version       Print the version

A folder qlover-data next to the program keeps the configuration and the plugins
instead of the folders of the user.";

    /// Reads the configuration that the options pick.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::load`] and [`Config::load_dir`] do.
    pub fn load_config(&self) -> Result<Config, ConfigError> {
        match &self.config {
            None => Config::load(None),
            Some(ConfigLocation::File(path)) => Config::load(Some(path)),
            Some(ConfigLocation::Dir(dir)) => Config::load_dir(dir),
        }
    }

    /// Reads the configuration that the options pick, to start with.
    ///
    /// A file that is not TOML reads as an empty one, with its error among the
    /// [problems](Config::take_problems), and is not written to until it is fixed.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read.
    pub fn start_config(&self) -> Result<Config, ConfigError> {
        self.load_config().or_else(|e| match e {
            ConfigError::Parse { ref path, .. } => Ok(Config {
                path: path.clone(),
                file: ConfigFile::default(),
                problems: vec![Arc::new(e)],
            }),
            e => Err(e),
        })
    }

    /// Returns the configuration file that the options pick, if the platform has a configuration
    /// directory or one was given.
    pub fn config_path(&self) -> Option<PathBuf> {
        match &self.config {
            None => Config::default_path(),
            Some(ConfigLocation::File(path)) => Some(path.clone()),
            Some(ConfigLocation::Dir(dir)) => Some(file_in(dir)),
        }
    }

    /// Parses command-line arguments, without the program name.
    ///
    /// Returns `None` if the arguments ask for help.
    ///
    /// # Errors
    ///
    /// Returns a [`lexopt::Error`] for an unknown or incomplete option, or for more than one of
    /// `--config` and `--config-dir`.
    pub fn parse(
        args: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Result<Option<Self>, lexopt::Error> {
        use lexopt::prelude::*;

        let mut parsed = Self::default();
        let mut parser = lexopt::Parser::from_args(args);
        while let Some(arg) = parser.next()? {
            match arg {
                Long(flag @ ("config" | "config-dir")) => {
                    if parsed.config.is_some() {
                        return Err("only one of --config and --config-dir may be given".into());
                    }
                    let is_file = flag == "config";
                    let path = PathBuf::from(parser.value()?);
                    parsed.config = Some(if is_file {
                        ConfigLocation::File(path)
                    } else {
                        ConfigLocation::Dir(path)
                    });
                }
                Long("profile") => parsed.profile = Some(parser.value()?.string()?),
                Short('h') | Long("help") => return Ok(None),
                Short('V') | Long("version") => {
                    parsed.command = Some(Command::Version);
                    return Ok(Some(parsed));
                }
                Value(value) if parsed.command.is_none() && value == "tui" => {
                    parsed.command = Some(Command::Tui);
                }
                Value(value) if parsed.command.is_none() && value == "headless" => {
                    parsed.command = Some(Command::Headless);
                }
                Value(value) if parsed.command.is_none() && value == "doctor" => {
                    parsed.command = Some(Command::Doctor);
                }
                Value(value) if parsed.command.is_none() && value == "config-dir" => {
                    parsed.command = Some(Command::ConfigDir);
                }
                Value(value) if parsed.command.is_none() && value == "config-file" => {
                    parsed.command = Some(Command::ConfigFile);
                }
                Value(value) if parsed.command.is_none() && value == "send-command" => {
                    let command = parser.value()?.string()?;
                    parsed.command = Some(Command::SendCommand(command));
                }
                Value(value) if parsed.command.is_none() && value == "export" => {
                    parsed.command = Some(Command::Export(parser.value()?.into()));
                }
                Long("no-word-list") => {
                    parsed.no_word_list = true;
                }
                Value(value) if parsed.command.is_none() && value == "plugin" => {
                    let command = match parser.value()?.string()?.as_str() {
                        "install" => PluginCommand::Install(parser.value()?.string()?),
                        "reinstall" => PluginCommand::Reinstall(parser.value()?.string()?),
                        "update" => PluginCommand::Update(None),
                        "uninstall" => PluginCommand::Uninstall(parser.value()?.string()?),
                        "fetch" => PluginCommand::Fetch {
                            plugin: parser.value()?.into(),
                            sources: Vec::new(),
                        },
                        "unfetch" => PluginCommand::Unfetch {
                            plugin: parser.value()?.into(),
                            source: parser.value()?.string()?,
                        },
                        other => return Err(format!("unknown plugin command {other:?}").into()),
                    };
                    parsed.command = Some(Command::Plugin(command));
                }
                Value(value)
                    if parsed.command == Some(Command::Plugin(PluginCommand::Update(None))) =>
                {
                    let command = PluginCommand::Update(Some(value.string()?));
                    parsed.command = Some(Command::Plugin(command));
                }
                Value(value) => match &mut parsed.command {
                    Some(Command::Plugin(PluginCommand::Fetch { sources, .. })) => {
                        sources.push(value.string()?);
                    }
                    _ => return Err(Value(value).unexpected()),
                },
                _ => return Err(arg.unexpected()),
            }
        }
        Ok(Some(parsed))
    }

    /// Runs the subcommand and exits, unless there is none or it names a frontend.
    #[cfg(not(target_family = "wasm"))]
    pub fn run_command(&self) {
        match &self.command {
            None | Some(Command::Tui | Command::Headless) => {}
            Some(Command::Doctor) => Report::new(self).print_and_exit(),
            Some(Command::Version) => {
                println!("{}", Self::VERSION);
                process::exit(0);
            }
            Some(Command::ConfigDir) => exit_with(self.print_config_path(dir_of)),
            Some(Command::ConfigFile) => exit_with(self.print_config_path(|path| path)),
            Some(Command::Plugin(command)) => exit_with(command.run()),
            Some(Command::Export(path)) => exit_with(self.export(path)),
            Some(Command::SendCommand(command)) => {
                let path = self.config_path().unwrap_or_default();
                let dir = dir_of(&path);
                if let Err(e) = crate::remote::send(dir, command) {
                    eprintln!("error: no running Qlover found for {}: {e}", dir.display());
                    process::exit(1);
                }
                process::exit(0);
            }
        }
    }

    /// Prints what a function takes from the absolute path of the configuration file.
    #[cfg(not(target_family = "wasm"))]
    fn print_config_path(
        &self,
        of: impl Fn(&Path) -> &Path,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = self.config_path().ok_or(ConfigError::NoConfigDir)?;
        println!("{}", of(&std::path::absolute(path)?).display());
        Ok(())
    }

    /// Writes the profile that the options pick as a [table](crate::table), and prints its size.
    ///
    /// # Errors
    ///
    /// Returns an error if the profile cannot be loaded whole, keyboards lack something that it
    /// needs, or the file cannot be written.
    #[cfg(not(target_family = "wasm"))]
    pub fn export(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let mut setup = Setup::load(self.load_config()?, self.profile.as_deref())?;
        if let Some(problem) = setup.config.take_problems().into_iter().next() {
            return Err(problem.into());
        }
        let table = crate::table::write(&setup, !self.no_word_list)?;
        fs::write(path, &table)?;
        println!("{}: {} bytes", path.display(), table.len());
        Ok(())
    }

    /// Parses the arguments of the process, printing the help and exiting if they ask for it or
    /// are invalid.
    pub fn from_env_or_exit() -> Self {
        match Self::parse(std::env::args_os().skip(1)) {
            Ok(Some(args)) => args,
            Ok(None) => {
                println!("{}\n\n{}", Self::VERSION, Self::USAGE);
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("error: {e}\n\n{}", Self::USAGE);
                std::process::exit(2);
            }
        }
    }
}
