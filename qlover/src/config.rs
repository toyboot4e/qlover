//! User configuration, read from a TOML file with one profile per setup.
//!
//! The file lives at `<config dir>/qlover/config.toml`, where the config directory is
//! `$XDG_CONFIG_HOME` if set to an absolute path on Linux or macOS, or else `~/.config` on Linux,
//! `~/Library/Application Support` on macOS and `%APPDATA%` on Windows:
//!
//! ```toml
//! default_profile = "main"
//!
//! [profiles.main]
//! chord_mode = "first-up"
//! dictionaries = ["user.json", "main.json", "builtin:numbers"]
//! ```
//!
//! Dictionary paths are relative to the directory of the file, and earlier dictionaries take
//! precedence. `builtin:<name>` names a [`Builtin`] dictionary. Every field is optional, and
//! missing dictionaries are read as the builtin ones.

#[cfg(test)]
mod test;

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use thiserror::Error;

use crate::{
    input::chord::ChordMode,
    model::{
        dictionary::{Builtin, Dictionaries, StenoDictionary},
        keys::StenoKeyboardLayout,
    },
};

/// Name of the profile used when the file names no default profile.
pub const DEFAULT_PROFILE: &str = "default";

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

    /// A key that holds profiles is not a table, found while editing the file.
    #[error("{key} in {} is not a table", path.display())]
    NotATable {
        /// Configuration file.
        path: PathBuf,
        /// Dotted key of the value.
        key: String,
    },

    /// Writing the configuration file failed.
    #[error("cannot write {}", path.display())]
    Write {
        /// Configuration file.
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
    /// When chords are reported.
    pub chord_mode: ChordMode,
    /// Dictionaries, the first taking precedence.
    pub dictionaries: Vec<DictionarySource>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            chord_mode: ChordMode::default(),
            dictionaries: Builtin::ALL.map(DictionarySource::Builtin).to_vec(),
        }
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

impl Profile {
    /// Reads or generates the dictionaries in order, normalizing their outlines for a
    /// [`StenoKeyboardLayout`].
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if a dictionary cannot be read or is not valid.
    pub fn load_dictionaries(
        &self,
        layout: &StenoKeyboardLayout,
    ) -> Result<Dictionaries, ConfigError> {
        let stack = self
            .dictionaries
            .iter()
            .map(|source| {
                let path = match source {
                    DictionarySource::File(path) => path,
                    DictionarySource::Builtin(builtin) => return Ok(builtin.generate(layout)),
                };
                let text = fs::read_to_string(path).map_err(|source| ConfigError::Read {
                    path: path.clone(),
                    source,
                })?;
                StenoDictionary::from_plover_json(&text, layout).map_err(|source| {
                    ConfigError::Dictionary {
                        path: path.clone(),
                        source,
                    }
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(Dictionaries { stack })
    }
}

/// Returns `xdg_config_home` if it is an absolute path outside Windows, or else the platform
/// configuration directory.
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
    /// Returns the path of the configuration file in the configuration directory of the user.
    pub fn default_path() -> Option<PathBuf> {
        config_dir(std::env::var_os("XDG_CONFIG_HOME"))
            .map(|dir| dir.join("qlover").join("config.toml"))
    }

    /// Reads the configuration from a file, or from [`Config::default_path`] if `None`.
    ///
    /// A missing file at the default path reads as an empty configuration.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read or is not valid.
    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        let (path, required) = match path {
            Some(path) => (path.to_owned(), true),
            None => (Self::default_path().ok_or(ConfigError::NoConfigDir)?, false),
        };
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

    /// Returns the file that the configuration was read from.
    pub fn path(&self) -> &Path {
        &self.path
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
        let mut profile = match self.file.profiles.get(name) {
            Some(profile) => profile.clone(),
            None if name == DEFAULT_PROFILE => Profile::default(),
            None => {
                return Err(ConfigError::UnknownProfile {
                    name: name.to_owned(),
                    path: self.path.clone(),
                });
            }
        };
        let dir = self.path.parent().unwrap_or(Path::new(""));
        for source in &mut profile.dictionaries {
            if let DictionarySource::File(path) = source {
                *path = dir.join(&*path);
            }
        }
        Ok(profile)
    }

    /// Writes the chord mode of a profile to the file, keeping the rest of it as written.
    ///
    /// Creates the file and the profile if they do not exist.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the file cannot be read, parsed or written.
    pub fn save_chord_mode(&mut self, profile: &str, mode: ChordMode) -> Result<(), ConfigError> {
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

        let write = |path: &Path| -> io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(path, doc.to_string())
        };
        write(&self.path).map_err(|source| ConfigError::Write {
            path: self.path.clone(),
            source,
        })?;
        self.file
            .profiles
            .entry(profile.to_owned())
            .or_default()
            .chord_mode = mode;
        Ok(())
    }
}

/// Command-line options that pick the configuration, shared by the binaries.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Configuration file, instead of [`Config::default_path`].
    pub config: Option<PathBuf>,
    /// Profile to use, instead of the default one of the configuration.
    pub profile: Option<String>,
}

impl Args {
    /// Help text of the options.
    pub const USAGE: &str = "\
Options:
  --config <FILE>   Configuration file, instead of <config dir>/qlover/config.toml
  --profile <NAME>  Profile to use, instead of the default one
  -h, --help        Print this help";

    /// Parses command-line arguments, without the program name.
    ///
    /// Returns `None` if the arguments ask for help.
    ///
    /// # Errors
    ///
    /// Returns a [`lexopt::Error`] for an unknown or incomplete option.
    pub fn parse(
        args: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> Result<Option<Self>, lexopt::Error> {
        use lexopt::prelude::*;

        let mut parsed = Self::default();
        let mut parser = lexopt::Parser::from_args(args);
        while let Some(arg) = parser.next()? {
            match arg {
                Long("config") => parsed.config = Some(parser.value()?.into()),
                Long("profile") => parsed.profile = Some(parser.value()?.string()?),
                Short('h') | Long("help") => return Ok(None),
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
