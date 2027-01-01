use std::sync::{Arc, atomic::AtomicBool, mpsc};

use eframe::egui;
use ksni::{MenuItem, Tray as _};
use proptest::prelude::*;
use test_strategy::proptest;

use super::{Item, icon};
use crate::app::TrayAction;

/// Returns an icon that no desktop asks, with what it sends.
fn item(typing: bool, hides_window: bool) -> (Item, mpsc::Receiver<TrayAction>) {
    let (actions, sent) = mpsc::channel();
    let item = Item {
        typing,
        shown: Arc::new(AtomicBool::new(true)),
        hides_window,
        actions,
        ctx: egui::Context::default(),
    };
    (item, sent)
}

/// Checks that each item of the menu does what it says, and that the window is among them only if
/// it can be shown.
#[proptest]
fn the_menu_does_what_it_says(typing: bool, hides_window: bool) {
    let (mut item, sent) = item(typing, hides_window);
    let mut labels = Vec::new();
    for entry in item.menu() {
        match entry {
            MenuItem::Standard(entry) => {
                (entry.activate)(&mut item, None);
                labels.push(entry.label);
            }
            MenuItem::Checkmark(entry) => {
                prop_assert_eq!(entry.checked, typing);
                (entry.activate)(&mut item, None);
                labels.push(entry.label);
            }
            _ => {}
        }
    }
    let all = [
        ("Show Qlover", TrayAction::Show),
        ("Enable steno", TrayAction::ToggleOutput),
        ("Reconnect", TrayAction::Reconnect),
        ("Quit Qlover", TrayAction::Quit),
    ];
    let expected = &all[usize::from(!hides_window)..];
    let found = labels.iter().map(String::as_str).zip(sent.try_iter());
    prop_assert_eq!(found.collect::<Vec<_>>(), expected);
}

/// Checks that the pixels have their alpha first, and that the icon is faint while steno is off.
#[test]
fn the_icon_is_faint_without_typing() {
    let strongest = [true, false].map(|typing| {
        let icon = item(typing, true).0.icon_pixmap().remove(0);
        let pixels = icon.data.as_chunks::<4>().0;
        assert_eq!(
            pixels.len(),
            (icon.width * icon.height).cast_unsigned() as usize
        );
        assert!(pixels.iter().all(|pixel| match pixel[0] {
            0 => pixel[1..] == [0; 3],
            _ => pixel[1..] == icon::GREEN,
        }));
        assert!(pixels.contains(&[0; 4]));
        pixels.iter().map(|pixel| pixel[0]).max().unwrap()
    });
    assert_eq!(strongest, [255, 100]);
}
