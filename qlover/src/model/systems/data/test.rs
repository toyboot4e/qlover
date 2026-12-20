use test_strategy::proptest;

use crate::{
    input::plover_hid::STENO_KEY_CHART,
    model::{
        keys::LetterWithSide,
        systems::{
            StenoSystem,
            data::{DataSystem, SystemError},
            en::SYSTEM_TOML,
        },
    },
    test::PLOVER_ENGLISH,
};

/// Keys of Pinchord 31, from the `plover-pinchord` plugin, on a Plover HID device.
const PINCHORD: &str = r##"
format = 1
name = "Pinchord"
version = "31.4"
keys = "#- +- T- S- P- W- H- R- &- A O I U ^ -L -R -P -K -F -S -T -* -e -s"
implicit_hyphen_keys = "A O I U ^"
undo_stroke = "-LR"
suffix_keys = ["-e", "-s"]

[keymaps.plover_hid]
"#-" = ["S1-"]
"+-" = ["S2-"]
"T-" = ["T-"]
"S-" = ["K-"]
"P-" = ["P-"]
"W-" = ["W-"]
"H-" = ["H-"]
"R-" = ["R-"]
"&-" = ["*1", "*2"]
"A" = ["A-"]
"O" = ["O-"]
"I" = ["-E"]
"U" = ["-U"]
"^" = ["*3", "*4"]
"-L" = ["-F"]
"-R" = ["-R"]
"-P" = ["-P"]
"-K" = ["-B"]
"-F" = ["-L"]
"-S" = ["-G"]
"-T" = ["-T"]
"-*" = ["-S"]
"-e" = ["-D", "-Z"]
"-s" = ["X1"]
"##;

/// Returns the English key that a Plover HID key name presses, as Plover's English keymap does.
fn english_key(hid_name: &str) -> LetterWithSide {
    let name = match hid_name {
        "S1-" | "S2-" => "S-",
        n if n.starts_with('*') => "*",
        n if n.starts_with('#') => "#",
        n => n,
    };
    LetterWithSide::parse(name).unwrap()
}

#[proptest]
fn english_maps_hid_keys_like_plover(bits: u64) {
    let system = DataSystem::from_toml(SYSTEM_TOML).unwrap();
    let expected = (0..64)
        .filter(|&i| bits & (1 << i) != 0)
        .filter_map(|i| STENO_KEY_CHART[i].map(english_key))
        .collect::<Vec<_>>();
    assert_eq!(system.hid_to_keys(bits), expected);
}

#[test]
fn english_reads_its_rules() {
    let system = DataSystem::from_toml(SYSTEM_TOML).unwrap();
    let kbd = system.keyboard();
    assert_eq!(system.name(), "English Stenotype");
    assert_eq!(system.undo_stroke(), kbd.parse_stroke("*"));
    let suffixes = ["-Z", "-D", "-S", "-G"].map(|s| kbd.parse_stroke(s).unwrap());
    assert_eq!(system.suffix_keys(), suffixes);
    assert_eq!(system.default_dictionaries(), ["builtin:numbers"]);
    assert_eq!(
        kbd.canoncial_from_stroke(kbd.parse_stroke("KAT").unwrap()),
        "KAT"
    );
}

#[test]
fn reads_a_system_with_its_own_keys() {
    let system = DataSystem::from_toml(PINCHORD).unwrap();
    let kbd = system.keyboard();
    assert_eq!(system.version(), "31.4");
    assert_eq!(system.undo_stroke(), kbd.parse_stroke("-LR"));
    let x1 = 1 << 25;
    let s1 = 1 << 63;
    let keys = system.hid_to_keys(x1 | s1);
    assert_eq!(
        keys,
        [
            LetterWithSide::parse("-s").unwrap(),
            LetterWithSide::parse("#-").unwrap()
        ]
    );
    let stroke = kbd.stroke_from_keys(&keys).unwrap();
    assert_eq!(kbd.canoncial_from_stroke(stroke), "#-s");
}

#[test]
fn rejects_invalid_systems() {
    let with = |from: &str, to: &str| {
        assert!(SYSTEM_TOML.contains(from), "{from}");
        DataSystem::from_toml(&SYSTEM_TOML.replacen(from, to, 1))
    };
    assert!(matches!(
        with("format = 1", "format = 2"),
        Err(SystemError::Format { found: 2 })
    ));
    assert!(matches!(
        with("format = 1", "format = 2\nfuture_field = true"),
        Err(SystemError::Format { found: 2 })
    ));
    assert!(matches!(
        with("name =", "nickname ="),
        Err(SystemError::Parse(_))
    ));
    assert!(matches!(
        with("\"T-\" = [\"T-\"]", "\"Q-\" = [\"T-\"]"),
        Err(SystemError::KeymapKey(k)) if k == "Q-"
    ));
    assert!(matches!(
        with("\"T-\" = [\"T-\"]", "\"T-\" = [\"T9-\"]"),
        Err(SystemError::DeviceKey(k)) if k == "T9-"
    ));
    assert!(matches!(
        with("\"T-\" = [\"T-\"]", "\"T-\" = [\"K-\"]"),
        Err(SystemError::DeviceKeyTwice(k)) if k == "K-"
    ));
    assert!(matches!(
        with("\"A- O- * -E -U\"", "\"A- * -E -U\""),
        Err(SystemError::ImplicitHyphenKeys(_))
    ));
    assert!(matches!(
        with("builtin:numbers", "builtin:nope"),
        Err(SystemError::Dictionary(d)) if d == "nope"
    ));
    assert!(matches!(
        with("undo_stroke = \"*\"", "undo_stroke = \"Q\""),
        Err(SystemError::Key(k)) if k == "Q"
    ));
}

/// Returns the strings of a JSON array.
fn strings(value: &serde_json::Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect()
}

#[test]
fn english_matches_plover_english_stenotype() {
    let Some(plover) = PLOVER_ENGLISH.as_ref() else {
        return;
    };
    let system = DataSystem::from_toml(SYSTEM_TOML).unwrap();
    let kbd = system.keyboard();
    let key_names = kbd.keys.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(key_names, strings(&plover["keys"]));

    let mut implicit = strings(&plover["implicit_hyphen_keys"]);
    implicit.sort_unstable();
    let mut ours = kbd
        .implicit_hyphen_keys()
        .map(|k| k.to_string())
        .collect::<Vec<_>>();
    ours.sort_unstable();
    assert_eq!(ours, implicit);

    let stroke = |s: &str| kbd.parse_stroke(s).unwrap();
    let suffixes = strings(&plover["suffix_keys"])
        .into_iter()
        .map(stroke)
        .collect::<Vec<_>>();
    assert_eq!(system.suffix_keys(), suffixes);
    assert_eq!(
        system.undo_stroke(),
        Some(stroke(plover["undo_stroke"].as_str().unwrap()))
    );

    for (key, device_keys) in plover["plover_hid"].as_object().unwrap() {
        let expected = (key != "no-op").then(|| LetterWithSide::parse(key).unwrap());
        for device_key in strings(device_keys) {
            let bit = STENO_KEY_CHART
                .iter()
                .position(|&k| k == Some(device_key))
                .or_else(|| {
                    let n = device_key.strip_prefix('X')?.parse::<usize>().ok()?;
                    Some(26 - n)
                })
                .unwrap();
            assert_eq!(
                system.hid_to_keys(1 << bit).first().copied(),
                expected,
                "{device_key}"
            );
        }
    }
}
