//! Installation of plugins and their sources with `git`.

#[cfg(test)]
mod test;

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

use thiserror::Error;

use super::{PLUGIN_FILE, Plugin, PluginCommand, SOURCES_DIR, Source, is_folder_name, source_dir};
use crate::config::{Config, ConfigError};

/// Error of a [`PluginCommand`].
#[derive(Debug, Error)]
pub enum InstallError {
    /// The platform has no data directory to install plugins into.
    #[error("no data directory on this platform")]
    NoDataDir,
    /// The end of a URL is not a name for a plugin.
    #[error("no name for a plugin at the end of {0:?}")]
    Url(String),
    /// The folder to install into is taken.
    #[error("{} exists already", .0.display())]
    Exists(PathBuf),
    /// No plugin of the user has the name.
    #[error("no plugin {0:?} is installed")]
    Unknown(String),
    /// The plugin has no source of the name.
    #[error("the plugin has no source {0:?}")]
    UnknownSource(String),
    /// The plugin needs a source that was to be removed.
    #[error("source {0:?} is not optional")]
    NeededSource(String),
    /// A link is where a plugin keeps its sources, and could lead out of it.
    #[error("{} is a link, which could lead out of the plugin", .0.display())]
    Link(PathBuf),
    /// The plugin of a name is not a clone, so that only the user knows its URL.
    #[error("{0:?} does not tell where it is from: reinstall it by its URL")]
    NoOrigin(String),
    /// The plugin is not valid.
    #[error("not a plugin that Qlover can read")]
    Plugin(#[source] Box<ConfigError>),
    /// `git` cannot run.
    #[error("cannot run git, which has to be installed")]
    NoGit(#[source] io::Error),
    /// `git` failed, after telling why.
    #[error("git {command} failed with {status}")]
    Git {
        /// Subcommand of git.
        command: String,
        /// How it ended.
        status: ExitStatus,
    },
    /// Sources of a plugin cannot be fetched, though the others are.
    #[error("cannot fetch {}", names.join(", "))]
    Sources {
        /// Names of the sources.
        names: Vec<String>,
        /// Error of the first one.
        #[source]
        source: Box<InstallError>,
    },
    /// A folder that is not needed anymore cannot be removed.
    #[error("cannot remove {}", path.display())]
    Remove {
        /// Folder.
        path: PathBuf,
        /// Error of the removal.
        #[source]
        source: io::Error,
    },
    /// A folder cannot be made or moved.
    #[error("cannot write {}", path.display())]
    Write {
        /// Folder.
        path: PathBuf,
        /// Error of the write.
        #[source]
        source: io::Error,
    },
}

impl PluginCommand {
    /// Runs the subcommand, printing what it does.
    ///
    /// # Errors
    ///
    /// Returns an [`InstallError`] if git fails, or if there is no valid plugin.
    pub fn run(&self) -> Result<(), InstallError> {
        let plugins = || Config::default_plugins_dir().ok_or(InstallError::NoDataDir);
        match self {
            Self::Install(url) => install(url, &plugins()?, false),
            Self::Reinstall(target) => reinstall(target, &plugins()?),
            Self::Update(name) => update(name.as_deref(), &plugins()?),
            Self::Uninstall(name) => uninstall(name, &plugins()?),
            Self::Fetch { plugin, sources } => {
                let dir = plugin_dir(plugin, Config::default_plugins_dir());
                if sources.is_empty() {
                    fetch_needed(&dir, &dir)
                } else {
                    fetch_sources(&dir, sources)
                }
            }
            Self::Unfetch { plugin, source } => {
                unfetch(&plugin_dir(plugin, Config::default_plugins_dir()), source)
            }
        }
    }

    /// Returns the name that the plugin of a URL installs under: its end, without `.git`.
    pub fn plugin_name(url: &str) -> Option<&str> {
        plugin_name(url)
    }

    /// Returns the folder that [`Install`](Self::Install) would put the plugin of a URL into, if
    /// something is there already.
    pub fn taken_dir(url: &str) -> Option<PathBuf> {
        let dir = Config::default_plugins_dir()?.join(plugin_name(url)?);
        fs::symlink_metadata(&dir).is_ok().then_some(dir)
    }
}

/// Returns a git command that runs in a folder.
fn git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    // A git hook sets these, and they win over the folder.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(name);
    }
    // The files stay as their author wrote them, also on Windows.
    command.arg("-C").arg(dir).args([
        "-c",
        "core.autocrlf=false",
        "-c",
        "advice.detachedHead=false",
    ]);
    command
}

/// Runs a git subcommand in a folder.
fn run<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<(), InstallError> {
    let status = git(dir).args(args).status().map_err(InstallError::NoGit)?;
    if status.success() {
        return Ok(());
    }
    let command = args.first().map(|a| a.as_ref().to_string_lossy().into());
    Err(InstallError::Git {
        command: command.unwrap_or_default(),
        status,
    })
}

/// Returns an error if a path is a link, which a plugin can have in its repository to have files
/// written or removed elsewhere.
///
/// # Errors
///
/// Returns [`InstallError::Link`] if it is one, even if its target does not exist.
fn refuse_link(path: &Path) -> Result<(), InstallError> {
    if path.is_symlink() {
        return Err(InstallError::Link(path.to_owned()));
    }
    Ok(())
}

/// Creates a folder with its parents.
fn create_dir(path: &Path) -> Result<(), InstallError> {
    fs::create_dir_all(path).map_err(|source| InstallError::Write {
        path: path.to_owned(),
        source,
    })
}

/// Removes a folder with what is in it, if it exists.
fn remove_dir(path: &Path) -> Result<(), InstallError> {
    match fs::remove_dir_all(path) {
        Err(source) if source.kind() != io::ErrorKind::NotFound => Err(InstallError::Remove {
            path: path.to_owned(),
            source,
        }),
        _ => Ok(()),
    }
}

/// Removes a folder, whose failure is only worth a warning.
fn clean_up(path: &Path) {
    if let Err(e) = remove_dir(path) {
        let cause = std::error::Error::source(&e).map(ToString::to_string);
        eprintln!("warning: {e}: {}", cause.unwrap_or_default());
    }
}

/// Moves a folder.
fn move_dir(from: &Path, to: &Path) -> Result<(), InstallError> {
    fs::rename(from, to).map_err(|source| InstallError::Write {
        path: to.to_owned(),
        source,
    })
}

/// Moves a folder to the place of another one, which goes back if that fails.
fn replace_dir(from: &Path, to: &Path, old: &Path) -> Result<(), InstallError> {
    remove_dir(old)?;
    move_dir(to, old)?;
    if let Err(e) = move_dir(from, to) {
        if move_dir(old, to).is_err() {
            eprintln!("warning: the earlier one is in {}", old.display());
        }
        return Err(e);
    }
    clean_up(old);
    Ok(())
}

/// Makes a folder with a function that fills it, so that it does not exist unless complete.
///
/// One that exists is replaced only then, if it may be.
///
/// # Errors
///
/// Returns [`InstallError::Exists`] if the folder exists and may not be replaced, or the error of
/// the function.
fn make_dir(
    path: &Path,
    replace: bool,
    fill: impl FnOnce(&Path) -> Result<(), InstallError>,
) -> Result<(), InstallError> {
    let exists = fs::symlink_metadata(path).is_ok();
    if exists && !replace {
        return Err(InstallError::Exists(path.to_owned()));
    }
    let parent = path.parent().unwrap_or(Path::new(""));
    create_dir(parent)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let partial = parent.join(format!(".{name}.partial"));
    // One is left if qlover was stopped before.
    remove_dir(&partial)?;
    create_dir(&partial)?;
    let filled = fill(&partial).and_then(|()| {
        if exists {
            replace_dir(&partial, path, &parent.join(format!(".{name}.old")))
        } else {
            move_dir(&partial, path)
        }
    });
    if filled.is_err() {
        clean_up(&partial);
    }
    filled
}

/// Clones the plugin of a URL into a folder of plugins and fetches its sources, in place of the one
/// there if it may be replaced.
fn install(url: &str, plugins: &Path, replace: bool) -> Result<(), InstallError> {
    let name = plugin_name(url).ok_or_else(|| InstallError::Url(url.to_owned()))?;
    install_as(name, url, plugins, replace)
}

/// Installs the plugin of a URL, or the one of a name again, in place of the one there.
fn reinstall(target: &str, plugins: &Path) -> Result<(), InstallError> {
    if !is_folder_name(target) {
        return install(target, plugins, true);
    }
    let url = origin(target, &plugins.join(target))?;
    install_as(target, &url, plugins, true)
}

/// Removes the plugin of a name, or only the link if it is one to a folder elsewhere.
///
/// # Errors
///
/// Returns [`InstallError::Unknown`] if the folder of plugins has none of that name, or the error
/// of the removal.
fn uninstall(name: &str, plugins: &Path) -> Result<(), InstallError> {
    let dir = plugin_dirs(Some(name), plugins).pop();
    let dir = dir.ok_or_else(|| InstallError::Unknown(name.to_owned()))?;
    // Nothing finds a hidden folder, so that a part of the plugin is never left in use.
    let old = plugins.join(format!(".{name}.old"));
    remove_dir(&old)?;
    move_dir(&dir, &old)?;
    remove_dir(&old)?;
    println!("uninstalled {name} from {}", dir.display());
    Ok(())
}

/// Returns the folder of a plugin, given that or the name of one in the folder of plugins.
fn plugin_dir(plugin: &Path, plugins: Option<PathBuf>) -> PathBuf {
    let is_name = plugin.to_str().is_some_and(is_folder_name);
    if is_name
        && !plugin.join(PLUGIN_FILE).is_file()
        && let Some(plugins) = plugins
    {
        return plugins.join(plugin);
    }
    plugin.to_owned()
}

/// Removes an optional source of the plugin of a folder, if it is there.
///
/// # Errors
///
/// Returns [`InstallError::UnknownSource`] or [`InstallError::NeededSource`] if the plugin has no
/// such optional source, [`InstallError::Link`] if its folder of sources is a link, or the error of
/// the removal.
fn unfetch(dir: &Path, source: &str) -> Result<(), InstallError> {
    let plugin = read_plugin(dir)?;
    if !plugin.sources.contains_key(source) {
        return Err(InstallError::UnknownSource(source.to_owned()));
    }
    if !plugin.is_optional(source) {
        return Err(InstallError::NeededSource(source.to_owned()));
    }
    refuse_link(&dir.join(SOURCES_DIR))?;
    let path = source_dir(dir, source);
    if fs::symlink_metadata(&path).is_err() {
        return Ok(());
    }
    // A part of it would count as fetched.
    let old = path.with_file_name(format!(".{source}.old"));
    remove_dir(&old)?;
    move_dir(&path, &old)?;
    remove_dir(&old)?;
    println!("removed {source}");
    Ok(())
}

/// Returns the URL that the plugin of a name was cloned from, given its folder.
fn origin(name: &str, dir: &Path) -> Result<String, InstallError> {
    if !dir.is_dir() {
        return Err(InstallError::Unknown(name.to_owned()));
    }
    let no_origin = || InstallError::NoOrigin(name.to_owned());
    // Git would look for a repository in the folders above.
    if !dir.join(".git").exists() {
        return Err(no_origin());
    }
    let output = git(dir)
        .args(["config", "--get", "remote.origin.url"])
        .output()
        .map_err(InstallError::NoGit)?;
    let url = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if url.is_empty() {
        return Err(no_origin());
    }
    Ok(url)
}

/// Installs the plugin of a URL like [`install`], under a name.
///
/// Sources that cannot be fetched are only worth a warning, as other systems may not need them,
/// but do not replace a plugin that may have them. A plugin that is replaced keeps its choice of
/// optional sources.
fn install_as(name: &str, url: &str, plugins: &Path, replace: bool) -> Result<(), InstallError> {
    let dir = plugins.join(name);
    let exists = fs::symlink_metadata(&dir).is_ok();
    make_dir(&dir, replace, |partial| {
        run(partial, &["clone", "--quiet", "--", url, "."])?;
        match fetch_needed(partial, &dir) {
            Err(e @ InstallError::Sources { .. }) if !exists => {
                eprintln!(
                    "warning: {e}: what needs them does not work until `qlover plugin fetch \"{}\"` does",
                    dir.display()
                );
                Ok(())
            }
            fetched => fetched,
        }
    })?;
    println!("installed {name} into {}", dir.display());
    Ok(())
}

/// Returns the name of the plugin of a URL: its end, without `.git`.
fn plugin_name(url: &str) -> Option<&str> {
    let url = url.trim_end_matches(['/', '\\']);
    let url = url.strip_suffix(".git").unwrap_or(url);
    let name = url.rsplit(['/', '\\', ':']).next()?;
    is_folder_name(name).then_some(name)
}

/// Returns the folders of the plugins in a folder, or of the one of a name.
fn plugin_dirs(name: Option<&str>, plugins: &Path) -> Vec<PathBuf> {
    fs::read_dir(plugins)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            let file_name = entry.file_name();
            let is_named = name.is_none_or(|name| file_name == name);
            is_named && !file_name.to_string_lossy().starts_with('.')
        })
        .map(|entry| entry.path())
        .filter(|dir| dir.join(PLUGIN_FILE).is_file())
        .collect()
}

/// Pulls the git checkouts in a folder of plugins, or the one of a name, and fetches their sources.
///
/// One that fails does not keep the others from it.
///
/// # Errors
///
/// Returns the first error, once all are done.
fn update(name: Option<&str>, plugins: &Path) -> Result<(), InstallError> {
    let mut dirs = plugin_dirs(name, plugins);
    if let (Some(name), true) = (name, dirs.is_empty()) {
        return Err(InstallError::Unknown(name.to_owned()));
    }
    dirs.sort_unstable();
    let mut updated = Ok(());
    for dir in dirs {
        println!("updating {}", dir.display());
        if let Err(e) = update_dir(&dir) {
            eprintln!("{} is not updated", dir.display());
            updated = updated.and(Err(e));
        }
    }
    updated
}

/// Pulls the plugin of a folder if it is a git checkout, and fetches its sources.
fn update_dir(dir: &Path) -> Result<(), InstallError> {
    if dir.join(".git").exists() {
        run(dir, &["pull", "--quiet", "--ff-only"])?;
    }
    fetch_needed(dir, dir)
}

/// Reads the plugin of a folder.
fn read_plugin(dir: &Path) -> Result<Plugin, InstallError> {
    Plugin::read(String::new(), dir.to_owned()).map_err(|e| InstallError::Plugin(e.into()))
}

/// Fetches the sources of the plugin of a folder like [`fetch_sources`], but the optional ones only
/// if an earlier folder of the same plugin, which can be the same one, has them.
fn fetch_needed(dir: &Path, earlier: &Path) -> Result<(), InstallError> {
    let plugin = read_plugin(dir)?;
    let needed = plugin
        .sources
        .iter()
        .filter(|(name, source)| !source.optional || source_dir(earlier, name).is_dir());
    let needed = needed.map(|(name, _)| name.clone()).collect::<Vec<_>>();
    fetch_sources(dir, &needed)
}

/// Fetches sources of the plugin of a folder, by their names, that are not at their commits.
///
/// One that fails does not keep the others from it.
///
/// # Errors
///
/// Returns [`InstallError::UnknownSource`] if the plugin lacks one, [`InstallError::Link`] if it
/// has a link where they go, or [`InstallError::Sources`] with those that failed, once all are
/// done.
fn fetch_sources(dir: &Path, names: &[String]) -> Result<(), InstallError> {
    let plugin = read_plugin(dir)?;
    let find = |name: &String| {
        let source = plugin.sources.get_key_value(name);
        source.ok_or_else(|| InstallError::UnknownSource(name.clone()))
    };
    let wanted = names.iter().map(find).collect::<Result<Vec<_>, _>>()?;
    if wanted.is_empty() {
        return Ok(());
    }
    let sources = dir.join(SOURCES_DIR);
    let ignore = sources.join(".gitignore");
    refuse_link(&sources)?;
    refuse_link(&ignore)?;
    for (name, _) in &wanted {
        refuse_link(&sources.join(name))?;
    }
    create_dir(&sources)?;
    // The plugin is a git repository itself, which is not to list them.
    fs::write(&ignore, "*\n").map_err(|source| InstallError::Write {
        path: ignore,
        source,
    })?;
    let mut failed = Vec::new();
    let mut first = None;
    for (name, source) in wanted {
        if let Err(e) = fetch_source(name, source, &sources) {
            failed.push(name.clone());
            first.get_or_insert(e);
        }
    }
    first.map_or(Ok(()), |e| {
        Err(InstallError::Sources {
            names: failed,
            source: Box::new(e),
        })
    })
}

/// Fetches a source into its folder in that of the sources, unless it is at its commit.
fn fetch_source(name: &str, source: &Source, sources: &Path) -> Result<(), InstallError> {
    let path = sources.join(name);
    if !path.join(".git").exists() {
        println!("fetching {name}");
        make_dir(&path, false, |partial| {
            run(partial, &["init", "--quiet"])?;
            check_out(partial, source)
        })
    } else if !is_at(&path, &source.rev)? {
        println!("fetching {name}");
        check_out(&path, source)
    } else {
        Ok(())
    }
}

impl Plugin {
    /// Returns the short hash of the commit that the plugin is at, if it is a git checkout.
    pub fn commit(&self) -> Option<String> {
        // Git would look for a repository in the folders above.
        if !self.dir.join(".git").exists() {
            return None;
        }
        let args = ["rev-parse", "--quiet", "--verify", "--short", "HEAD"];
        let output = git(&self.dir).args(args).output().ok()?;
        let commit = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!commit.is_empty()).then_some(commit)
    }
}

/// Returns whether a git repository is at a commit.
fn is_at(dir: &Path, rev: &str) -> Result<bool, InstallError> {
    let output = git(dir)
        .args(["rev-parse", "--quiet", "--verify", "HEAD"])
        .output()
        .map_err(InstallError::NoGit)?;
    Ok(output
        .stdout
        .trim_ascii()
        .eq_ignore_ascii_case(rev.as_bytes()))
}

/// Checks out the commit of a source in a git repository.
fn check_out(dir: &Path, source: &Source) -> Result<(), InstallError> {
    let Source { git: url, rev, .. } = source;
    let shallow = git(dir)
        .args(["fetch", "--quiet", "--depth=1", "--", url, rev])
        .output()
        .map_err(InstallError::NoGit)?;
    // Not every server can send a single commit.
    if !shallow.status.success() {
        run(dir, &["fetch", "--quiet", "--", url, rev])?;
    }
    run(dir, &["checkout", "--quiet", "--detach", rev])
}
