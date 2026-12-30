//! Keyboards that the tests can run on.
//!
//! To add a keyboard with a known firmware, add its [`Model`]. To add a firmware, implement
//! [`TestKeyboard`] and look for its keyboards in [`find`].

use qlover::{hidapi::HidApi, input::Machine, model::board::BoardShape};

use crate::javelin::Javelin;

/// Key of a [`TestKeyboard`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key {
    /// Steno key, by its bit in a Plover HID report.
    Steno(usize),
    /// Button by its index in [`Model::buttons`], which does what the layout of the keyboard tells.
    Button(usize),
}

/// What a [`TestKeyboard`] does with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Presses it.
    Press(Key),
    /// Releases it.
    Release(Key),
}

/// Keyboard whose layout the tests know.
#[derive(Debug)]
pub(crate) struct Model {
    /// Product name that the keyboard tells over USB.
    pub(crate) product: &'static str,
    /// How qlover shows the keyboard.
    pub(crate) shape: BoardShape,
    /// Plover HID key that each button sends, in the order of the keys of the shape.
    pub(crate) buttons: &'static [&'static str],
}

/// Every [`Model`].
#[rustfmt::skip]
const MODELS: &[Model] = &[
    Model {
        product: "The Uni (Javelin)",
        shape: BoardShape::UniV4,
        // The shape has `*2` and `*3` the other way around, which English does not tell apart.
        buttons: &[
            "S1-", "T-", "P-", "H-", "*1", "*2", "-F", "-P", "-L", "-T", "-D",
            "S2-", "K-", "W-", "R-", "*3", "*4", "-R", "-B", "-G", "-S", "-Z",
            "#1", "A-", "O-", "-E", "-U", "#2",
        ],
    },
];

/// Keyboard that is plugged in and presses its own keys.
///
/// Dropping it brings back the settings that it had.
pub(crate) trait TestKeyboard {
    /// Returns the product name that the keyboard tells over USB.
    fn product(&self) -> &str;

    /// Makes the keyboard speak the protocol of a [`Machine`].
    fn speak(&mut self, machine: Machine);

    /// Makes the keyboard tell, when dropped, if someone touched it, which breaks a test.
    fn watch(&self);

    /// Presses and releases keys, which should all be released in the end.
    fn act(&self, actions: &[Action]);

    /// Restarts the keyboard, which goes back to its saved settings.
    fn restart(self: Box<Self>);

    /// Lets go of a keyboard that will be unplugged.
    fn forget(self: Box<Self>);
}

impl dyn TestKeyboard + '_ {
    /// Returns the [`Model`] of the keyboard.
    pub(crate) fn model(&self) -> &'static Model {
        let product = self.product();
        MODELS
            .iter()
            .find(|m| m.product == product)
            .unwrap_or_else(|| panic!("the layout of {product:?} is not in `MODELS`"))
    }

    /// Presses keys one by one, then releases them in the same order.
    pub(crate) fn stroke(&self, keys: &[Key]) {
        let press = keys.iter().copied().map(Action::Press);
        let release = keys.iter().copied().map(Action::Release);
        self.act(&press.chain(release).collect::<Vec<_>>());
    }
}

/// Opens the only keyboard that the tests can run on, for someone to press its keys.
pub(crate) fn find(hid: &HidApi) -> Box<dyn TestKeyboard> {
    let mut found = Javelin::find(hid);
    assert_eq!(found.len(), 1, "keyboards to test instead of one");
    Box::new(found.remove(0))
}

/// Opens the keyboard as [`find`] does, which nobody should touch, for a [`Machine`].
pub(crate) fn open(hid: &HidApi, machine: Machine) -> Box<dyn TestKeyboard> {
    let mut keyboard = find(hid);
    keyboard.watch();
    keyboard.speak(machine);
    keyboard
}
