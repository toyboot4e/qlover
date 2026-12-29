//! What the frontends remember between runs without it being a setting: whether steno is enabled.

#[cfg(test)]
mod test;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::Deserialize;

/// Contents of the file.
#[derive(Deserialize)]
struct StateFile {
    /// Whether translations are typed.
    steno: bool,
}

/// State of a frontend, with the file that keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppState {
    /// File that the state is saved to, which may not exist.
    path: PathBuf,
    /// Whether translations are typed.
    steno: bool,
}

impl AppState {
    /// Reads the state from a file. Steno is enabled if the file is missing or not valid.
    pub fn load(path: &Path) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        let file = toml::from_str::<StateFile>(&text);
        Self {
            path: path.to_owned(),
            steno: file.map_or(true, |file| file.steno),
        }
    }

    /// Returns whether translations are typed.
    pub fn steno(&self) -> bool {
        self.steno
    }

    /// Saves whether translations are typed, if it changed.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if the file cannot be written. The next change tries again.
    pub fn set_steno(&mut self, steno: bool) -> io::Result<()> {
        if self.steno == steno {
            return Ok(());
        }
        self.steno = steno;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.path, format!("steno = {steno}\n"))
    }
}
