use std::{ffi::c_void, fs, path::Path, ptr};

use qlover::config::{Config, Setup};

use super::{CEvent, Kind, Status, qlover_chord, qlover_reset, qlover_start, qlover_update};

/// Dictionary of the tests, for the keys of `affixes` of the test plugin.
const WORDS: &str = r#"{"K": "cat{^é}", "T": "{PLOVER:lookup}"}"#;

/// Writes a table with [`WORDS`].
fn table() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let system = dir.path().join("systems/test");
    fs::create_dir_all(&system).unwrap();
    let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../qlover/testdata/plugins/test");
    fs::copy(
        plugin.join("affixes/system.toml"),
        system.join("system.toml"),
    )
    .unwrap();
    fs::write(dir.path().join("words.json"), WORDS).unwrap();
    let config = dir.path().join("config.toml");
    let toml = "default_profile = \"p\"\n[profiles.p]\nsystem = \"test\"\ndictionaries = [\"words.json\"]\n";
    fs::write(&config, toml).unwrap();
    let setup = Setup::load(Config::load(Some(&config)).unwrap(), None).unwrap();
    qlover::table::write(&setup, true).unwrap()
}

/// Describes an event at the end of the list that the context points to.
#[expect(unsafe_code, reason = "called as from C")]
unsafe extern "C" fn emit(context: *mut c_void, event: *const CEvent) {
    // SAFETY: The test passes a list, and the library an event.
    let (list, event) = unsafe { (&mut *context.cast::<Vec<String>>(), &*event) };
    list.push(match event.kind {
        Kind::Tap => format!("{:02x}+{:x}", event.usage, event.modifiers),
        Kind::Char => char::from_u32(event.character).unwrap().to_string(),
        Kind::Command => {
            // SAFETY: The command lives during the call.
            let bytes = unsafe { std::slice::from_raw_parts(event.command, event.command_size) };
            String::from_utf8(bytes.to_vec()).unwrap()
        }
    });
}

/// Runs a function of the library, and returns the events it emits.
fn events(run: impl FnOnce(*mut c_void)) -> Vec<String> {
    let mut list = Vec::<String>::new();
    run((&raw mut list).cast());
    list
}

/// All in one test, as there is only one engine.
#[expect(unsafe_code, reason = "calls the library as C does")]
#[test]
fn strokes_emit_events() {
    let table: &'static [u8] = table().leak();
    // `K-` is pressed by `T-` or `K-` of the device, and `T-` by `P-`.
    let [device_t, device_p] = [1_u64 << 62, 1 << 60];
    // SAFETY: Only this thread calls the library, and the table lives on.
    unsafe {
        let start =
            |bytes: &'static [u8]| qlover_start(bytes.as_ptr(), bytes.len(), ptr::null_mut(), 0);
        assert_eq!(start(b"no table"), Status::NoTable);
        assert_eq!(events(|list| qlover_chord(device_t, emit, list)), [""; 0]);
        assert_eq!(start(b"QLVR\xFF\0\0\0"), Status::Version);
        assert_eq!(start(&table[..table.len() - 1]), Status::Damaged);
        assert_eq!(start(table), Status::Ok);

        assert_eq!(events(|list| qlover_update(device_t, emit, list)), [""; 0]);
        let cat = events(|list| qlover_update(0, emit, list));
        assert_eq!(cat, ["2c+0", "06+0", "04+0", "17+0", "é"]);
        let command = events(|list| qlover_chord(device_p, emit, list));
        assert_eq!(command, ["lookup"]);

        // Undo has nothing to erase after a reset.
        qlover_reset();
        let undo = events(|list| qlover_chord(1 << 51 | 1 << 50, emit, list));
        assert_eq!(undo, [""; 0]);
    }
}
