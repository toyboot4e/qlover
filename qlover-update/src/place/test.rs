use super::*;

/// Returns a place in a folder with a program, that is a folder with a file as an application is.
fn place(dir: &Path, is_app: bool) -> Place {
    let path = dir.join("Program");
    write(&path, is_app, "old");
    Place {
        path,
        unpacked: "qlover".into(),
    }
}

/// Writes a program that is a file or a folder.
fn write(path: &Path, is_app: bool, text: &str) {
    if is_app {
        fs::create_dir(path).unwrap();
        fs::write(path.join("file"), text).unwrap();
    } else {
        fs::write(path, text).unwrap();
    }
}

/// Reads a program.
fn read(path: &Path, is_app: bool) -> String {
    let file = if is_app {
        path.join("file")
    } else {
        path.to_owned()
    };
    fs::read_to_string(file).unwrap()
}

/// Returns the names in a folder.
fn names(dir: &Path) -> Vec<OsString> {
    let entries = fs::read_dir(dir).unwrap();
    entries.map(|entry| entry.unwrap().file_name()).collect()
}

#[test]
fn a_new_program_takes_the_place_of_the_old_one() {
    for is_app in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let place = place(dir.path(), is_app);
        write(&place.old(), is_app, "older");
        let staging = place.prepare().unwrap();
        let new = staging.path().join("new");
        write(&new, is_app, "new");
        place.swap(&new).unwrap();
        place.clean();
        drop(staging);
        assert_eq!(read(&place.path, is_app), "new");
        assert_eq!(names(dir.path()), ["Program"]);
    }
}

#[test]
fn the_old_program_stays_if_the_new_one_cannot_be_moved() {
    for is_app in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let place = place(dir.path(), is_app);
        assert!(place.swap(&dir.path().join("missing")).is_err());
        assert_eq!(read(&place.path, is_app), "old");
        assert_eq!(names(dir.path()), ["Program"]);
    }
}

#[test]
fn what_is_no_archive_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let place = place(dir.path(), false);
    let staging = place.prepare().unwrap();
    let archive = staging.path().join("archive.tar.gz");
    fs::write(&archive, "no archive").unwrap();
    let result = place.replace(staging, &archive);
    assert!(matches!(result, Err(PlaceError::Unpack(_))), "{result:?}");
    assert_eq!(names(dir.path()), ["Program"]);
}

#[cfg(unix)]
#[test]
fn a_folder_without_permission_is_told() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let place = place(dir.path(), false);
    let set = |mode| fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode)).unwrap();
    set(0o500);
    // Root can write anyway.
    let can_write = fs::write(dir.path().join("probe"), "").is_ok();
    let results = [place.check(), place.prepare().map(drop)];
    set(0o700);
    for result in results {
        assert!(can_write || matches!(result, Err(PlaceError::ReadOnly(_))));
    }
}

#[test]
fn checking_a_place_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    place(dir.path(), false).check().unwrap();
    assert_eq!(names(dir.path()), ["Program"]);
}

#[test]
fn a_program_of_a_package_manager_is_told_by_its_folder() {
    for (path, expected) in [
        ("/nix/store/abc-qlover-0.1.0/bin/qlover", Some("Nix")),
        (
            "/opt/homebrew/Cellar/qlover/0.1.0/bin/qlover",
            Some("Homebrew"),
        ),
        (
            "/Users/me/scoop/apps/qlover/current/qlover.exe",
            Some("Scoop"),
        ),
        ("/home/me/.cargo/bin/qlover", Some("cargo")),
        ("/Applications/Qlover.app/Contents/MacOS/qlover", None),
        ("/home/me/store/nix/qlover", None),
        ("/home/me/apps/qlover/qlover", None),
    ] {
        assert_eq!(manager(Path::new(path)), expected, "{path}");
    }
}

#[cfg(unix)]
#[test]
fn only_an_application_in_its_place_is_replaced() {
    let of = |path: &str| Place::of_app(Path::new(path));
    let app = of("/Applications/Qlover.app/Contents/MacOS/qlover").unwrap();
    assert_eq!(app.path, Path::new("/Applications/Qlover.app"));
    for path in [
        "/usr/local/bin/qlover",
        "/opt/Qlover/Contents/MacOS/qlover",
        "/Applications/Qlover.app/qlover",
    ] {
        assert!(matches!(of(path), Err(PlaceError::NoApp)), "{path}");
    }
    let moved = "/private/var/folders/x/AppTranslocation/1/d/Qlover.app/Contents/MacOS/qlover";
    assert!(matches!(of(moved), Err(PlaceError::Translocated)));
}
