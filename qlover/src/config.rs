//! User configuration, read from a TOML file with one profile per setup.
//!
//! The file is `config.toml` in the qlover directory, which [`Args`] can pick and which defaults to
//! `<config dir>/qlover`, where the config directory is `$XDG_CONFIG_HOME` if set to an absolute
//! path on Linux or macOS, or else `~/.config` on Linux, `~/Library/Application Support` on macOS
//! and `%APPDATA%` on Windows:
//!
//! ```toml
//! default_profile = "main"
//!
//! [profiles.main]
//! system = "builtin:english"
//! chord_mode = "first-up"
//! double_tap_repeat = false
//! repeat_delay_ms = 200
//! repeat_interval_ms = 30
//! dictionaries = ["user.json", { path = "main.json", enabled = false }, "builtin:numbers"]
//! space_placement = "before"
//! start_capitalized = false
//! start_attached = false
//! ```
//!
//! `system` is `builtin:<name>` for a [`BuiltinSystem`], or the folder of a `system.toml` as in
//! [`data`](crate::model::systems::data). Dictionary paths are relative to the directory of the
//! file, and earlier dictionaries take precedence. `builtin:<name>` names a [`Builtin`]
//! dictionary. A dictionary written as a table with `enabled = false` is read but does not
//! translate, as a dictionary unchecked in Plover. Every field is optional: the system defaults to
//! English Stenotype, and missing dictionaries are read as the default dictionaries of the system.
//! The output settings are Plover's: spaces `before` or `after` words, and whether the first word
//! is capitalized or attached to the text before it, all off by default. Double-tap repeat is
//! Plover HID's: a chord stroked, then pressed again and held past the delay, repeats at each
//! interval.

#[cfg(test)]
mod test;

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fmt, fs, io,
    path::{Path, PathBuf},
    process,
    time::Duration,
};

use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor, value::MapAccessDeserializer},
};
use thiserror::Error;

use crate::{
    input::chord::{ChordMode, Repeat},
    model::{
        dictionary::{self, Builtin, Dictionaries, Outline, Output, StenoDictionary},
        formatting::FormatOptions,
        keys::StenoKeyboardLayout,
        orthography::OrthographyError,
        systems::{
            BuiltinSystem, StenoSystem,
            data::{DataSystem, SystemError},
        },
    },
};

/// Name of the file that defines a system in its folder.
pub const SYSTEM_FILE: &str = "system.toml";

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

    /// A word list of an orthography is not valid.
    #[error("invalid word list {}", path.display())]
    WordList {
        /// Word list file.
        path: PathBuf,
        /// Error of the word list.
        #[source]
        source: OrthographyError,
    },

    /// A key that holds profiles is not a table, found while editing the file.
    #[error("{key} in {} is not a table", path.display())]
    NotATable {
        /// Configuration file.
        path: PathBuf,
        /// Dotted key of the value.
        key: String,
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

/// Contents of the configuration file.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    /// Profile used when none is given, [`DEFAULT_PROFILE`] if `None`.
    default_profile: Option<String>,
    /// Profiles by name.
    #[serde(default)]
    profiles: BTreeMap<String, Profile>,
}

/// Settings of one setup.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Profile {
    /// Steno system.
    pub system: SystemSource,
    /// When chords are reported.
    pub chord_mode: ChordMode,
    /// Whether a chord stroked and then held repeats.
    pub double_tap_repeat: bool,
    /// Milliseconds a chord is held before it repeats.
    pub repeat_delay_ms: u64,
    /// Milliseconds between repeats.
    pub repeat_interval_ms: u64,
    /// Dictionaries, the first taking precedence, or `None` for the defaults of the system.
    pub dictionaries: Option<Vec<DictionaryConfig>>,
    /// Whether spaces go before or after words.
    pub space_placement: SpacePlacement,
    /// Whether the first word is capitalized.
    pub start_capitalized: bool,
    /// Whether the first word attaches to the text before it.
    pub start_attached: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            system: SystemSource::Builtin(BuiltinSystem::English),
            chord_mode: ChordMode::default(),
            double_tap_repeat: false,
            repeat_delay_ms: 200,
            repeat_interval_ms: 30,
            dictionaries: None,
            space_placement: SpacePlacement::Before,
            start_capitalized: false,
            start_attached: false,
        }
    }
}

/// Where spaces go between words, as Plover's space placement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpacePlacement {
    /// Before each word, Plover's default.
    #[default]
    Before,
    /// After each word.
    After,
}

impl Profile {
    /// Returns the double-tap [`Repeat`], or `None` if off.
    pub fn repeat(&self) -> Option<Repeat> {
        self.double_tap_repeat.then(|| Repeat {
            delay: Duration::from_millis(self.repeat_delay_ms),
            interval: Duration::from_millis(self.repeat_interval_ms),
        })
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

/// Steno system of a [`Profile`]: a [`BuiltinSystem`], or the folder of a `system.toml` file.
///
/// # Serialization format
///
/// A source is serialized as `builtin:<name>` or the path of the folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub enum SystemSource {
    /// System built into qlover.
    Builtin(BuiltinSystem),
    /// Folder with a [`SYSTEM_FILE`].
    Dir(PathBuf),
}

impl TryFrom<String> for SystemSource {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        match s.strip_prefix("builtin:") {
            Some(name) => BuiltinSystem::from_name(name)
                .map(Self::Builtin)
                .ok_or_else(|| format!("unknown builtin system: {name}")),
            None => Ok(Self::Dir(PathBuf::from(s))),
        }
    }
}

impl SystemSource {
    /// Reads the system.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the system file cannot be read or is not valid.
    pub fn load(&self) -> Result<DataSystem, ConfigError> {
        let dir = match self {
            Self::Builtin(builtin) => return Ok(builtin.load()),
            Self::Dir(dir) => dir,
        };
        let path = dir.join(SYSTEM_FILE);
        let text = fs::read_to_string(&path).map_err(|source| ConfigError::Read {
            path: path.clone(),
            source,
        })?;
        DataSystem::from_toml(&text).map_err(|source| ConfigError::System { path, source })
    }
}

/// Dictionary of a [`Profile`]: a file in Plover JSON format, or a [`Builtin`] one.
///
/// # Serialization format
///
/// A source is serialized as `builtin:<name>` or the path of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum DictionarySource {
    /// File in Plover JSON format.
    File(PathBuf),
    /// Dictionary that qlover generates.
    Builtin(Builtin),
}

impl TryFrom<String> for DictionarySource {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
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
            Self::Builtin(builtin) => write!(f, "builtin:{}", builtin.name()),
        }
    }
}

impl DictionarySource {
    /// Reads or generates the dictionary, normalizing its outlines for a [`StenoKeyboardLayout`].
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not valid.
    pub fn load(&self, layout: &StenoKeyboardLayout) -> Result<StenoDictionary, ConfigError> {
        let path = match self {
            Self::File(path) => path,
            Self::Builtin(builtin) => return Ok(builtin.generate(layout)),
        };
        let text = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.clone(),
            source,
        })?;
        StenoDictionary::from_plover_json(&text, layout).map_err(|source| ConfigError::Dictionary {
            path: path.clone(),
            source,
        })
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
    /// Reads the system of the profile.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the system file cannot be read or is not valid.
    pub fn load_system(&self) -> Result<DataSystem, ConfigError> {
        self.system.load()
    }

    /// Returns the dictionaries of the profile, or else the default dictionaries of its system,
    /// enabled, with their paths resolved against the folder of the system.
    pub fn dictionary_sources(&self, system: &DataSystem) -> Vec<DictionaryConfig> {
        if let Some(dictionaries) = &self.dictionaries {
            return dictionaries.clone();
        }
        system
            .default_dictionaries()
            .iter()
            .map(
                |d| match (DictionarySource::try_from(d.clone()), &self.system) {
                    (Ok(DictionarySource::File(path)), SystemSource::Dir(dir)) => {
                        DictionarySource::File(dir.join(path)).into()
                    }
                    (Ok(source), _) => source.into(),
                    (Err(e), _) => unreachable!("systems check their default dictionaries: {e}"),
                },
            )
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
            .find_map(|(i, d)| match &d.source {
                DictionarySource::File(path) if d.enabled => Some((i, path.clone())),
                _ => None,
            })
    }

    /// Reads or generates the [dictionaries](Self::dictionary_sources) in order, disabled ones
    /// included, normalizing their outlines for the system.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if a dictionary cannot be read or is not valid.
    pub fn load_dictionaries(&self, system: &DataSystem) -> Result<Dictionaries, ConfigError> {
        let stack = self
            .dictionary_sources(system)
            .iter()
            .map(|d| {
                let mut dict = d.source.load(system.keyboard())?;
                dict.enabled = d.enabled;
                Ok(dict)
            })
            .collect::<Result<_, _>>()?;
        Ok(Dictionaries { stack })
    }
}

/// Adds an entry to a Plover JSON dictionary file, as
/// [`add_to_plover_json`](crate::model::dictionary::add_to_plover_json) does.
///
/// # Errors
///
/// Returns a [`ConfigError`] if the file cannot be read or written, or is not valid.
pub fn add_entry(
    path: &Path,
    outline: &Outline,
    output: &Output,
    layout: &StenoKeyboardLayout,
) -> Result<(), ConfigError> {
    let json = fs::read_to_string(path).map_err(|source| ConfigError::Read {
        path: path.to_owned(),
        source,
    })?;
    let text =
        dictionary::add_to_plover_json(&json, outline, output, layout).map_err(|source| {
            ConfigError::Dictionary {
                path: path.to_owned(),
                source,
            }
        })?;
    fs::write(path, text).map_err(|source| ConfigError::Write {
        path: path.to_owned(),
        source,
    })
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

/// Returns the value of `$XDG_CONFIG_HOME` if it is an absolute path outside Windows, or else the
/// platform configuration directory.
fn config_dir(xdg_config_home: Option<OsString>) -> Option<PathBuf> {
    // The XDG spec says to ignore relative paths; `dirs` honors the variable only on Linux.
    xdg_config_home
        .map(PathBuf::from)
        .filter(|dir| !cfg!(windows) && dir.is_absolute())
        .or_else(dirs::config_dir)
}

/// Configuration read from a file.
#[derive(Debug)]
pub struct Config {
    /// File that the configuration was read from, which may not exist.
    path: PathBuf,
    /// Contents of the file.
    file: ConfigFile,
}

impl Config {
    /// Returns the qlover directory in the configuration directory of the user.
    pub fn default_dir() -> Option<PathBuf> {
        config_dir(std::env::var_os("XDG_CONFIG_HOME")).map(|dir| dir.join("qlover"))
    }

    /// Returns the path of the configuration file in the configuration directory of the user.
    pub fn default_path() -> Option<PathBuf> {
        Self::default_dir().map(|dir| dir.join(CONFIG_FILE))
    }

    /// Reads the configuration from a file, or from [`Config::default_path`] if `None`.
    ///
    /// A missing file at the default path reads as an empty configuration.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not valid.
    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        match path {
            Some(path) => Self::read(path.to_owned(), true),
            None => Self::read(Self::default_path().ok_or(ConfigError::NoConfigDir)?, false),
        }
    }

    /// Reads the [`CONFIG_FILE`] of a directory, which reads as an empty configuration if missing.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the directory is missing or is not one, or if the file cannot
    /// be read or is not valid.
    pub fn load_dir(dir: &Path) -> Result<Self, ConfigError> {
        let read_error = |source| ConfigError::Read {
            path: dir.to_owned(),
            source,
        };
        let metadata = fs::metadata(dir).map_err(read_error)?;
        if !metadata.is_dir() {
            return Err(read_error(io::ErrorKind::NotADirectory.into()));
        }
        Self::read(dir.join(CONFIG_FILE), false)
    }

    /// Reads a configuration file, which reads as an empty configuration if missing and optional.
    fn read(path: PathBuf, required: bool) -> Result<Self, ConfigError> {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if !required && e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(source) => return Err(ConfigError::Read { path, source }),
        };
        let file = toml::from_str(&text).map_err(|source| ConfigError::Parse {
            path: path.clone(),
            source,
        })?;
        Ok(Self { path, file })
    }

    /// Reads the file of the configuration again, which reads as an empty configuration if it is
    /// gone.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not valid.
    pub fn reload(&self) -> Result<Self, ConfigError> {
        Self::read(self.path.clone(), false)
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
        self.path.parent().unwrap_or(Path::new(""))
    }

    /// Returns the name of the profile to use: the given one, or else the default one.
    pub fn profile_name<'a>(&'a self, name: Option<&'a str>) -> &'a str {
        name.or(self.file.default_profile.as_deref())
            .unwrap_or(DEFAULT_PROFILE)
    }

    /// Returns a profile with its system and dictionary paths resolved against the directory of
    /// the file.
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

    /// Reads the system of a profile with the word list of its orthography, if found.
    ///
    /// The word list is looked up in the configuration directory, then in the folder of the
    /// system, as Plover looks in its configuration directory before the system assets. A missing
    /// word list leaves the orthography without one.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the system or its word list cannot be read or is not valid.
    pub fn load_system(&self, profile: &Profile) -> Result<DataSystem, ConfigError> {
        let mut system = profile.load_system()?;
        let Some(name) = system.word_list() else {
            return Ok(system);
        };
        let mut dirs = vec![self.dir()];
        if let SystemSource::Dir(dir) = &profile.system {
            dirs.push(dir);
        }
        let Some(path) = dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file()) else {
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

    /// Returns a profile of the file with its system and dictionary paths resolved against the
    /// directory of the file.
    fn resolve(&self, profile: &Profile) -> Profile {
        let mut profile = profile.clone();
        let dir = self.dir();
        if let SystemSource::Dir(path) = &mut profile.system {
            *path = dir.join(&*path);
        }
        for d in profile.dictionaries.iter_mut().flatten() {
            if let DictionarySource::File(path) = &mut d.source {
                *path = dir.join(&*path);
            }
        }
        profile
    }

    /// Returns the [`ConfigError`]s of the profile to run with, and of every system and
    /// dictionary in the file.
    ///
    /// The profile is the given name, or else the default one, as in [`Config::profile_name`]. A
    /// system or dictionary shared by profiles is reported once.
    pub fn check(&self, profile: Option<&str>) -> Vec<ConfigError> {
        let mut problems = Vec::new();
        if let Err(e) = self.profile(self.profile_name(profile)) {
            problems.push(e);
        }
        let mut checked_systems = Vec::new();
        let mut checked = Vec::new();
        for profile in self.file.profiles.values() {
            let profile = self.resolve(profile);
            let seen = checked_systems.contains(&profile.system);
            let system = match self.load_system(&profile) {
                Ok(system) => system,
                Err(e) => {
                    if !seen {
                        problems.push(e);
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
                if checked.contains(&source) {
                    continue;
                }
                if let Err(e) = source.load(system.keyboard()) {
                    problems.push(e);
                }
                checked.push(source);
            }
        }
        problems
    }

    /// Writes the chord mode of a profile to the file, keeping the rest of it as written.
    ///
    /// Creates the file and the profile if they do not exist.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written.
    pub fn save_chord_mode(&mut self, profile: &str, mode: ChordMode) -> Result<(), ConfigError> {
        self.edit_profile(profile, |table| {
            match table
                .get_mut("chord_mode")
                .and_then(toml_edit::Item::as_value_mut)
            {
                Some(value) => {
                    let decor = value.decor().clone();
                    *value = mode.name().into();
                    *value.decor_mut() = decor;
                }
                None => {
                    table.insert("chord_mode", toml_edit::value(mode.name()));
                }
            }
        })?;
        self.file
            .profiles
            .entry(profile.to_owned())
            .or_default()
            .chord_mode = mode;
        Ok(())
    }

    /// Writes which dictionaries of a profile are enabled to the file, keeping the rest of it as
    /// written, from the [dictionaries](Profile::dictionary_sources) of the profile with their
    /// new states.
    ///
    /// A profile that lists as many dictionaries keeps their paths as written. Otherwise the
    /// list is written in full, as when the profile reads the defaults of its system.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written.
    pub fn save_dictionaries(
        &mut self,
        profile: &str,
        dictionaries: &[DictionaryConfig],
    ) -> Result<(), ConfigError> {
        let mut in_place = false;
        self.edit_profile(profile, |table| {
            if let Some(array) = table
                .get_mut("dictionaries")
                .and_then(toml_edit::Item::as_array_mut)
                && array.len() == dictionaries.len()
            {
                in_place = true;
                for (value, d) in array.iter_mut().zip(dictionaries) {
                    let source = match &*value {
                        toml_edit::Value::String(s) => Some(s.value().clone()),
                        toml_edit::Value::InlineTable(t) => t
                            .get("path")
                            .and_then(toml_edit::Value::as_str)
                            .map(str::to_owned),
                        _ => None,
                    };
                    let source = source.unwrap_or_else(|| d.source.to_string());
                    let decor = value.decor().clone();
                    *value = d.to_toml(&source);
                    *value.decor_mut() = decor;
                }
                return;
            }
            let array = dictionaries
                .iter()
                .map(|d| d.to_toml(&d.source.to_string()))
                .collect::<toml_edit::Array>();
            table.insert("dictionaries", toml_edit::value(array));
        })?;
        let entry = self.file.profiles.entry(profile.to_owned()).or_default();
        match &mut entry.dictionaries {
            Some(listed) if in_place => {
                for (d, new) in listed.iter_mut().zip(dictionaries) {
                    d.enabled = new.enabled;
                }
            }
            listed => *listed = Some(dictionaries.to_vec()),
        }
        Ok(())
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
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(source) => {
                return Err(ConfigError::Read {
                    path: self.path.clone(),
                    source,
                });
            }
        };
        let mut doc =
            text.parse::<toml_edit::DocumentMut>()
                .map_err(|source| ConfigError::Edit {
                    path: self.path.clone(),
                    source,
                })?;
        let not_a_table = |key: &str| ConfigError::NotATable {
            path: self.path.clone(),
            key: key.to_owned(),
        };
        let profiles = doc
            .entry("profiles")
            .or_insert_with(|| {
                let mut profiles = toml_edit::Table::new();
                profiles.set_implicit(true);
                toml_edit::Item::Table(profiles)
            })
            .as_table_like_mut()
            .ok_or_else(|| not_a_table("profiles"))?;
        let table = profiles
            .entry(profile)
            .or_insert(toml_edit::Item::Table(toml_edit::Table::new()))
            .as_table_like_mut()
            .ok_or_else(|| not_a_table(&format!("profiles.{profile}")))?;
        edit(table);

        let write = |path: &Path| -> io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(path, doc.to_string())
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
}

impl Setup {
    /// Picks a profile of a [`Config`] by name, or else its default one, and reads its system
    /// and dictionaries.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the profile is unknown, or its system or a dictionary cannot be
    /// read or is not valid.
    pub fn load(config: Config, profile: Option<&str>) -> Result<Self, ConfigError> {
        let profile_name = config.profile_name(profile).to_owned();
        let profile = config.profile(&profile_name)?;
        let system = config.load_system(&profile)?;
        let dicts = profile.load_dictionaries(&system)?;
        Ok(Self {
            config,
            profile_name,
            profile,
            system,
            dicts,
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
    /// Problems found, from [`Config::load`] or else [`Config::check`].
    pub problems: Vec<ConfigError>,
}

impl Report {
    /// Loads and checks the configuration that [`Args`] pick.
    pub fn new(args: &Args) -> Self {
        let (path, problems) = match args.load_config() {
            Ok(config) => {
                let problems = config.check(args.profile.as_deref());
                (Some(config.path), problems)
            }
            Err(e) => (args.config_path(), vec![e]),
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
            let mut source = std::error::Error::source(problem);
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

/// Subcommand of the binaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Checks the configuration and prints a [`Report`] instead of running.
    Doctor,
}

/// Where [`Args`] read the configuration from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigLocation {
    /// Configuration file, which must exist.
    File(PathBuf),
    /// Directory of a [`CONFIG_FILE`], as in [`Config::load_dir`].
    Dir(PathBuf),
}

/// Command-line options that pick the configuration, shared by the binaries.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Subcommand, if any.
    pub command: Option<Command>,
    /// Configuration, instead of [`Config::default_path`].
    pub config: Option<ConfigLocation>,
    /// Profile to use, instead of the default one of the configuration.
    pub profile: Option<String>,
}

impl Args {
    /// Help text of the options.
    pub const USAGE: &str = "\
Commands:
  doctor            Check the configuration and its dictionaries, then exit

Options:
  --config <FILE>     Configuration file, instead of <config dir>/qlover/config.toml
  --config-dir <DIR>  Directory of config.toml, instead of <config dir>/qlover
  --profile <NAME>    Profile to use, instead of the default one
  -h, --help          Print this help";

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

    /// Returns the configuration file that the options pick, if the platform has a configuration
    /// directory or one was given.
    pub fn config_path(&self) -> Option<PathBuf> {
        match &self.config {
            None => Config::default_path(),
            Some(ConfigLocation::File(path)) => Some(path.clone()),
            Some(ConfigLocation::Dir(dir)) => Some(dir.join(CONFIG_FILE)),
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
                Value(value) if parsed.command.is_none() && value == "doctor" => {
                    parsed.command = Some(Command::Doctor);
                }
                _ => return Err(arg.unexpected()),
            }
        }
        Ok(Some(parsed))
    }

    /// Parses the arguments of the process, printing the help and exiting if they ask for it or
    /// are invalid.
    pub fn from_env_or_exit() -> Self {
        match Self::parse(std::env::args_os().skip(1)) {
            Ok(Some(args)) => args,
            Ok(None) => {
                println!("{}", Self::USAGE);
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("error: {e}\n\n{}", Self::USAGE);
                std::process::exit(2);
            }
        }
    }
}
