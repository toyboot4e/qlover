//! The list of the files of a release.

#[cfg(test)]
mod test;

use std::{collections::BTreeMap, fmt::Write};

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;
use thiserror::Error;

/// Error of a [`Manifest`] that cannot be used.
#[derive(Debug, Error)]
pub(crate) enum ManifestError {
    /// It is not signed by the key of Qlover.
    #[error("the release is not signed by Qlover: {0}")]
    Signature(#[from] minisign_verify::Error),
    /// It is not of the format of this version.
    #[error("the release cannot be read: {0}")]
    Format(#[from] serde_json::Error),
    /// A version is not one.
    #[error("the version cannot be read: {0}")]
    Version(semver::Error),
}

/// Version and files of a release, as `scripts/release.ts` writes them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Manifest {
    /// Version, without a `v`.
    pub(crate) version: Version,
    /// Files by their platforms, such as `linux-x86_64`.
    pub(crate) files: BTreeMap<String, ReleaseFile>,
}

/// File of a release for a platform.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct ReleaseFile {
    /// Name of the file.
    pub(crate) name: String,
    /// Size in bytes.
    pub(crate) size: u64,
    /// SHA-256 hash in lowercase hexadecimal digits.
    pub(crate) sha256: String,
}

impl Manifest {
    /// Reads a manifest that is signed by a key. The signature and the key are as `minisign` writes
    /// them.
    ///
    /// # Errors
    ///
    /// Returns a [`ManifestError`] if the signature does not match or the text is no manifest.
    pub(crate) fn verify(text: &str, signature: &str, key: &str) -> Result<Self, ManifestError> {
        let signature = Signature::decode(signature)?;
        PublicKey::decode(key)?.verify(text.as_bytes(), &signature, false)?;
        Ok(serde_json::from_str(text)?)
    }
}

/// Returns bytes as lowercase hexadecimal digits.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}
