//! Where the program is, and how a new one takes its place.

#[cfg(test)]
mod test;

use std::{
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use thiserror::Error;

use crate::{current_program, hide_console, system_program};

/// Name of the folder beside the program that the new one is unpacked in.
const STAGING: &str = ".qlover-update";

/// Ending of the old program while the new one takes its place.
const OLD: &str = ".old";

/// Folder in which macOS runs a downloaded application that was not moved yet.
const TRANSLOCATED: &str = "/AppTranslocation/";

/// Error of a program that cannot be replaced.
#[derive(Debug, Error)]
pub enum PlaceError {
    /// The user may not write to the folder of the program.
    #[error("Qlover cannot write to its folder {}", .0.display())]
    ReadOnly(PathBuf),
    /// macOS runs a copy of the application, as it is still where it was downloaded to.
    #[error("move Qlover to the Applications folder and open it there first")]
    Translocated,
    /// The program is not in the application that it was released in.
    #[error("Qlover does not run from Qlover.app")]
    NoApp,
    /// The archive cannot be unpacked.
    #[error("the download cannot be unpacked: {0}")]
    Unpack(String),
    /// The files cannot be written.
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Program that a release takes the place of: an application on macOS, or else a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Path of the program or the application.
    path: PathBuf,
    /// Path in the archive of a release that takes its place.
    unpacked: PathBuf,
}

/// Folder beside the program, which goes away with this.
#[derive(Debug)]
pub(crate) struct Staging(PathBuf);

impl Staging {
    /// Returns the path of the folder.
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // The next update tries again.
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Place {
    /// Returns the place of the program that runs. Once it is replaced, this may not find it.
    ///
    /// # Errors
    ///
    /// Returns a [`PlaceError`] if the program was not released in this form.
    pub fn of_program() -> Result<Self, PlaceError> {
        let program = current_program()?;
        if !cfg!(target_os = "macos") {
            return Ok(Self::of_file(program));
        }
        Self::of_app(&program)
    }

    /// Returns a place for what archives of the tests have.
    #[cfg(test)]
    pub(crate) fn of_test(path: PathBuf) -> Self {
        Self {
            path,
            unpacked: "qlover".into(),
        }
    }

    /// Returns the place of a program that is a file.
    fn of_file(path: PathBuf) -> Self {
        let unpacked = if cfg!(windows) {
            "qlover.exe"
        } else {
            "qlover/qlover"
        };
        Self {
            path,
            unpacked: unpacked.into(),
        }
    }

    /// Returns the place of the application that a program is in.
    fn of_app(program: &Path) -> Result<Self, PlaceError> {
        if program.to_string_lossy().contains(TRANSLOCATED) {
            return Err(PlaceError::Translocated);
        }
        let app = program
            .parent()
            .filter(|dir| dir.ends_with("Contents/MacOS"))
            .and_then(|dir| dir.ancestors().nth(2))
            .filter(|app| app.extension() == Some(OsStr::new("app")))
            .ok_or(PlaceError::NoApp)?;
        Ok(Self {
            path: app.to_owned(),
            unpacked: "Qlover.app".into(),
        })
    }

    /// Returns the folder that the program is in.
    fn dir(&self) -> &Path {
        self.path.parent().unwrap_or(&self.path)
    }

    /// Returns where the old program is while the new one takes its place.
    fn old(&self) -> PathBuf {
        let mut old = OsString::from(&self.path);
        old.push(OLD);
        old.into()
    }

    /// Removes what the last update left, as Windows keeps the file of a program that runs.
    pub fn clean(&self) {
        let _ = remove(&self.old());
    }

    /// Creates an empty folder beside the program, on the same disk.
    pub(crate) fn prepare(&self) -> Result<Staging, PlaceError> {
        let staging = self.dir().join(STAGING);
        let created = remove(&staging).and_then(|()| fs::create_dir(&staging));
        match created {
            Ok(()) => Ok(Staging(staging)),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                Err(PlaceError::ReadOnly(self.dir().to_owned()))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Unpacks an archive and puts what is in it in the place of the program.
    pub(crate) fn replace(&self, staging: Staging, archive: &Path) -> Result<(), PlaceError> {
        let unpacked = staging.path().join("new");
        fs::create_dir(&unpacked)?;
        unpack(archive, &unpacked)?;
        let new = unpacked.join(&self.unpacked);
        if !new.exists() {
            let name = self.unpacked.display();
            return Err(PlaceError::Unpack(format!("it has no {name}")));
        }
        self.swap(&new)?;
        Ok(())
    }

    /// Moves a new program to the place of the old one, which stays there if that fails.
    fn swap(&self, new: &Path) -> io::Result<()> {
        if !cfg!(windows) && self.path.is_file() {
            return fs::rename(new, &self.path);
        }
        // Neither a folder nor a program that runs on Windows can be replaced in one step, but both
        // can be moved.
        let old = self.old();
        remove(&old)?;
        fs::rename(&self.path, &old)?;
        if let Err(e) = fs::rename(new, &self.path) {
            fs::rename(&old, &self.path)?;
            return Err(e);
        }
        self.clean();
        Ok(())
    }

    /// Starts the program that is there now, with arguments and an environment variable.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] if it does not start.
    pub fn start(&self, args: &[OsString], variable: &str) -> io::Result<()> {
        let mut command = if cfg!(target_os = "macos") {
            // The system asks for the permissions of what it opened itself.
            let mut open = Command::new("/usr/bin/open");
            open.args(["-n", "--env", &format!("{variable}=1")]);
            open.arg(&self.path);
            if !args.is_empty() {
                open.arg("--args").args(args);
            }
            open
        } else {
            let mut program = Command::new(&self.path);
            program.env(variable, "1").args(args);
            program
        };
        command.stdin(Stdio::null());
        hide_console(&mut command);
        command.spawn().map(drop)
    }
}

/// Removes a file or a folder, if it exists.
fn remove(path: &Path) -> io::Result<()> {
    let removed = match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    match removed {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

/// Unpacks an archive into a folder by the `tar` of the system. That of macOS and Windows reads zip
/// files too, but not that of Git.
fn unpack(archive: &Path, dir: &Path) -> Result<(), PlaceError> {
    let mut command = Command::new(system_program("tar"));
    command.arg("-xf").arg(archive).arg("-C").arg(dir);
    hide_console(&mut command);
    let output = command.stdin(Stdio::null()).output()?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    Err(PlaceError::Unpack(error.trim().to_owned()))
}
