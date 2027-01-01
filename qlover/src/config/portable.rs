//! The portable folder, which keeps everything of the user next to the program.
//!
//! If a folder [`PORTABLE_DIR`] is beside the program, or beside the application that holds it on
//! macOS, it takes the place of the folders of the user: it has `config.toml`, `plugins` and
//! `state.toml`.

#[cfg(test)]
mod test;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::Config;

/// Name of the folder next to the program.
pub const PORTABLE_DIR: &str = "qlover-data";

/// Environment variable with the folder that debug builds take for that of the program.
pub const FAKE_PROGRAM_DIR: &str = "QLOVER_FAKE_PROGRAM_DIR";

/// Name of the folder that is created for a moment to tell whether that of the program is writable.
const PROBE_DIR: &str = ".qlover-probe";

/// Returns the folder of the program.
pub(super) fn program_dir() -> Option<PathBuf> {
    if cfg!(debug_assertions)
        && let Some(dir) = std::env::var_os(FAKE_PROGRAM_DIR)
    {
        return Some(dir.into());
    }
    let mut program = std::env::current_exe().ok()?;
    // A package may link to the program from another folder. On Windows, this would give a path
    // that starts with `\\?\`, which git does not take.
    if !cfg!(windows) {
        program = fs::canonicalize(program).ok()?;
    }
    program.pop().then_some(program)
}

/// Returns the folder that the portable one is in, given that of the program.
fn base_of(program_dir: &Path) -> &Path {
    let app = program_dir
        .ends_with("Contents/MacOS")
        .then(|| program_dir.ancestors().nth(2))
        .flatten()
        .filter(|app| app.extension().is_some_and(|e| e == "app"));
    app.and_then(Path::parent).unwrap_or(program_dir)
}

/// Returns the portable folder, which may not exist.
fn place() -> Option<PathBuf> {
    program_dir().map(|dir| base_of(&dir).join(PORTABLE_DIR))
}

/// Returns the portable folder if it exists.
pub(super) fn dir() -> Option<PathBuf> {
    place().filter(|dir| dir.is_dir())
}

/// Returns the folders that the settings and plugins are kept in if qlover is portable or not,
/// which may not exist.
///
/// Those of the user are one on platforms that keep settings and data together.
pub fn folders(portable: bool) -> Vec<PathBuf> {
    if portable {
        return place().into_iter().collect();
    }
    let dirs = [super::user_config_dir(), super::user_data_dir()];
    let mut dirs = dirs.into_iter().flatten().collect::<Vec<_>>();
    dirs.dedup();
    dirs
}

/// Returns whether a configuration is that of the portable folder.
pub fn has(config: &Config) -> bool {
    dir().is_some_and(|dir| dir == config.dir())
}

/// Returns whether a folder can be created in another one.
fn is_writable(dir: &Path) -> bool {
    let probe = dir.join(PROBE_DIR);
    match fs::create_dir(&probe) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => false,
        _ => fs::remove_dir(&probe).is_ok(),
    }
}

/// Returns whether qlover is portable, or `None` if a new user cannot choose: the configuration is
/// at another place than the default one, or there is no writing next to the program.
pub fn choice(config: &Config) -> Option<bool> {
    if Config::default_path().as_deref() != Some(config.path()) {
        return None;
    }
    let place = place()?;
    let is_portable = place.is_dir();
    (is_portable || is_writable(place.parent()?)).then_some(is_portable)
}

/// Place to keep the settings and plugins that is not in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtherPlace {
    /// Whether qlover is portable there.
    pub portable: bool,
    /// Whether the user can switch to it.
    pub available: bool,
    /// What to know before switching, or why that is not possible.
    pub note: Option<&'static str>,
}

/// Returns the place that is not in use, given the [`choice`] of the user.
pub fn other_place(choice: Option<bool>, config: &Config) -> OtherPlace {
    let has_settings = config.path().exists();
    let (available, note) = match choice {
        Some(false) if has_settings => (true, Some("Starts with new settings, and keeps the old")),
        Some(true) if has_settings => (false, Some("Your settings are in the portable folder")),
        Some(_) => (true, None),
        None if Config::default_path().as_deref() != Some(config.path()) => {
            (false, Some("Qlover was started with another configuration"))
        }
        None => (false, Some("Qlover cannot write next to its program")),
    };
    OtherPlace {
        portable: !choice.unwrap_or_else(|| dir().is_some()),
        available,
        note,
    }
}

/// Creates the portable folder, or removes it, and returns the directory of the configuration from
/// then on.
///
/// # Errors
///
/// Returns an [`io::Error`] if the folder cannot be created or removed. One that holds more than
/// what qlover writes by itself is not removed.
pub fn switch(portable: bool) -> io::Result<PathBuf> {
    let place = place().ok_or(io::ErrorKind::NotFound)?;
    if portable {
        fs::create_dir_all(&place)?;
    } else {
        remove(&place)?;
    }
    Config::default_dir().ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Removes a portable folder without anything of the user, if it exists.
fn remove(dir: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?.collect::<io::Result<Vec<_>>>()?,
    };
    let (dirs, files) = entries
        .iter()
        .map(fs::DirEntry::path)
        .partition::<Vec<_>, _>(|path| path.is_dir() && !path.is_symlink());
    let is_own = |file: &PathBuf| {
        file.ends_with(super::STATE_FILE) || file.extension().is_some_and(|e| e == "sock")
    };
    let is_empty = |dir: &PathBuf| fs::read_dir(dir).is_ok_and(|mut dir| dir.next().is_none());
    if !files.iter().all(is_own) || !dirs.iter().all(is_empty) {
        return Err(io::ErrorKind::DirectoryNotEmpty.into());
    }
    for dir in dirs {
        fs::remove_dir(dir)?;
    }
    for file in files {
        fs::remove_file(file)?;
    }
    fs::remove_dir(dir)
}
