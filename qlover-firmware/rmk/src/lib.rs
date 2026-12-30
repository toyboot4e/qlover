//! Steno engine of qlover for keyboards with RMK.
//!
//! [`Steno`] is a processor of RMK that translates the steno keys of the keymap on the keyboard.
//! The engine allocates, so the firmware needs a global allocator.

#![no_std]

pub use qlover_core::{
    keyboard::{Event, Keyboard},
    program::Program,
    table::{Table, TableError},
};
use rmk::{
    channel,
    event::ActionEvent,
    hid::{KeyboardReport, Report},
    macros::processor,
    state,
    types::{action::Action, connection::ConnectionType},
};

/// Processor that types the translations of the steno keys.
///
/// RMK sends the steno keys to the computer too, for programs that read Plover HID. Turn the
/// processor off by the [`toggle`](Self::toggle) key while one runs, or both type.
#[processor(subscribe = [ActionEvent])]
pub struct Steno<'a> {
    /// The engine.
    keyboard: Keyboard<'a>,
    /// Keys held, as the bits of a Plover HID report.
    held: u64,
    /// Whether strokes are translated.
    pub is_on: bool,
    /// Number of the user key, `User(n)`, that turns the processor on and off.
    ///
    /// The first ones choose Bluetooth profiles on keyboards that have those.
    pub toggle: Option<u8>,
    /// Takes the characters that no key of the US layout types, and the commands of the
    /// dictionaries, such as `lookup` of `{PLOVER:lookup}`.
    pub on_other: fn(&Event),
}

impl<'a> Steno<'a> {
    /// Creates a processor that is on, for a table that `qlover export` wrote.
    pub fn new(table: Table<'a>) -> Self {
        Self {
            keyboard: Keyboard::new(table),
            held: 0,
            is_on: true,
            toggle: None,
            on_other: |_| {},
        }
    }

    /// Translates steno keys, and forgets the text when other keys type.
    async fn on_action_event(&mut self, event: ActionEvent) {
        let pressed = event.keyboard_event.pressed;
        match event.action {
            Action::Steno(key) => {
                let bit = 1 << (63 - key.chart_index());
                if pressed {
                    self.held |= bit;
                } else {
                    self.held &= !bit;
                }
                if self.is_on {
                    for event in self.keyboard.update(self.held) {
                        self.run(&event).await;
                    }
                }
            }
            Action::User(id) if pressed && self.toggle == Some(id) => {
                self.is_on = !self.is_on;
                self.keyboard.reset();
            }
            // Undo must not erase what these typed since the last stroke.
            Action::Key(_)
            | Action::KeyWithModifier(..)
            | Action::OneShotKey(_)
            | Action::TriggerMacro(_)
                if pressed =>
            {
                self.keyboard.reset();
            }
            _ => {}
        }
    }

    /// Types an [`Event`], or passes it on.
    async fn run(&self, event: &Event) {
        let Event::Tap(tap) = event else {
            (self.on_other)(event);
            return;
        };
        let pressed = KeyboardReport {
            modifier: tap.modifiers,
            keycodes: [tap.usage, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        for report in [pressed, KeyboardReport::default()] {
            send(Report::KeyboardReport(report)).await;
        }
    }
}

/// Sends a report to the computer that the keyboard types on, if any.
async fn send(report: Report) {
    match state::current_connection_status().decide_active() {
        Some(ConnectionType::Usb) => channel::USB_REPORT_CHANNEL.send(report).await,
        #[cfg(feature = "ble")]
        Some(ConnectionType::Ble) => channel::BLE_REPORT_CHANNEL.send(report).await,
        _ => {}
    }
}
