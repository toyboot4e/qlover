//! What the frontends remember between runs without it being a setting: whether steno is enabled,
//! whether the user dismissed the welcome, and the name below their feedback.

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
    /// Whether the user dismissed the welcome.
    #[serde(default)]
    welcome_dismissed: bool,
    /// Name that the user last sent feedback by, or an empty one.
    #[serde(default)]
    feedback_name: String,
}

/// State of a frontend, with the file that keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppState {
    /// File that the state is saved to, which may not exist.
    path: PathBuf,
    /// Whether translations are typed.
    steno: bool,
    /// Whether the user dismissed the welcome.
    welcome_dismissed: bool,
    /// Name that the user last sent feedback by, or an empty one.
    feedback_name: String,
}

impl AppState {
    /// Reads the state from a file.
    ///
    /// Steno is enabled if the file is missing or not valid.
    pub fn load(path: &Path) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        let file = toml::from_str(&text).unwrap_or(StateFile {
            steno: true,
            welcome_dismissed: false,
            feedback_name: String::new(),
        });
        Self {
            path: path.to_owned(),
            steno: file.steno,
            welcome_dismissed: file.welcome_dismissed,
            feedback_name: file.feedback_name,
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
        self.save()
    }

    /// Returns whether the user dismissed the welcome.
    pub fn welcome_dismissed(&self) -> bool {
        self.welcome_dismissed
    }

    /// Saves that the user dismissed the welcome.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if the file cannot be written.
    pub fn dismiss_welcome(&mut self) -> io::Result<()> {
        self.welcome_dismissed = true;
        self.save()
    }

    /// Returns the name that the user last sent feedback by, or an empty one.
    pub fn feedback_name(&self) -> &str {
        &self.feedback_name
    }

    /// Saves the name that the user sends feedback by, if it changed.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if the file cannot be written. The next change tries again.
    pub fn set_feedback_name(&mut self, name: &str) -> io::Result<()> {
        if self.feedback_name == name {
            return Ok(());
        }
        name.clone_into(&mut self.feedback_name);
        self.save()
    }

    /// Saves the state to another file from now on.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if the file cannot be written. The next change tries again.
    pub fn move_to(&mut self, path: PathBuf) -> io::Result<()> {
        self.path = path;
        self.save()
    }

    /// Writes the file, creating its folder if missing.
    fn save(&self) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let Self {
            steno,
            welcome_dismissed,
            feedback_name,
            ..
        } = self;
        let name = toml::Value::from(feedback_name.as_str());
        let text = format!(
            "steno = {steno}\nwelcome_dismissed = {welcome_dismissed}\nfeedback_name = {name}\n"
        );
        fs::write(&self.path, text)
    }
}
