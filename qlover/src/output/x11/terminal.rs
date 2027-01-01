//! End-to-end test that types into xterm, by the layouts of several countries.
//!
//! It takes the input focus, and gives the display its layout back at the end.

use std::{
    fs,
    process::{Child, Command},
    time::Duration,
};

use tempfile::TempDir;
use x11rb::{
    CURRENT_TIME,
    protocol::xproto::{ConnectionExt as _, InputFocus},
};

use super::X11Output;
use crate::{
    model::formatting::OutputCommand,
    output::{Output, send, test::poll_until},
};

/// Layouts to type by, with their variants.
const LAYOUTS: [(&str, &str); 8] = [
    ("us", ""),
    ("us", "dvorak"),
    ("us", "intl"),
    ("de", ""),
    ("fr", ""),
    ("jp", ""),
    ("us,ru", ","),
    ("ru,us", ","),
];

/// Terminal that writes the bytes it reads to a file.
struct Terminal {
    /// Process of the terminal.
    process: Child,
    /// Folder of the files.
    dir: TempDir,
}

impl Terminal {
    /// Opens the terminal and gives it the input focus.
    fn open(output: &X11Output) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let script = r#"stty raw -echo; : > typed; echo "$WINDOWID" > window; exec cat > typed"#;
        let process = Command::new("xterm")
            .args(["-u8", "-e", "sh", "-c", script])
            .current_dir(&dir)
            .env("LC_ALL", "C.UTF-8")
            // An input method would read the keys first.
            .env("XMODIFIERS", "@im=none")
            .spawn()
            .expect("needs xterm");
        let terminal = Self { process, dir };
        let focus = || {
            let Ok(window) = terminal.read("window").trim().parse::<u32>() else {
                return false;
            };
            let request = output
                .conn
                .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME);
            request.unwrap().check().is_ok()
        };
        // A terminal starts slowly on a busy computer.
        assert!((0..5).any(|_| poll_until(focus)), "xterm gets no focus");
        terminal
    }

    /// Returns what a file has so far.
    fn read(&self, name: &str) -> String {
        let bytes = fs::read(self.dir.path().join(name)).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// Types commands, and checks that the terminal reads a text.
    fn expect(&self, output: &mut X11Output, commands: &[OutputCommand], expected: &str) {
        output.set_layout(None).unwrap();
        assert_eq!(send(output, commands, Duration::ZERO).unwrap(), []);
        poll_until(|| self.read("typed").len() >= expected.len());
        assert_eq!(self.read("typed"), expected);
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // It may have ended by itself.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// Layout of the display, which it gets back once this is dropped.
struct SavedLayout(Vec<String>);

impl SavedLayout {
    /// Reads the layout.
    fn read() -> Self {
        let query = Command::new("setxkbmap").arg("-query").output();
        let query = String::from_utf8(query.expect("needs setxkbmap").stdout).unwrap();
        let value = |name: &str| {
            let mut lines = query.lines().filter_map(|line| line.split_once(':'));
            let found = lines.find(|(key, _)| *key == name);
            found.map_or_else(String::new, |(_, value)| value.trim().to_owned())
        };
        let mut args = Vec::new();
        for name in ["model", "layout", "variant"] {
            args.extend([format!("-{name}"), value(name)]);
        }
        // An empty option clears those before, which the others would only add to.
        args.extend(["-option", "", "-option"].map(str::to_owned));
        args.push(value("options"));
        Self(args)
    }
}

impl Drop for SavedLayout {
    fn drop(&mut self) {
        let _ = Command::new("setxkbmap").args(&self.0).status();
    }
}

/// Runs a check with the display in each of the [`LAYOUTS`].
fn with_each_layout(check: impl Fn(&mut X11Output, &Terminal)) {
    let _saved = SavedLayout::read();
    for (layout, variant) in LAYOUTS {
        println!("layout {layout:?}, variant {variant:?}");
        let status = Command::new("setxkbmap")
            .args(["-layout", layout, "-variant", variant])
            .status();
        assert!(status.unwrap().success());
        let mut output = X11Output::new().unwrap();
        let terminal = Terminal::open(&output);
        check(&mut output, &terminal);
    }
}

#[test]
#[ignore = "types into xterm, and changes the layout of the X11 display for a moment"]
fn a_terminal_reads_any_text_by_each_layout() {
    let text = "Zyqa 123 @{}[]\\|~#`^\"é€—あ語🙂.";
    with_each_layout(|output, terminal| {
        terminal.expect(output, &[OutputCommand::Text(text.to_owned())], text);
    });
}

#[test]
#[ignore = "types into xterm, and changes the layout of the X11 display for a moment"]
fn a_terminal_reads_shortcuts_by_each_layout() {
    let combo = OutputCommand::KeyCombo("control(c) Return".to_owned());
    let text = OutputCommand::Text("x".to_owned());
    with_each_layout(|output, terminal| {
        terminal.expect(output, &[combo.clone(), text.clone()], "\x03\rx");
    });
}

/// Checks that no spare key gets its next character before the terminal read the last one.
#[test]
#[ignore = "types into xterm, which it needs"]
fn a_terminal_reads_more_characters_than_there_are_spare_keys() {
    let mut output = X11Output::new().unwrap();
    let terminal = Terminal::open(&output);
    let text = ('\u{4E00}'..).take(300).collect::<String>();
    assert!(output.keys.spares.len() < 300);
    terminal.expect(&mut output, &[OutputCommand::Text(text.clone())], &text);
}
