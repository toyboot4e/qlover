//! Checks that need hands, which tell what to do.

use std::{
    collections::BTreeMap,
    thread,
    time::{Duration, Instant},
};

use qlover::{
    hidapi::HidApi,
    input::{DeviceEvent, DeviceLink, Machine},
    model::board::{BoardKey, KEY},
};

use crate::{
    Shown,
    keyboards::{TestKeyboard, find},
};

/// Longest wait for someone to do something.
const PATIENCE: Duration = Duration::from_secs(60);

/// Number of presses of other keys after which a key counts as broken.
const ATTEMPTS: usize = 2;

/// Draws the keys in the terminal, which it clears, with one of them highlighted.
fn draw(keys: &[BoardKey], highlighted: usize) {
    let mut rows = BTreeMap::<u16, String>::new();
    for (i, key) in keys.iter().enumerate() {
        let row = rows.entry(key.place.y).or_default();
        // The escape codes take no space, so each cap moves to its column by itself.
        let column = 5 + key.place.x / KEY * 4;
        let cap = format!("[{}]", key.letter);
        *row += &match i == highlighted {
            true => format!("\x1b[{column}G\x1b[7m{cap}\x1b[0m"),
            false => format!("\x1b[{column}G{cap}"),
        };
    }
    println!("\x1b[2J\x1b[H");
    for (y, row) in rows {
        // The thumb keys lie lower.
        println!("{}{row}", if y % KEY == 0 { "" } else { "\n" });
    }
    println!();
}

/// Waits until someone presses keys and releases them all, and returns their bits, or `None` if the
/// keyboard disconnects.
fn pressed(link: &DeviceLink) -> Option<u64> {
    let start = Instant::now();
    let mut pressed = 0;
    loop {
        for event in link.try_iter() {
            match event {
                DeviceEvent::Keys(keys) if keys.0 == 0 && pressed != 0 => return Some(pressed),
                DeviceEvent::Keys(keys) => pressed |= keys.0,
                DeviceEvent::Disconnected => return None,
                event => panic!("{event:?}"),
            }
        }
        assert!(start.elapsed() < PATIENCE, "nobody pressed a key");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Connects to the keyboard, which switches to Plover HID, once it is plugged in.
fn plugged_in(hid: &mut HidApi) -> (Box<dyn TestKeyboard>, DeviceLink) {
    let start = Instant::now();
    let link = loop {
        match crate::connect(hid) {
            Ok(link) => break link,
            Err(e) => assert!(start.elapsed() < PATIENCE, "{e}"),
        }
        thread::sleep(Duration::from_millis(100));
    };
    let mut device = find(hid);
    device.speak(Machine::PloverHid);
    (device, link)
}

#[test]
#[ignore = "needs someone to press the keys of the keyboard"]
fn by_hand_each_key_works() {
    let mut hid = HidApi::new().unwrap();
    let (device, link) = plugged_in(&mut hid);
    let shown = Shown::new(device.model());
    let mut broken = Vec::new();
    for (i, key) in shown.keys.iter().enumerate() {
        draw(&shown.keys, i);
        println!(
            "Press the highlighted key ({} of {}).",
            i + 1,
            shown.keys.len()
        );
        println!("If it does not work, press another one {ATTEMPTS} times.");
        let works = (0..ATTEMPTS).any(|_| {
            let pressed = pressed(&link).expect("the keyboard disconnected");
            let right = shown.button(pressed) == Some(i);
            if !right {
                println!("That was another key.");
            }
            right
        });
        if !works {
            broken.push(format!("{} (button {i})", key.letter));
        }
    }
    assert!(broken.is_empty(), "keys that do not work: {broken:?}");
}

#[test]
#[ignore = "needs someone to unplug the keyboard"]
fn by_hand_a_replugged_keyboard_connects_again() {
    let mut hid = HidApi::new().unwrap();
    let (device, link) = plugged_in(&mut hid);
    println!("\nUnplug the keyboard.");
    device.forget();
    let start = Instant::now();
    while !link.try_iter().any(|e| e == DeviceEvent::Disconnected) {
        assert!(start.elapsed() < PATIENCE, "nobody unplugged the keyboard");
        thread::sleep(Duration::from_millis(10));
    }
    println!("Plug it in again.");
    let start = Instant::now();
    loop {
        let (device, link) = plugged_in(&mut hid);
        println!("Press any key.");
        if pressed(&link).is_some() {
            break;
        }
        // The contacts of a plug can bounce, which connects the keyboard more than once.
        device.forget();
        assert!(
            start.elapsed() < PATIENCE,
            "the keyboard keeps disconnecting"
        );
        println!("The keyboard disconnected. Waiting for it again.");
    }
}
