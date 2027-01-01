//! End-to-end test that types into a text field with a Japanese input method.
//!
//! It needs `IBus` with Mozc and a Japanese keyboard layout, as `.github/with-ime.sh` sets up. The
//! field is of GTK in Python, and takes the input focus.

use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

use x11rb::{
    CURRENT_TIME,
    protocol::xproto::{ConnectionExt as _, InputFocus},
};

use super::X11Output;
use crate::{
    model::formatting::OutputCommand,
    output::{Output, send, test::poll_until, uinput},
};

/// Keys that turn Mozc of `IBus` on: it starts at hiragana whatever it was.
const ON: &str = "Hiragana";
/// Keys that turn Mozc of `IBus` off, as `Zenkaku_Hankaku` toggles it, which it does from on.
const OFF: &str = "Hiragana Zenkaku_Hankaku";

/// Text field that prints its text and what the input method composes, as in `はな|せ`.
struct Field {
    /// Process of the field.
    process: Child,
    /// Lines that it prints.
    lines: Receiver<String>,
    /// Last line.
    last: String,
}

impl Field {
    /// Opens the field and gives it the input focus.
    fn open(output: &X11Output) -> Self {
        let mut process = Command::new("python3")
            .args(["-c", include_str!("ime.py")])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(process.stdout.take().unwrap());
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let window = lines.recv_timeout(Duration::from_secs(20)).unwrap();
        let mut field = Self {
            process,
            lines,
            last: String::new(),
        };
        // The window is not visible at once, and cannot have the focus before.
        let focus = || {
            let window = window.parse::<u32>().unwrap();
            let request = output
                .conn
                .set_input_focus(InputFocus::PARENT, window, CURRENT_TIME);
            request.unwrap().check().is_ok()
        };
        assert!(poll_until(focus), "the field gets no focus");
        field.expect("|");
        field
    }

    /// Waits until the field shows a text, and returns whether it does.
    fn shows(&mut self, expected: &str) -> bool {
        poll_until(|| {
            while self.last != expected
                && let Ok(line) = self.lines.try_recv()
            {
                self.last = line;
            }
            self.last == expected
        })
    }

    /// Checks that the field comes to show a text.
    fn expect(&mut self, expected: &str) {
        // The input method starts a process for the first code point, which is slow in an emulator.
        let _ = (0..10).any(|_| self.shows(expected));
        assert_eq!(self.last, expected);
    }

    /// Waits until the input method reads the keys, which it does some time after the field has the
    /// focus, and leaves it off.
    fn wait_for_input_method(&mut self, output: &mut X11Output) {
        let on = [
            OutputCommand::KeyCombo(ON.to_owned()),
            OutputCommand::Type("a".to_owned()),
        ];
        for _ in 0..10 {
            send(output, &on, Duration::ZERO).unwrap();
            let composes = self.shows("|あ");
            send(output, &[OutputCommand::Backspace(1)], Duration::ZERO).unwrap();
            self.expect("|");
            if composes {
                let off = OutputCommand::KeyCombo(OFF.to_owned());
                send(output, &[off], Duration::ZERO).unwrap();
                return;
            }
        }
        panic!("no input method reads the keys");
    }
}

impl Drop for Field {
    fn drop(&mut self) {
        // It may have ended by itself.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
#[ignore = "types into an input method, which it needs"]
fn an_input_method_reads_the_keys() {
    let mut output = X11Output::new().unwrap();
    let mut field = Field::open(&output);
    field.wait_for_input_method(&mut output);
    let typed = |text: &str| OutputCommand::Type(text.to_owned());
    let pressed = |combo: &str| OutputCommand::KeyCombo(combo.to_owned());
    // Each part ends in a state of its own, as the field may be read before the last key.
    for (command, expected) in [
        (typed("a"), "a|"),
        (pressed(ON), "a|"),
        (typed("hanasu"), "a|はなす"),
        // A stroke of Mejiro erases by kana, whatever romaji they are of.
        (OutputCommand::Backspace(1), "a|はな"),
        (typed("shite"), "a|はなして"),
        (OutputCommand::Backspace(2), "a|はな"),
        (typed("kyatta"), "a|はなきゃった"),
        (OutputCommand::Backspace(4), "a|はな"),
        (pressed("Return"), "aはな|"),
        (pressed(OFF), "aはな|"),
        (typed("ka"), "aはなka|"),
        // Turning it off again leaves it off.
        (pressed(OFF), "aはなka|"),
        (typed("b"), "aはなkab|"),
        (pressed(&format!("{ON} {ON}")), "aはなkab|"),
        (typed("ka"), "aはなkab|か"),
    ] {
        send(&mut output, &[command], Duration::ZERO).unwrap();
        field.expect(expected);
    }
}

/// Checks that an application reads the characters of spare keys, and those spelled for an input
/// method by their code points.
#[test]
#[ignore = "types into an input method, which it needs"]
fn a_field_takes_characters_without_a_key() {
    let mut output = X11Output::new().unwrap();
    let mut field = Field::open(&output);
    field.wait_for_input_method(&mut output);
    let text = OutputCommand::Text("aéあ語🙂b".to_owned());
    send(&mut output, &[text], Duration::ZERO).unwrap();
    field.expect("aéあ語🙂b|");
    for (c, expected) in [('é', "aéあ語🙂bé|"), ('語', "aéあ語🙂bé語|")] {
        output.send_keys(&uinput::spell(c)).unwrap();
        field.expect(expected);
    }
}
