//! Finds new releases of Qlover on GitHub, and puts them in the place of the program.
//!
//! A release has a [`Manifest`] with the hash of each of its files, signed by the key of
//! `release.pub`. So neither a broken download nor a file that someone else put there is installed.

mod curl;
mod manifest;
mod place;
#[cfg(test)]
mod test;

use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
};

use semver::Version;
use sha2::{Digest, Sha256};
use thiserror::Error;

pub(crate) use curl::DownloadError;
pub(crate) use manifest::{Manifest, ManifestError, ReleaseFile};
pub(crate) use place::{Place, PlaceError};

/// Page of the releases.
pub(crate) const RELEASES: &str = "https://github.com/toyboot4e/qlover/releases";

/// Public key that releases are signed by, as `minisign` writes it.
const PUBLIC_KEY: &str = include_str!("../../release.pub");

/// Environment variable with the URL that debug builds take for [`RELEASES`].
pub(crate) const FAKE_RELEASES: &str = "QLOVER_FAKE_RELEASES";

/// Environment variable with the file that debug builds take the public key from.
pub(crate) const FAKE_KEY: &str = "QLOVER_FAKE_RELEASE_KEY";

/// Name of the [`Manifest`] among the files of a release.
const MANIFEST: &str = "latest.json";

/// Longest manifest or signature in bytes.
const MAX_MANIFEST: u64 = 64 * 1024;

/// Error of [`Releases`].
#[derive(Debug, Error)]
pub(crate) enum UpdateError {
    /// A file cannot be downloaded.
    #[error("the release cannot be downloaded: {0}")]
    Download(#[from] DownloadError),
    /// The manifest is not one of Qlover.
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    /// The release has no file for this platform.
    #[error("Qlover {0} has no download for this platform")]
    NoFile(Version),
    /// The file is not the one that the manifest names.
    #[error("the download is broken")]
    Broken,
    /// The program cannot be replaced.
    #[error(transparent)]
    Place(#[from] PlaceError),
}

/// Place that releases are downloaded from.
#[derive(Debug, Clone)]
pub(crate) struct Releases {
    /// URL of the page of the releases.
    url: String,
    /// Public key that they are signed by.
    key: String,
}

/// Release that is newer than the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Release {
    /// Its version.
    pub(crate) version: Version,
    /// Page that tells what is new.
    pub(crate) page: String,
    /// File for this platform.
    file: ReleaseFile,
}

impl Releases {
    /// Returns the releases of Qlover, or those that [`FAKE_RELEASES`] names in debug builds.
    pub(crate) fn of_qlover() -> Self {
        if cfg!(debug_assertions)
            && let (Ok(url), Ok(key)) = (env::var(FAKE_RELEASES), env::var(FAKE_KEY))
        {
            return Self::new(&url, &std::fs::read_to_string(key).unwrap_or_default());
        }
        Self::new(RELEASES, PUBLIC_KEY)
    }

    /// Returns the releases of a URL, signed by a key.
    fn new(url: &str, key: &str) -> Self {
        Self {
            url: url.to_owned(),
            key: key.to_owned(),
        }
    }

    /// Returns the latest release if it is newer than a version.
    ///
    /// # Errors
    ///
    /// Returns an [`UpdateError`] if it cannot be read, is not signed or lacks this platform.
    pub(crate) fn newer_than(&self, version: &str) -> Result<Option<Release>, UpdateError> {
        let current = Version::parse(version).map_err(ManifestError::Version)?;
        let text = match self.read(MANIFEST) {
            // There is no release yet.
            Err(DownloadError::NotFound) => return Ok(None),
            text => text?,
        };
        let signature = self.read(&format!("{MANIFEST}.minisig"))?;
        let Manifest { version, mut files } = Manifest::verify(&text, &signature, &self.key)?;
        if version <= current {
            return Ok(None);
        }
        let Some(file) = files.remove(&platform()) else {
            return Err(UpdateError::NoFile(version));
        };
        Ok(Some(Release {
            page: format!("{}/tag/v{version}", self.url),
            version,
            file,
        }))
    }

    /// Downloads a release and puts it in the place of the program, which goes on until it ends.
    ///
    /// Passes on the part that is downloaded, from 0 to 1.
    ///
    /// # Errors
    ///
    /// Returns an [`UpdateError`] if that fails, which leaves the program as it was.
    pub(crate) fn install(
        &self,
        release: &Release,
        place: &Place,
        progress: &dyn Fn(f32),
    ) -> Result<(), UpdateError> {
        let Release { version, file, .. } = release;
        let staging = place.prepare()?;
        let archive = staging.path().join(&file.name);
        let url = format!("{}/download/v{version}/{}", self.url, file.name);
        let mut out = File::create(&archive).map_err(PlaceError::Io)?;
        if !curl::get(&url, |body| copy(body, file, &mut out, progress))? {
            return Err(UpdateError::Broken);
        }
        // Windows does not unpack a file that is open.
        drop(out);
        place.replace(staging, &archive)?;
        Ok(())
    }

    /// Reads a small text of the latest release.
    fn read(&self, name: &str) -> Result<String, DownloadError> {
        let url = format!("{}/latest/download/{name}", self.url);
        curl::get(&url, |body| {
            let mut text = String::new();
            body.take(MAX_MANIFEST).read_to_string(&mut text)?;
            Ok(text)
        })
    }
}

/// Copies a download, and returns whether it is the file that a manifest names.
fn copy(
    body: impl Read,
    file: &ReleaseFile,
    out: &mut impl Write,
    progress: &dyn Fn(f32),
) -> io::Result<bool> {
    // One more byte tells that it is too long.
    let mut body = body.take(file.size.saturating_add(1));
    let (mut hash, mut done) = (Sha256::new(), 0);
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let n = match body.read(&mut buffer) {
            Ok(0) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            n => n?,
        };
        hash.update(&buffer[..n]);
        out.write_all(&buffer[..n])?;
        done += n as u64;
        progress(done as f32 / file.size.max(1) as f32);
    }
    Ok(done == file.size && manifest::hex(&hash.finalize()) == file.sha256)
}

/// Returns the name that a [`Manifest`] has for this platform, such as `linux-x86_64`.
fn platform() -> String {
    if cfg!(target_os = "macos") {
        // One file runs on both processors.
        return "macos".to_owned();
    }
    format!("{}-{}", env::consts::OS, env::consts::ARCH)
}

/// Returns the program that runs, without the links that lead to it.
fn current_program() -> io::Result<PathBuf> {
    let program = env::current_exe()?;
    // On Windows, this would give a path that starts with `\\?\`.
    if cfg!(windows) {
        return Ok(program);
    }
    program.canonicalize()
}

/// Returns a program that the system comes with, which another one in the path may hide.
fn system_program(name: &str) -> PathBuf {
    match env::var_os("SystemRoot") {
        Some(system) if cfg!(windows) => Path::new(&system)
            .join("System32")
            .join(format!("{name}.exe")),
        _ if cfg!(target_os = "macos") => Path::new("/usr/bin").join(name),
        _ => name.into(),
    }
}

/// Keeps Windows from opening a console for a command.
fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        /// Flag of a process that opens no console, `CREATE_NO_WINDOW`.
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}
