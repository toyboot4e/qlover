use std::{
    fs,
    path::{Path, PathBuf},
};

use proptest::prelude::*;
use test_strategy::proptest;

use super::{
    InstallError, fetch_needed, fetch_sources, git, install, plugin_dir, plugin_name, reinstall,
    unfetch, uninstall, update,
};
use crate::config::{ConfigError, plugin::Plugin};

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
        let toml = format!("[sources.words]\ngit = {source:?}\nrev = {rev:?}\n");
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
        install(self.plugin().to_str().unwrap(), &self.plugins(), false)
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
    let plugin = Plugin::read("steno".to_owned(), installed.clone()).unwrap();
    let head = output(&installed, &["rev-parse", "HEAD"]);
    assert!(head.starts_with(&plugin.commit().unwrap()));

    repositories.release("new");
    fetch_needed(&installed, &installed).unwrap();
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
    commit(&repositories.plugin(), "plugin.toml", "broken = 1\n");
    assert!(matches!(
        repositories.install(),
        Err(InstallError::Plugin(e)) if matches!(*e, ConfigError::Plugin { .. })
    ));
    assert_eq!(fs::read_dir(repositories.plugins()).unwrap().count(), 0);
}

/// Checks that a plugin installs with the sources that can be fetched, and gets the others once
/// they can be.
#[test]
fn a_source_that_cannot_be_fetched_leaves_the_others() {
    let repositories = Repositories::new("old");
    let rev = output(&repositories.source(), &["rev-parse", "HEAD"]);
    let source = repositories.source();
    let gone = repositories.dir.path().join("gone");
    let toml = format!(
        "[sources.a]\ngit = {gone:?}\nrev = {rev:?}\n\
         [sources.words]\ngit = {source:?}\nrev = {rev:?}\n"
    );
    commit(&repositories.plugin(), "plugin.toml", &toml);
    repositories.install().unwrap();
    assert_eq!(repositories.installed(), "old");
    let installed = repositories.plugins().join("steno");
    assert!(!installed.join("sources/a").exists());
    for result in [
        fetch_needed(&installed, &installed),
        update(None, &repositories.plugins()),
    ] {
        assert!(matches!(
            result,
            Err(InstallError::Sources { names, .. }) if names == ["a"]
        ));
    }

    fs::rename(&source, &gone).unwrap();
    fetch_needed(&installed, &installed).unwrap();
    assert!(installed.join("sources/a/words.json").exists());
}

/// Checks that an optional source comes only when asked for, then follows the plugin through
/// updates and reinstallations, until it is removed.
#[test]
fn an_optional_source_is_fetched_once_asked_for() {
    let repositories = Repositories::new("old");
    let release = |text| {
        let rev = commit(&repositories.source(), "words.json", text);
        let source = repositories.source();
        let toml = format!(
            "[sources.needed]\ngit = {source:?}\nrev = {rev:?}\n\
             [sources.words]\ngit = {source:?}\nrev = {rev:?}\noptional = true\n"
        );
        commit(&repositories.plugin(), "plugin.toml", &toml);
    };
    release("first");
    repositories.install().unwrap();
    let plugins = repositories.plugins();
    let installed = plugins.join("steno");
    let words = installed.join("sources/words");
    assert!(installed.join("sources/needed").exists());
    update(None, &plugins).unwrap();
    reinstall("steno", &plugins).unwrap();
    fetch_needed(&installed, &installed).unwrap();
    assert!(!words.exists());

    let names = ["words".to_owned()];
    fetch_sources(&installed, &names).unwrap();
    assert_eq!(repositories.installed(), "first");
    release("second");
    update(None, &plugins).unwrap();
    assert_eq!(repositories.installed(), "second");
    release("third");
    reinstall("steno", &plugins).unwrap();
    assert_eq!(repositories.installed(), "third");

    for _ in 0..2 {
        unfetch(&installed, "words").unwrap();
        assert!(!words.exists());
    }
    assert!(matches!(
        unfetch(&installed, "needed"),
        Err(InstallError::NeededSource(name)) if name == "needed"
    ));
    for result in [
        unfetch(&installed, "none"),
        fetch_sources(&installed, &["none".to_owned()]),
    ] {
        assert!(matches!(result, Err(InstallError::UnknownSource(name)) if name == "none"));
    }
    update(None, &plugins).unwrap();
    assert!(!words.exists());
}

/// Checks that a plugin is found by its name in the folder of plugins, and by its folder elsewhere.
#[test]
fn a_plugin_to_fetch_for_is_a_name_or_a_folder() {
    let plugins = Path::new("plugins");
    let find = |plugin: &str| plugin_dir(Path::new(plugin), Some(plugins.to_owned()));
    assert_eq!(find("steno"), plugins.join("steno"));
    for folder in [".", "./steno", "work/steno", "/work/steno"] {
        assert_eq!(find(folder), Path::new(folder));
    }
    assert_eq!(plugin_dir(Path::new("steno"), None), Path::new("steno"));
}

/// Checks that a plugin is replaced as a whole, but stays if the new one cannot be had, and that
/// leftovers of a run that was stopped do no harm.
#[test]
fn a_reinstallation_replaces_the_plugin_once_complete() {
    let repositories = Repositories::new("old");
    let url = repositories.plugin();
    let reinstall = || install(url.to_str().unwrap(), &repositories.plugins(), true);
    reinstall().unwrap();
    let mine = repositories.plugins().join("steno/mine");
    fs::write(&mine, "").unwrap();

    repositories.pin(&"0".repeat(40));
    assert!(reinstall().is_err());
    assert_eq!(repositories.installed(), "old");
    assert!(mine.exists());

    for leftover in [".steno.partial", ".steno.old"] {
        fs::create_dir(repositories.plugins().join(leftover)).unwrap();
        fs::write(repositories.plugins().join(leftover).join("file"), "").unwrap();
    }
    repositories.release("new");
    reinstall().unwrap();
    assert_eq!(repositories.installed(), "new");
    assert!(!mine.exists());
    assert_eq!(fs::read_dir(repositories.plugins()).unwrap().count(), 1);
}

/// Checks that a plugin is installed again by its name, also if its folder was renamed, but not one
/// that is no clone.
#[test]
fn a_plugin_reinstalls_by_its_name() {
    let repositories = Repositories::new("old");
    repositories.install().unwrap();
    let plugins = repositories.plugins();
    fs::rename(plugins.join("steno"), plugins.join("mine")).unwrap();
    fs::write(plugins.join("mine/plugin.toml"), "broken").unwrap();
    repositories.release("new");
    reinstall("mine", &plugins).unwrap();
    let words = plugins.join("mine/sources/words/words.json");
    assert_eq!(fs::read_to_string(words).unwrap(), "new");
    assert!(!plugins.join("steno").exists());

    assert!(matches!(
        reinstall("none", &plugins),
        Err(InstallError::Unknown(name)) if name == "none"
    ));
    output(&plugins, &["init", "--quiet"]);
    output(&plugins, &["config", "remote.origin.url", "elsewhere"]);
    fs::create_dir(plugins.join("copy")).unwrap();
    assert!(matches!(
        reinstall("copy", &plugins),
        Err(InstallError::NoOrigin(name)) if name == "copy"
    ));
    output(&plugins.join("copy"), &["init", "--quiet"]);
    assert!(matches!(
        reinstall("copy", &plugins),
        Err(InstallError::NoOrigin(name)) if name == "copy"
    ));
}

/// Checks that only the plugin of the name is removed, valid or not, and that no name leads out of
/// the folder of plugins.
#[proptest(cases = 32)]
fn an_uninstallation_removes_the_plugin_alone(is_valid: bool, is_left_over: bool) {
    let dir = tempfile::tempdir().unwrap();
    let plugins = dir.path().join("plugins");
    for folder in [
        "plugins/mine",
        "plugins/other",
        "outside",
        "plugins/.hidden",
    ] {
        let folder = dir.path().join(folder);
        fs::create_dir_all(folder.join("sources")).unwrap();
        let toml = if is_valid { "" } else { "broken" };
        fs::write(folder.join("plugin.toml"), toml).unwrap();
    }
    fs::create_dir(plugins.join("folder")).unwrap();
    if is_left_over {
        fs::create_dir_all(plugins.join(".mine.old/file")).unwrap();
    }
    for name in [
        "",
        ".",
        "..",
        "../outside",
        "other/",
        ".hidden",
        "folder",
        "none",
    ] {
        let result = uninstall(name, &plugins);
        prop_assert!(matches!(result, Err(InstallError::Unknown(n)) if n == name));
    }
    uninstall("mine", &plugins).unwrap();
    let names = fs::read_dir(&plugins).unwrap();
    let mut names = names.map(|e| e.unwrap().file_name()).collect::<Vec<_>>();
    names.sort_unstable();
    prop_assert_eq!(names, [".hidden", "folder", "other"]);
    prop_assert!(dir.path().join("outside/sources").exists());
}

/// Checks that a link to a plugin elsewhere is removed, and not what it leads to.
#[cfg(unix)]
#[test]
fn an_uninstallation_leaves_the_target_of_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let (plugins, checkout) = (dir.path().join("plugins"), dir.path().join("checkout"));
    fs::create_dir_all(&plugins).unwrap();
    fs::create_dir_all(&checkout).unwrap();
    fs::write(checkout.join("plugin.toml"), "").unwrap();
    std::os::unix::fs::symlink(&checkout, plugins.join("mine")).unwrap();
    uninstall("mine", &plugins).unwrap();
    assert_eq!(fs::read_dir(&plugins).unwrap().count(), 0);
    assert!(checkout.join("plugin.toml").exists());
}

/// Commits a link to the repository of a plugin.
#[cfg(unix)]
fn commit_link(plugin: &Path, link: &str, target: &Path) {
    let path = plugin.join(link);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, path).unwrap();
    output(plugin, &["add", "--force", link]);
    output(plugin, &["commit", "--quiet", "--message", "test"]);
}

#[cfg(unix)]
#[test]
fn a_plugin_with_a_link_for_its_sources_writes_nothing_elsewhere() {
    for link in ["sources", "sources/.gitignore", "sources/words"] {
        for is_update in [false, true] {
            let repositories = Repositories::new("old");
            let outside = repositories.dir.path().join("outside");
            if link == "sources/.gitignore" {
                fs::write(&outside, "mine").unwrap();
            } else {
                commit(&outside, "mine", "mine");
            }
            if is_update {
                // Without a source yet, as git does not replace a folder with files by a link.
                commit(&repositories.plugin(), "plugin.toml", "");
                repositories.install().unwrap();
                repositories.release("new");
            }
            commit_link(&repositories.plugin(), link, &outside);
            let result = if is_update {
                update(None, &repositories.plugins())
            } else {
                repositories.install()
            };
            assert!(
                matches!(&result, Err(InstallError::Link(path)) if path.ends_with(link)),
                "{link}: {result:?}"
            );
            if outside.is_dir() {
                let mut names = fs::read_dir(&outside)
                    .unwrap()
                    .map(|entry| entry.unwrap().file_name())
                    .collect::<Vec<_>>();
                names.sort_unstable();
                assert_eq!(names, [".git", "mine"]);
                assert_eq!(fs::read_to_string(outside.join("mine")).unwrap(), "mine");
            } else {
                assert_eq!(fs::read_to_string(&outside).unwrap(), "mine");
            }
            if !is_update {
                assert_eq!(fs::read_dir(repositories.plugins()).unwrap().count(), 0);
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn a_source_is_not_removed_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let (plugin, outside) = (dir.path().join("steno"), dir.path().join("outside"));
    fs::create_dir_all(outside.join("words")).unwrap();
    fs::create_dir(&plugin).unwrap();
    let rev = "0".repeat(40);
    let toml = format!("[sources.words]\ngit = \"none\"\nrev = {rev:?}\noptional = true\n");
    fs::write(plugin.join("plugin.toml"), toml).unwrap();
    std::os::unix::fs::symlink(&outside, plugin.join("sources")).unwrap();
    assert!(matches!(
        unfetch(&plugin, "words"),
        Err(InstallError::Link(path)) if path.ends_with("sources")
    ));
    assert!(outside.join("words").is_dir());
}

#[test]
fn a_plugin_that_fails_to_update_does_not_stop_the_others() {
    let repositories = Repositories::new("old");
    repositories.install().unwrap();
    let broken = repositories.plugins().join("a");
    fs::create_dir(&broken).unwrap();
    fs::write(broken.join("plugin.toml"), "broken = 1\n").unwrap();
    repositories.release("new");
    assert!(matches!(
        update(None, &repositories.plugins()),
        Err(InstallError::Plugin(_))
    ));
    assert_eq!(repositories.installed(), "new");
}

/// Checks that a link to a plugin elsewhere is replaced, and not what it leads to.
#[cfg(unix)]
#[test]
fn a_reinstallation_leaves_the_target_of_a_link() {
    let repositories = Repositories::new("old");
    let checkout = repositories.dir.path().join("checkout");
    fs::create_dir(&checkout).unwrap();
    fs::write(checkout.join("file"), "").unwrap();
    fs::create_dir_all(repositories.plugins()).unwrap();
    std::os::unix::fs::symlink(&checkout, repositories.plugins().join("steno")).unwrap();
    let url = repositories.plugin();
    install(url.to_str().unwrap(), &repositories.plugins(), true).unwrap();
    assert_eq!(repositories.installed(), "old");
    assert!(checkout.join("file").exists());
}

/// Checks that a leftover that cannot be removed is an error of its own.
#[cfg(unix)]
#[test]
fn a_leftover_that_cannot_be_removed_is_an_error() {
    use std::os::unix::fs::PermissionsExt;

    let repositories = Repositories::new("old");
    let partial = repositories.plugins().join(".steno.partial");
    fs::create_dir_all(partial.join("folder")).unwrap();
    fs::write(partial.join("folder/file"), "").unwrap();
    let set_mode = |mode| {
        let folder = partial.join("folder");
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    set_mode(0o500);
    // The superuser may remove it nonetheless.
    let removable = fs::remove_file(partial.join("folder/file")).is_ok();
    let installed = repositories.install();
    if !removable {
        set_mode(0o700);
        assert!(matches!(installed, Err(InstallError::Remove { path, .. }) if path == partial));
    }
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

    fs::remove_dir(&taken).unwrap();
    repositories.install().unwrap();
    // Without `.git`, the folder is not a checkout of qlover, which leaves it alone.
    fs::remove_dir_all(taken.join("sources/words/.git")).unwrap();
    let Err(InstallError::Sources { source, .. }) = fetch_needed(&taken, &taken) else {
        panic!("the folder of the source is taken");
    };
    assert!(matches!(*source, InstallError::Exists(path) if path == taken.join("sources/words")));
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
