//! Plugins: folders with a `plugin.toml` that add systems and dictionaries to qlover.
//!
//! ```toml
//! [systems]
//! english = "english.toml"
//! pinchord = "pinchord/system.toml"
//!
//! [dictionaries]
//! numbers = "numbers/two-digits.json"
//!
//! [sources.lapwing-aio]
//! git = "https://github.com/aerickt/plover-lapwing-aio"
//! rev = "ba917719aedd6c781794251a7ae555addd434b48"
//! ```
//!
//! The name of the folder is that of the plugin. `systems` has the system files, as
//! [`data`](crate::model::systems::data) reads them, by the names of the systems. Their paths are
//! relative to the folder and stay in it. qlover reads nothing that is not listed.
//!
//! `dictionaries` has dictionaries for any system with their keys, by their names. A profile names
//! one as `plugin:<plugin>/<name>`.
//!
//! `actions` are keys that `{@name}` taps in the systems of the plugin, as [`ActionConfig`] reads
//! them, but never programs to run, which only the configuration of the user can have.
//!
//! `sources` are git repositories with files that the others name as `<source>:<path>`, so that a
//! plugin needs no copy of them. [`PluginCommand`] fetches them into `sources/<source>` in the
//! folder. `rev` is a full commit hash. One that is `optional` is fetched only when the user asks
//! for it, and `description` tells what it is for.

#[cfg(test)]
mod test;

#[cfg(not(target_family = "wasm"))]
mod git;
#[cfg(not(target_family = "wasm"))]
pub use git::InstallError;
#[cfg(not(target_family = "wasm"))]
pub mod child;

use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use serde::Deserialize;
use thiserror::Error;

use super::{ConfigError, PluginsDir, action::ActionConfig};
use crate::model::systems::data::PluginDictionary;

/// Name of the file that defines a plugin in its folder.
pub const PLUGIN_FILE: &str = "plugin.toml";

/// Name of the folder in that of a plugin with a folder for each source.
const SOURCES_DIR: &str = "sources";

/// Error of reading a `plugin.toml` file.
#[derive(Debug, Error)]
pub enum PluginError {
    /// The file is not valid TOML, or does not have the fields of a plugin.
    #[error("invalid plugin file")]
    Parse(#[from] toml::de::Error),
    /// A path leads out of the folder of the plugin.
    #[error("{0:?} is outside of the plugin")]
    Outside(PathBuf),
    /// The name of a source is not a name of a folder, or has another meaning in system files.
    #[error("{0:?} cannot be the name of a source")]
    SourceName(String),
    /// The commit of a source is not a full hash.
    #[error("{0:?} is not a full commit hash")]
    Rev(String),
    /// The keys of an action do not parse.
    #[error("action {action:?} has keys that do not parse")]
    Keys {
        /// Name of the action.
        action: String,
        /// What is wrong with the keys.
        #[source]
        source: crate::output::key_combo::KeyComboError,
    },
    /// An action runs a program, which only the configuration of the user can do.
    #[error("action {0:?} runs a program, which only the configuration of the user can do")]
    Run(String),
}

/// Contents of `plugin.toml`.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct PluginFile {
    /// System files by the names of the systems.
    #[serde(default)]
    systems: BTreeMap<String, PathBuf>,
    /// Dictionary files by the names of the dictionaries, or `<source>:<path>`.
    #[serde(default)]
    dictionaries: BTreeMap<String, String>,
    /// Sources by their names.
    #[serde(default)]
    sources: BTreeMap<String, Source>,
    /// Actions of its systems by their names.
    #[serde(default)]
    actions: BTreeMap<String, ActionConfig>,
}

/// Git repository with files for the systems and dictionaries of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct Source {
    /// URL of the repository.
    git: String,
    /// Full hash of the commit.
    #[cfg_attr(test, schemars(regex(pattern = "^([0-9a-fA-F]{40}|[0-9a-fA-F]{64})$")))]
    rev: String,
    /// Whether it is fetched only when the user asks for it.
    #[serde(default)]
    optional: bool,
    /// What it is for, in a few words.
    description: Option<String>,
}

/// Source that the user can fetch and remove apart from the plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionalSource<'a> {
    /// Name of the source.
    pub name: &'a str,
    /// What it is for, if the plugin tells.
    pub description: Option<&'a str>,
    /// Whether it was there when the plugin was read.
    pub fetched: bool,
}

/// Plugin read from its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    /// Name of the folder.
    pub(super) name: String,
    /// Folder of the plugin.
    pub(super) dir: PathBuf,
    /// System files, relative to the folder, by the names of the systems.
    pub(super) systems: BTreeMap<String, PathBuf>,
    /// Dictionary files by the names of the dictionaries, as written in the file.
    dictionaries: BTreeMap<String, String>,
    /// Sources by their names.
    sources: BTreeMap<String, Source>,
    /// Actions of its systems by their names.
    pub(super) actions: BTreeMap<String, ActionConfig>,
    /// Names of the sources that were there when the plugin was read.
    fetched: HashSet<String>,
    /// Web page of the repository that it was cloned from.
    page: Option<String>,
}

/// Returns the URL that a git repository was cloned from, from the text of its configuration.
fn origin_of(git_config: &str) -> Option<&str> {
    let mut lines = git_config.lines().map(str::trim);
    lines.find(|line| *line == "[remote \"origin\"]")?;
    let mut fields = lines
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='));
    let (_, url) = fields.find(|(key, _)| key.trim() == "url")?;
    Some(url.trim())
}

/// Returns the web page of a git repository, by the URL to clone it from, or `None` for one that is
/// not on a host.
///
/// It is without the user and password that the URL can have.
fn page_of(url: &str) -> Option<String> {
    let (scheme, host, path) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_once('/')?;
            match scheme {
                "http" | "https" => (scheme, host, path),
                // The port is not that of the web server.
                "ssh" => (
                    "https",
                    host.rsplit_once(':').map_or(host, |(host, _)| host),
                    path,
                ),
                _ => return None,
            }
        }
        // This is for a form such as `git@github.com:user/repository`. A path of Windows can have a
        // colon too.
        None => {
            let (host, path) = url.split_once(':')?;
            if !host.contains('@') || host.contains(['/', '\\']) {
                return None;
            }
            ("https", host, path)
        }
    };
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    (!host.is_empty() && !path.is_empty()).then(|| format!("{scheme}://{host}/{path}"))
}

impl Plugin {
    /// Reads the plugin of a folder, given its name.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the plugin file cannot be read or is not valid.
    pub fn read(name: String, dir: PathBuf) -> Result<Self, ConfigError> {
        let path = dir.join(PLUGIN_FILE);
        let text = fs::read_to_string(&path).map_err(|source| ConfigError::Read {
            path: path.clone(),
            source,
        })?;
        let file =
            PluginFile::from_toml(&text).map_err(|source| ConfigError::Plugin { path, source })?;
        // Only a clone has it, and nothing else needs it.
        let git_config = fs::read_to_string(dir.join(".git/config")).unwrap_or_default();
        let fetched = file.sources.keys();
        let fetched = fetched.filter(|name| source_dir(&dir, name).is_dir());
        Ok(Self {
            fetched: fetched.cloned().collect(),
            page: origin_of(&git_config).and_then(page_of),
            name,
            dir,
            systems: file.systems,
            dictionaries: file.dictionaries,
            sources: file.sources,
            actions: file.actions,
        })
    }

    /// Returns the name of the folder.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the folder of the plugin.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Returns the URL of the web page of the repository that it was cloned from, if there is one.
    pub fn page(&self) -> Option<&str> {
        self.page.as_deref()
    }

    /// Returns the names of the systems, sorted.
    pub fn system_names(&self) -> impl Iterator<Item = &str> {
        self.systems.keys().map(String::as_str)
    }

    /// Returns the names of the dictionaries, sorted, without those in optional sources that are
    /// not fetched.
    pub fn dictionary_names(&self) -> impl Iterator<Item = &str> {
        let is_ready = |file: &str| {
            in_source(&self.sources, file).is_none_or(|(source, _)| {
                !self.is_optional(source) || self.fetched.contains(source)
            })
        };
        let ready = self.dictionaries.iter().filter(move |(_, f)| is_ready(f));
        ready.map(|(name, _)| name.as_str())
    }

    /// Returns the names of the dictionaries, sorted, without those in optional sources.
    pub(crate) fn basic_dictionary_names(&self) -> impl Iterator<Item = &str> {
        let is_basic = |file: &str| {
            in_source(&self.sources, file).is_none_or(|(source, _)| !self.is_optional(source))
        };
        let basic = self.dictionaries.iter().filter(move |(_, f)| is_basic(f));
        basic.map(|(name, _)| name.as_str())
    }

    /// Returns the optional sources, sorted by name.
    pub fn optional_sources(&self) -> impl Iterator<Item = OptionalSource<'_>> {
        let optional = self.sources.iter().filter(|(_, source)| source.optional);
        optional.map(|(name, source)| OptionalSource {
            name,
            description: source.description.as_deref(),
            fetched: self.fetched.contains(name),
        })
    }

    /// Returns whether a source of a name is there and optional.
    pub(super) fn is_optional(&self, source: &str) -> bool {
        self.sources.get(source).is_some_and(|s| s.optional)
    }

    /// Returns the dictionaries by their full names, `<plugin>/<name>`.
    pub(super) fn plugin_dictionaries(&self) -> impl Iterator<Item = (String, PluginDictionary)> {
        self.dictionaries.iter().map(|(name, file)| {
            let (dir, source, path) = match in_source(&self.sources, file) {
                Some((source, path)) => (source_dir(&self.dir, source), Some(source), path),
                None => (self.dir.clone(), None, file.as_str()),
            };
            let dictionary = PluginDictionary {
                path: dir.join(path),
                source: source.map(str::to_owned),
                is_optional: source.is_some_and(|source| self.is_optional(source)),
                plugin: self.dir.clone(),
            };
            (format!("{}/{name}", self.name), dictionary)
        })
    }

    /// Returns the folders of the sources by their names.
    pub(super) fn source_dirs(&self) -> BTreeMap<String, PathBuf> {
        let dir = self.dir.join(SOURCES_DIR);
        let names = self.sources.keys();
        names.map(|name| (name.clone(), dir.join(name))).collect()
    }
}

impl PluginFile {
    /// Reads the text of a `plugin.toml`.
    ///
    /// # Errors
    ///
    /// Returns a [`PluginError`] if the text does not parse, or has an invalid path or
    /// source.
    pub(super) fn from_toml(text: &str) -> Result<Self, PluginError> {
        let file: Self = toml::from_str(text)?;
        if let Some(path) = file.systems.values().find(|path| leaves(path)) {
            return Err(PluginError::Outside(path.clone()));
        }
        for name in file.dictionaries.values() {
            let path = in_source(&file.sources, name).map_or(name.as_str(), |(_, path)| path);
            if leaves(Path::new(path)) {
                return Err(PluginError::Outside(name.into()));
            }
        }
        for (name, source) in &file.sources {
            if !is_folder_name(name) || matches!(name.as_str(), "builtin" | "system" | "plugin") {
                return Err(PluginError::SourceName(name.clone()));
            }
            let is_hash = matches!(source.rev.len(), 40 | 64)
                && source.rev.bytes().all(|b| b.is_ascii_hexdigit());
            if !is_hash {
                return Err(PluginError::Rev(source.rev.clone()));
            }
        }
        for (name, action) in &file.actions {
            if action.runs() {
                return Err(PluginError::Run(name.clone()));
            }
            action.check().map_err(|source| PluginError::Keys {
                action: name.clone(),
                source,
            })?;
        }
        Ok(file)
    }
}

/// Returns the folder of a source, given that of the plugin.
pub(super) fn source_dir(plugin: &Path, source: &str) -> PathBuf {
    plugin.join(SOURCES_DIR).join(source)
}

/// Splits `<source>:<path>` into the name of one of the sources and the path in it, or returns
/// `None` if the name does not start with a source.
fn in_source<'a>(sources: &BTreeMap<String, Source>, file: &'a str) -> Option<(&'a str, &'a str)> {
    file.split_once(':')
        .filter(|(source, _)| sources.contains_key(*source))
}

/// Returns whether a name is safe as that of a folder on every platform.
fn is_folder_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['.', '-'])
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// Subcommand that installs or updates plugins, by running `git`, or uninstalls them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginCommand {
    /// Clones a plugin into the folder of plugins of the user and fetches its sources, given its
    /// URL.
    Install(String),
    /// Installs a plugin like [`Install`](Self::Install), in place of the one that is there, given
    /// its URL, or its name to clone it from where it came from.
    Reinstall(String),
    /// Pulls a plugin of the user, or else all, and fetches the sources, given its name.
    Update(Option<String>),
    /// Removes a plugin of the user with its folder, given its name.
    Uninstall(String),
    /// Fetches sources of a plugin.
    Fetch {
        /// Folder of the plugin, or the name of one of the user.
        plugin: PathBuf,
        /// Names of the sources, or none for those that are not optional or are there already.
        sources: Vec<String>,
    },
    /// Removes an optional source of a plugin.
    Unfetch {
        /// Folder of the plugin, or the name of one of the user.
        plugin: PathBuf,
        /// Name of the source.
        source: String,
    },
}

/// Returns whether a path relative to a folder leads out of it, without following links.
pub(super) fn leaves(path: &Path) -> bool {
    let mut depth = 0usize;
    for component in path.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => match depth.checked_sub(1) {
                Some(up) => depth = up,
                None => return true,
            },
            Component::RootDir | Component::Prefix(_) => return true,
        }
    }
    false
}

/// Reads the plugins in folders, sorted by name, and the errors of those that are not valid and of
/// folders that cannot be read.
///
/// The first folder with a plugin of a name takes precedence.
pub(super) fn read_plugins(dirs: &[PluginsDir]) -> (Vec<Arc<Plugin>>, Vec<ConfigError>) {
    let mut names = HashSet::new();
    let mut plugins = Vec::new();
    let mut errors = Vec::new();
    let mut entries = Vec::new();
    for dir in dirs {
        let read = fs::read_dir(dir.path()).and_then(Iterator::collect::<io::Result<Vec<_>>>);
        match read {
            Ok(read) => entries.extend(read),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(source) => errors.push(ConfigError::Read {
                path: dir.path().to_owned(),
                source,
            }),
        }
    }
    for entry in entries {
        let dir = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        // A hidden one may be half installed.
        if name.starts_with('.') || !dir.join(PLUGIN_FILE).is_file() || !names.insert(name.clone())
        {
            continue;
        }
        match Plugin::read(name, dir) {
            Ok(plugin) => plugins.push(Arc::new(plugin)),
            Err(e) => errors.push(e),
        }
    }
    plugins.sort_by(|a: &Arc<Plugin>, b| a.name.cmp(&b.name));
    (plugins, errors)
}
