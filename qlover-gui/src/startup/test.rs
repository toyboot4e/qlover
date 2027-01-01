use proptest::prelude::*;
use test_strategy::proptest;

use super::*;

/// Reads the arguments back from the `Exec` of a desktop entry, as its specification tells.
fn read_exec(entry: &str) -> Vec<String> {
    let value = entry.lines().find_map(|l| l.strip_prefix("Exec=")).unwrap();
    let value = value.replace(r"\\", r"\");
    let (mut args, mut chars) = (Vec::new(), value.chars());
    while let Some(c) = chars.next() {
        if c == ' ' {
            continue;
        }
        assert_eq!(c, '"');
        let mut arg = String::new();
        loop {
            match chars.next().unwrap() {
                '"' => break,
                '\\' => arg.push(chars.next().unwrap()),
                '%' => {
                    assert_eq!(chars.next(), Some('%'));
                    arg.push('%');
                }
                c => arg.push(c),
            }
        }
        args.push(arg);
    }
    args
}

/// Checks that each argument reaches the program as it is, whatever characters it has.
#[proptest]
fn commands_are_quoted(
    #[strategy(prop::collection::vec("[ -~é]{1,12}", 1..5))] command: Vec<String>,
) {
    prop_assert_eq!(read_exec(&desktop_entry(&command)), command.clone());
    let list = launch_agent(&command);
    let array = list
        .split("<array>")
        .nth(1)
        .unwrap()
        .split("</array>")
        .next()
        .unwrap();
    let strings = array
        .split("</string>")
        .filter_map(|s| s.split_once("<string>"));
    let strings = strings.map(|(_, s)| {
        s.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    });
    prop_assert_eq!(strings.collect::<Vec<_>>(), command);
}

/// Checks that only a path to a file counts as a wrapper, not a name that the shell looked up.
#[test]
fn a_wrapper_is_named_by_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("qlover");
    assert_eq!(wrapper(path.as_os_str()), None);
    fs::write(&path, "").unwrap();
    assert_eq!(wrapper(path.as_os_str()), Some(path));
    // The tests run in the folder of the crate.
    assert_eq!(wrapper(OsStr::new("Cargo.toml")), None);
    let manifest = env::current_dir().unwrap().join("Cargo.toml");
    assert_eq!(wrapper(OsStr::new("./Cargo.toml")), Some(manifest));
}

/// Checks that the entry starts what runs now, with absolute paths, and goes away again.
#[test]
fn the_entry_comes_and_goes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("autostart/entry");
    let args = Args {
        config: Some(ConfigLocation::Dir("steno".into())),
        profile: Some("a b".to_owned()),
        ..Args::default()
    };
    let program = dir.path().join("qlover");
    let startup = Startup::new(Place::DesktopEntry(file.clone()), &program, &args);
    startup.set(false).unwrap();
    assert!(!startup.is_on());
    startup.set(true).unwrap();
    assert!(startup.is_on());
    let config = env::current_dir()
        .unwrap()
        .join("steno")
        .display()
        .to_string();
    let program = program.display().to_string();
    let expected = [&program, "--config-dir", &config, "--profile", "a b"];
    assert_eq!(read_exec(&fs::read_to_string(&file).unwrap()), expected);
    startup.set(false).unwrap();
    assert!(!file.exists());
}

/// Checks that macOS reads the property list.
#[cfg(target_os = "macos")]
#[test]
fn the_launch_agent_is_a_property_list() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.plist");
    let program = Path::new("/a & <b>/qlover");
    let startup = Startup::new(Place::LaunchAgent(file.clone()), program, &Args::default());
    startup.set(true).unwrap();
    let read = std::process::Command::new("/usr/libexec/PlistBuddy")
        .args(["-c", "Print :ProgramArguments:0"])
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&read.stdout).trim(),
        "/a & <b>/qlover"
    );
}
