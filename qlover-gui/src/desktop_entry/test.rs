use super::*;

/// Checks that the entry names the program and an icon that exists, also once the program moves.
#[test]
fn the_entry_follows_the_program() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    for program in ["/old/qlover", "/new/qlover"] {
        add(&home, std::slice::from_ref(&home), Path::new(program)).unwrap();
        let text = fs::read_to_string(home.join(ENTRY)).unwrap();
        let value = |key| text.lines().find_map(|line| line.strip_prefix(key));
        assert_eq!(value("Exec="), Some(format!("\"{program}\"").as_str()));
        assert_eq!(fs::read(value("Icon=").unwrap()).unwrap(), ICON);
    }
}

/// Checks that an installed entry is not hidden by one of the user.
#[test]
fn an_installed_entry_comes_first() {
    let dir = tempfile::tempdir().unwrap();
    let [home, system] = ["home", "system"].map(|name| dir.path().join(name));
    let dirs = [system.clone()];
    let program = Path::new("/qlover");
    add(&home, &dirs, program).unwrap();
    assert!(home.join(ENTRY).exists());
    write(&system.join(ENTRY), b"[Desktop Entry]\n").unwrap();
    for _ in 0..2 {
        add(&home, &dirs, program).unwrap();
        assert!(!home.join(ENTRY).exists());
        assert!(!home.join(ICON_FILE).exists());
    }
}

/// Checks that an entry that the user wrote stays as it is.
#[test]
fn the_entry_of_the_user_stays() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let text = "[Desktop Entry]\nName=Mine\n";
    write(&home.join(ENTRY), text.as_bytes()).unwrap();
    add(home, &[], Path::new("/qlover")).unwrap();
    assert_eq!(fs::read_to_string(home.join(ENTRY)).unwrap(), text);
    assert!(!home.join(ICON_FILE).exists());
}
