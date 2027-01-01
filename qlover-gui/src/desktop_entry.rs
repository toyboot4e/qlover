//! Desktop entry of the user, by which the desktops of Wayland find the icon of the window.
//!
//! A window of Wayland has no icon of its own but the ID of its application, which names the entry.
//! Packages bring one, but `cargo install` cannot.

#[cfg(test)]
mod test;

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use crate::{ICON, startup};

/// Path of the entry in a data folder, named after the ID of the application.
const ENTRY: &str = "applications/qlover.desktop";

/// Path of the icon in the data folder of the user.
const ICON_FILE: &str = "icons/hicolor/256x256/apps/qlover.png";

/// Line that tells the entries of this module from those of others.
const MARK: &str = "X-Qlover-Generated=true";

/// Adds an entry for this program to the data folder of the user, unless another one is installed.
///
/// # Errors
///
/// Returns an error if the folders of the user are unknown or cannot be written to.
pub(crate) fn add_for_user() -> io::Result<()> {
    let given = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = given
        .filter(|dir| dir.is_absolute())
        .or_else(|| Some(env::home_dir()?.join(".local/share")))
        .ok_or_else(|| io::Error::other("no home folder"))?;
    let dirs = env::var_os("XDG_DATA_DIRS").filter(|dirs| !dirs.is_empty());
    let dirs = dirs.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let dirs = env::split_paths(&dirs).collect::<Vec<_>>();
    add(&home, &dirs, &startup::stable_path(env::current_exe()?))
}

/// Adds an entry for a program to the data folder of the user, or removes it if another data folder
/// has one, which it would hide.
fn add(home: &Path, dirs: &[PathBuf], program: &Path) -> io::Result<()> {
    let path = home.join(ENTRY);
    let found = match fs::read_to_string(&path) {
        Ok(text) if !text.lines().any(|line| line == MARK) => return Ok(()),
        Ok(text) => Some(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let is_installed = |dir: &PathBuf| dir != home && dir.join(ENTRY).exists();
    let icon = home.join(ICON_FILE);
    if dirs.iter().any(is_installed) {
        if found.is_some() {
            fs::remove_file(path)?;
            fs::remove_file(icon)?;
        }
        return Ok(());
    }
    if fs::read(&icon).ok().as_deref() != Some(ICON) {
        write(&icon, ICON)?;
    }
    // Programs are looked up by the entry even if menus do not show it.
    let text = startup::desktop_entry(&[program.display().to_string()])
        + &format!("Icon={}\nNoDisplay=true\n{MARK}\n", escape(&icon));
    if found.as_ref() != Some(&text) {
        write(&path, text.as_bytes())?;
    }
    Ok(())
}

/// Writes a file with the folders that it is in.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or(path))?;
    fs::write(path, bytes)
}

/// Returns a path as a value of an entry.
fn escape(path: &Path) -> String {
    path.display().to_string().replace('\\', r"\\")
}
