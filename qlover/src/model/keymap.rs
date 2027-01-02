//! Which steno keys the keys of a device press.

#[cfg(test)]
mod test;

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{
    input::Machine,
    model::{
        keys::{LetterWithSide, StenoKeyboardLayout},
        systems::{StenoSystem, data::SystemError},
    },
};

/// Device keys that press each steno key, by the names that [`Machine::key_name`] gives.
pub type Keymap = BTreeMap<String, Vec<String>>;

/// [`Keymap`] of each [`Machine`], with the steno keys that differ from those of the system.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default, rename_all = "kebab-case")]
pub struct Keymaps {
    /// Keys of a Plover HID device.
    pub plover_hid: Keymap,
    /// Keys of a Gemini PR device.
    pub gemini_pr: Keymap,
    /// Keys of a TX Bolt device.
    pub tx_bolt: Keymap,
    /// Keys of a Passport device.
    pub passport: Keymap,
    /// Keys of a `ProCAT` writer.
    pub procat: Keymap,
    /// Keys of a Stentura writer.
    pub stentura: Keymap,
    /// Keys of the keyboard, by what they type on a US one, or `space`.
    pub keyboard: Keymap,
}

impl Keymaps {
    /// Returns the [`Keymap`] of a [`Machine`].
    pub fn get(&self, machine: Machine) -> &Keymap {
        match machine {
            Machine::PloverHid => &self.plover_hid,
            Machine::GeminiPr => &self.gemini_pr,
            Machine::TxBolt => &self.tx_bolt,
            Machine::Passport => &self.passport,
            Machine::Procat => &self.procat,
            Machine::Stentura => &self.stentura,
            Machine::Keyboard => &self.keyboard,
        }
    }

    /// Returns the [`Keymap`] of a [`Machine`] to change.
    pub fn get_mut(&mut self, machine: Machine) -> &mut Keymap {
        match machine {
            Machine::PloverHid => &mut self.plover_hid,
            Machine::GeminiPr => &mut self.gemini_pr,
            Machine::TxBolt => &mut self.tx_bolt,
            Machine::Passport => &mut self.passport,
            Machine::Procat => &mut self.procat,
            Machine::Stentura => &mut self.stentura,
            Machine::Keyboard => &mut self.keyboard,
        }
    }
}

/// Steno key that each key of a [`Machine`] presses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceKeys {
    /// Device that has the keys.
    machine: Machine,
    /// Steno key of each bit of the keys held on the device.
    keys: Box<[Option<LetterWithSide>; 64]>,
}

impl DeviceKeys {
    /// Returns the keys of a [`Machine`] as a [`StenoSystem`] maps them.
    ///
    /// The keys of the other machines stand for those of Plover HID here.
    /// [`DataSystem::system_keys`](crate::model::systems::data::DataSystem::system_keys) also has the
    /// keymaps that a system file gives them.
    pub fn of(system: &dyn StenoSystem, machine: Machine) -> Self {
        Self::from_hid(machine, |bit| system.hid_to_keys(1 << bit).first().copied())
    }

    /// Returns the keys of a [`Machine`], given the steno key of each bit of a Plover HID report.
    pub(crate) fn from_hid(
        machine: Machine,
        hid: impl Fn(usize) -> Option<LetterWithSide>,
    ) -> Self {
        Self {
            machine,
            keys: Box::new(std::array::from_fn(|bit| hid(machine.hid_bit(bit)?))),
        }
    }

    /// Returns the [`Machine`] that has the keys.
    pub fn machine(&self) -> Machine {
        self.machine
    }

    /// Returns the steno key that a key presses, by its bit.
    pub fn get(&self, bit: usize) -> Option<LetterWithSide> {
        self.keys.get(bit).copied().flatten()
    }

    /// Changes the steno key that a key presses, by its bit, if the device has such a key.
    pub fn set(&mut self, bit: usize, key: Option<LetterWithSide>) {
        if self.machine.key_name(bit).is_some() {
            self.keys[bit] = key;
        }
    }

    /// Returns the bits of the keys that press a steno key.
    pub fn mask(&self) -> u64 {
        (0..64)
            .filter(|&bit| self.keys[bit].is_some())
            .fold(0, |mask, bit| mask | 1 << bit)
    }

    /// Returns the steno keys that device keys held together press, which can be there twice.
    pub fn pressed(&self, bits: u64) -> Vec<LetterWithSide> {
        (0..64)
            .filter(|bit| bits & (1 << bit) != 0)
            .filter_map(|bit| self.keys[bit])
            .collect()
    }

    /// Changes which device keys press the steno keys of a [`Keymap`], leaving the other steno keys
    /// as they are.
    ///
    /// A steno key gives up the device keys that it had, and takes its new ones from any other.
    ///
    /// # Errors
    ///
    /// Returns a [`SystemError`] if a key is unknown, or a device key is mapped twice, and changes
    /// nothing.
    pub fn remap(
        &mut self,
        keymap: &Keymap,
        layout: &StenoKeyboardLayout,
    ) -> Result<(), SystemError> {
        let mut new = [None; 64];
        let mut listed = Vec::new();
        for (key, device_keys) in keymap {
            let steno = LetterWithSide::parse(key)
                .filter(|k| layout.keys.contains(k))
                .ok_or_else(|| SystemError::KeymapKey(key.clone()))?;
            listed.push(steno);
            for device_key in device_keys {
                let bit = self
                    .machine
                    .key_bit(device_key)
                    .ok_or_else(|| SystemError::DeviceKey(device_key.clone()))?;
                if new[bit].replace(steno).is_some() {
                    return Err(SystemError::DeviceKeyTwice(device_key.clone()));
                }
            }
        }
        for (old, new) in self.keys.iter_mut().zip(new) {
            *old = new.or(old.filter(|key| !listed.contains(key)));
        }
        Ok(())
    }

    /// Returns the shortest [`Keymap`] that [`remap`](Self::remap) makes these keys with from
    /// others of the same device.
    pub fn changes_from(&self, base: &Self, layout: &StenoKeyboardLayout) -> Keymap {
        let bits = |keys: &Self, key| {
            let bits = (0..64).filter(|&bit| keys.keys[bit] == Some(key));
            let mut bits = bits.collect::<Vec<_>>();
            // The first key of a Plover HID report has the highest bit.
            if self.machine == Machine::PloverHid {
                bits.reverse();
            }
            bits
        };
        let changed = layout
            .keys
            .iter()
            .map(|&key| (key, bits(self, key)))
            .filter(|(key, new)| bits(base, *key) != *new);
        changed
            .map(|(key, new)| {
                let names = new.into_iter().filter_map(|bit| self.machine.key_name(bit));
                (key.to_string(), names.collect())
            })
            .collect()
    }
}
