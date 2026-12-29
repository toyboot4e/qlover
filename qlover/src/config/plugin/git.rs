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

use super::{PLUGIN_FILE, Plugin, PluginCommand, SOURCES_DIR, Source, is_folder_name};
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
    /// The plugin is not valid.
    #[error("not a plugin that qlover can read")]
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
            Self::Install(url) => install(url, &plugins()?),
            Self::Update(name) => update(name.as_deref(), &plugins()?),
            Self::Fetch(dir) => fetch_sources(dir),
        }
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

/// Creates a folder with its parents.
fn create_dir(path: &Path) -> Result<(), InstallError> {
    fs::create_dir_all(path).map_err(|source| InstallError::Write {
        path: path.to_owned(),
        source,
    })
}

/// Makes a folder with a function that fills it, so that it does not exist unless complete.
///
/// # Errors
///
/// Returns [`InstallError::Exists`] if the folder exists, or the error of the function.
fn make_dir(
    path: &Path,
    fill: impl FnOnce(&Path) -> Result<(), InstallError>,
) -> Result<(), InstallError> {
    if fs::symlink_metadata(path).is_ok() {
        return Err(InstallError::Exists(path.to_owned()));
    }
    let parent = path.parent().unwrap_or(Path::new(""));
    create_dir(parent)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let partial = parent.join(format!(".{name}.partial"));
    // One is left if qlover was stopped before.
    let _ = fs::remove_dir_all(&partial);
    create_dir(&partial)?;
    let filled = fill(&partial).and_then(|()| {
        fs::rename(&partial, path).map_err(|source| InstallError::Write {
            path: path.to_owned(),
            source,
        })
    });
    if filled.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    filled
}

/// Clones the plugin of a URL into a folder of plugins and fetches its sources.
fn install(url: &str, plugins: &Path) -> Result<(), InstallError> {
    let name = plugin_name(url).ok_or_else(|| InstallError::Url(url.to_owned()))?;
    let dir = plugins.join(name);
    make_dir(&dir, |partial| {
        run(partial, &["clone", "--quiet", "--", url, "."])?;
        fetch_sources(partial)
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

/// Pulls the git checkouts in a folder of plugins, or the one of a name, and fetches their sources.
fn update(name: Option<&str>, plugins: &Path) -> Result<(), InstallError> {
    let mut dirs = fs::read_dir(plugins)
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
        .collect::<Vec<_>>();
    if let (Some(name), true) = (name, dirs.is_empty()) {
        return Err(InstallError::Unknown(name.to_owned()));
    }
    dirs.sort_unstable();
    for dir in dirs {
        println!("updating {}", dir.display());
        if dir.join(".git").exists() {
            run(&dir, &["pull", "--quiet", "--ff-only"])?;
        }
        fetch_sources(&dir)?;
    }
    Ok(())
}

/// Fetches the sources of the plugin of a folder that are not at their commits.
fn fetch_sources(dir: &Path) -> Result<(), InstallError> {
    let plugin =
        Plugin::read(String::new(), dir.to_owned()).map_err(|e| InstallError::Plugin(e.into()))?;
    if plugin.sources.is_empty() {
        return Ok(());
    }
    let sources = dir.join(SOURCES_DIR);
    create_dir(&sources)?;
    // The plugin is a git repository itself, which is not to list them.
    let ignore = sources.join(".gitignore");
    fs::write(&ignore, "*\n").map_err(|source| InstallError::Write {
        path: ignore,
        source,
    })?;
    for (name, source) in &plugin.sources {
        let path = sources.join(name);
        if !path.join(".git").exists() {
            println!("fetching {name}");
            make_dir(&path, |partial| {
                run(partial, &["init", "--quiet"])?;
                check_out(partial, source)
            })?;
        } else if !is_at(&path, &source.rev)? {
            println!("fetching {name}");
            check_out(&path, source)?;
        }
    }
    Ok(())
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
    let Source { git: url, rev } = source;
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
