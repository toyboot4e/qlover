use std::{
    fs,
    path::{Path, PathBuf},
};

use proptest::prelude::*;
use test_strategy::proptest;

use super::{InstallError, fetch_sources, git, install, plugin_name, update};
use crate::config::ConfigError;

/// Runs git in a folder and returns what it prints.
fn output(dir: &Path, args: &[&str]) -> String {
    let output = git(dir)
        .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.hooksPath="])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// Commits a file to a git repository, which it creates if missing, and returns the commit.
fn commit(dir: &Path, file: &str, text: &str) -> String {
    fs::create_dir_all(dir).unwrap();
    if !dir.join(".git").exists() {
        output(dir, &["init", "--quiet"]);
    }
    fs::write(dir.join(file), text).unwrap();
    output(dir, &["add", file]);
    output(dir, &["commit", "--quiet", "--message", "test"]);
    output(dir, &["rev-parse", "HEAD"])
}

/// Repositories of a plugin and its source, and a folder of plugins.
struct Repositories {
    /// Folder of them all.
    dir: tempfile::TempDir,
}

impl Repositories {
    /// Creates the repositories with a source file.
    fn new(text: &str) -> Self {
        let repositories = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        repositories.release(text);
        repositories
    }

    /// Commits a source file, and a plugin at that commit.
    fn release(&self, text: &str) {
        let rev = commit(&self.source(), "words.json", text);
        self.pin(&rev);
    }

    /// Commits a plugin with its source at a commit.
    fn pin(&self, rev: &str) {
        let source = self.source();
        let toml = format!("format = 1\n[sources.words]\ngit = {source:?}\nrev = {rev:?}\n");
        commit(&self.plugin(), "plugin.toml", &toml);
    }

    fn source(&self) -> PathBuf {
        self.dir.path().join("source")
    }

    fn plugin(&self) -> PathBuf {
        self.dir.path().join("steno")
    }

    fn plugins(&self) -> PathBuf {
        self.dir.path().join("plugins")
    }

    fn install(&self) -> Result<(), InstallError> {
        install(self.plugin().to_str().unwrap(), &self.plugins())
    }

    /// Returns the text of the source file of the installed plugin.
    fn installed(&self) -> String {
        fs::read_to_string(self.plugins().join("steno/sources/words/words.json")).unwrap()
    }
}

#[test]
fn an_installed_plugin_has_its_sources_and_updates_with_them() {
    let repositories = Repositories::new("old");
    repositories.install().unwrap();
    assert_eq!(repositories.installed(), "old");
    let installed = repositories.plugins().join("steno");
    assert_eq!(output(&installed, &["status", "--porcelain"]), "");

    repositories.release("new");
    fetch_sources(&installed).unwrap();
    assert_eq!(repositories.installed(), "old");
    update(None, &repositories.plugins()).unwrap();
    assert_eq!(repositories.installed(), "new");
    repositories.release("newer");
    update(Some("steno"), &repositories.plugins()).unwrap();
    assert_eq!(repositories.installed(), "newer");
    assert!(matches!(
        update(Some("none"), &repositories.plugins()),
        Err(InstallError::Unknown(name)) if name == "none"
    ));
}

#[test]
fn a_source_at_its_commit_is_not_fetched_again() {
    let repositories = Repositories::new("old");
    repositories.install().unwrap();
    fs::remove_dir_all(repositories.source()).unwrap();
    update(None, &repositories.plugins()).unwrap();
    assert_eq!(repositories.installed(), "old");
}

#[test]
fn a_failed_installation_leaves_nothing() {
    let repositories = Repositories::new("old");
    repositories.pin(&"0".repeat(40));
    assert!(matches!(
        repositories.install(),
        Err(InstallError::Git { command, .. }) if command == "fetch"
    ));
    commit(&repositories.plugin(), "plugin.toml", "format = 2\n");
    assert!(matches!(
        repositories.install(),
        Err(InstallError::Plugin(e)) if matches!(*e, ConfigError::Plugin { .. })
    ));
    assert_eq!(fs::read_dir(repositories.plugins()).unwrap().count(), 0);
}

#[test]
fn an_installation_replaces_nothing() {
    let repositories = Repositories::new("old");
    let taken = repositories.plugins().join("steno");
    fs::create_dir_all(&taken).unwrap();
    assert!(matches!(
        repositories.install(),
        Err(InstallError::Exists(path)) if path == taken
    ));
    assert_eq!(fs::read_dir(&taken).unwrap().count(), 0);

    // A package put it there, which qlover leaves alone.
    fs::remove_dir(&taken).unwrap();
    repositories.install().unwrap();
    fs::remove_dir_all(taken.join("sources/words/.git")).unwrap();
    assert!(matches!(
        fetch_sources(&taken),
        Err(InstallError::Exists(path)) if path == taken.join("sources/words")
    ));
    assert_eq!(repositories.installed(), "old");
}

#[proptest]
fn the_name_of_a_plugin_is_the_end_of_its_url(
    #[strategy(prop::sample::select(vec!["https://example.com/a/", "git@example.com:", "C:\\a\\", ""]))]
    start: &'static str,
    #[strategy("[a-z][a-z-]{0,5}")] name: String,
    #[strategy(prop::sample::select(vec!["", "/", ".git", ".git/"]))] end: &'static str,
) {
    let url = format!("{start}{name}{end}");
    prop_assert_eq!(plugin_name(&url), Some(name.as_str()));
}

#[test]
fn a_url_without_a_name_is_rejected() {
    for url in [
        "",
        "/",
        "https://example.com/..",
        "https://example.com/.git",
        "a/-b",
        "a b",
    ] {
        assert_eq!(plugin_name(url), None, "{url}");
    }
}
