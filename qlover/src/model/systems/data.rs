//! Steno systems defined by a `system.toml` file instead of code.
//!
//! ```toml
//! format = 1
//! name = "My Steno"
//! version = "1.0.0"
//!
//! keys = "# S- T- K- P- W- H- R- A- O- * -E -U -F -R -P -B -L -G -T -S -D -Z"
//! implicit_hyphen_keys = "A- O- * -E -U"
//! undo_stroke = "*"
//! suffix_keys = ["-Z", "-D", "-S", "-G"]
//!
//! [keymaps.plover_hid]
//! "#" = ["#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8", "#9", "#A", "#B", "#C"]
//! "S-" = ["S1-", "S2-"]
//! # ... one entry per key
//!
//! [dictionaries]
//! default = ["words.json", "builtin:numbers"]
//! ```
//!
//! `format` is the version of the file format, which qlover checks before reading the rest. A
//! system with a [`Program`] needs format 2, as `program = "logic.wasm"`, and `program_options` has
//! any values for the program.
//! `[affix_keys]` has the texts that wrap the translation of a stroke without these keys, as
//! `prefixes = { "" = "", "+" = "{^}" }` and `suffixes = { "-s" = "{^}s" }`.
//! Keymaps map each steno key to the device keys that press it; device keys left out press
//! nothing. `[keymaps.gemini_pr]` and `[keymaps.keyboard]` are optional, and list only the steno
//! keys that other keys press than those that stand for the Plover HID ones. Default dictionaries
//! are files relative to the folder of the file, `builtin:<name>`, or `<source>:<path>` for a file in a source of the [`plugin`](crate::config::plugin) of the system.

#[cfg(test)]
mod test;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use qlover_core::spelling::Spelling;
use serde::Deserialize;
use serde_json::{Map, Value};
use thiserror::Error;

use crate::{
    input::Machine,
    model::{
        dictionary::Builtin,
        keymap::{DeviceKeys, Keymap, Keymaps},
        keys::{self, LetterWithSide, StenoKeyboardLayout, StenoKeyboardLayoutError, Stroke},
        orthography::{Orthography, OrthographyError},
        program::{
            Program,
            wasm::{ProgramError, WasmProgram},
        },
        systems::{AffixKeys, StenoSystem},
    },
};

/// Last version of the `system.toml` format, which qlover reads as well as the ones before.
pub const FORMAT: u32 = 2;

/// First version of the `system.toml` format with a program.
const PROGRAM_FORMAT: u32 = 2;

/// Error of reading a `system.toml` file.
#[derive(Debug, Error)]
pub enum SystemError {
    /// The file is not valid TOML, or does not have the fields of a system.
    #[error("invalid system file")]
    Parse(#[from] toml::de::Error),
    /// The file is in a format that qlover does not read.
    #[error("system format {found} is not supported; Qlover reads formats 1 to {FORMAT}")]
    Format {
        /// Format that the file declares.
        found: u32,
    },
    /// A key, or a stroke made of keys, does not parse.
    #[error("invalid key or stroke {0:?}")]
    Key(String),
    /// The keys do not form a valid keyboard layout.
    #[error("invalid keys")]
    Layout(#[from] StenoKeyboardLayoutError),
    /// The implicit hyphen keys are not keys of the system in a row.
    #[error("implicit hyphen keys must be keys of the system in a row: {0:?}")]
    ImplicitHyphenKeys(String),
    /// A keymap names a steno key that the system does not have.
    #[error("keymap names unknown key {0:?}")]
    KeymapKey(String),
    /// A keymap names a device key that the device does not have.
    #[error("keymap names unknown device key {0:?}")]
    DeviceKey(String),
    /// A device key presses more than one steno key.
    #[error("device key {0:?} is mapped twice")]
    DeviceKeyTwice(String),
    /// An orthography rule is invalid.
    #[error("invalid orthography")]
    Orthography(#[from] OrthographyError),
    /// A default dictionary names a builtin dictionary that qlover does not have.
    #[error("unknown builtin dictionary {0:?}")]
    Dictionary(String),
    /// A system with a program is in a format without programs.
    #[error("a program needs `format = {PROGRAM_FORMAT}`")]
    ProgramFormat,
    /// A file that the system names is out of the folder of its plugin.
    #[error("{0:?} is outside of the plugin")]
    Outside(String),
}

/// Part of `system.toml` read before the rest, so that a file in a newer format reports its
/// format instead of a parse error.
#[derive(Deserialize)]
struct Header {
    /// Version of the file format.
    format: u32,
}

/// Contents of `system.toml`.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct SystemFile {
    /// Version of the file format, checked by [`Header`].
    #[expect(dead_code, reason = "checked before the file is read")]
    #[cfg_attr(test, schemars(description = "Version of the file format."))]
    format: u32,
    /// Name of the system.
    name: String,
    /// Version of the system.
    version: String,
    /// Keys in steno order, separated by spaces.
    keys: String,
    /// Keys whose side needs no hyphen in notation, separated by spaces.
    #[serde(default)]
    implicit_hyphen_keys: String,
    /// Stroke that undoes the last translation when no dictionary maps it.
    undo_stroke: Option<String>,
    /// Keys that may be folded into a stroke as a suffix, tried in order.
    #[serde(default)]
    suffix_keys: Vec<String>,
    /// Keys whose text wraps the translation of the rest of a stroke.
    #[serde(default)]
    affix_keys: AffixKeysSection,
    /// Keymaps by device.
    keymaps: KeymapsSection,
    /// Orthography rules of the system.
    #[serde(default)]
    orthography: OrthographySection,
    /// Dictionaries of the system.
    #[serde(default)]
    dictionaries: DictionariesSection,
    /// WebAssembly module that translates the strokes that no dictionary does.
    program: Option<String>,
    /// Values for the program.
    #[serde(default)]
    program_options: Map<String, Value>,
}

/// [`AffixKeys`] of `system.toml`, by the notation of their chords.
#[derive(Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct AffixKeysSection {
    /// Text before the translation, with that of a stroke without these keys as `""`.
    #[serde(default)]
    prefixes: BTreeMap<String, String>,
    /// Text after the translation.
    #[serde(default)]
    suffixes: BTreeMap<String, String>,
}

/// Orthography of `system.toml`.
#[derive(Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct OrthographySection {
    /// Patterns over `<word> ^ <suffix>` and their replacements, tried in order.
    #[serde(default)]
    rules: Vec<(String, String)>,
    /// Suffixes also tried as another suffix, when a word list confirms the result.
    #[serde(default)]
    aliases: BTreeMap<String, String>,
    /// File name of the word list that confirms the candidates of the rules.
    word_list: Option<String>,
}

/// Keymaps of `system.toml`, by device.
#[derive(Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct KeymapsSection {
    /// Device keys of each steno key on a Plover HID device.
    plover_hid: Keymap,
    /// Device keys of the steno keys that differ on a Gemini PR device, by the names of Gemini PR.
    #[serde(default)]
    gemini_pr: Keymap,
    /// Keys of the keyboard of the steno keys that differ there, by what they type on a US one, or
    /// `space`.
    #[serde(default)]
    keyboard: Keymap,
}

/// Dictionaries of `system.toml`.
#[derive(Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct DictionariesSection {
    /// Dictionaries that a profile uses when it lists none, the first taking precedence.
    #[serde(default)]
    default: Vec<String>,
}

/// Dictionary of a plugin, for any system with its keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginDictionary {
    /// File of the dictionary.
    pub(crate) path: PathBuf,
    /// Name of the source with the file, or `None` if the plugin has it.
    pub(crate) source: Option<String>,
    /// Whether the source is optional.
    pub(crate) is_optional: bool,
    /// Folder of the plugin.
    pub(crate) plugin: PathBuf,
}

/// Where the files that a system and its dictionaries name are.
#[derive(Debug, Clone, Default)]
pub struct SystemFiles {
    /// Folder of the system file, or an empty path if it was read from text.
    pub(crate) dir: PathBuf,
    /// Folders of the sources of the plugin of the system, by their names.
    pub(crate) sources: BTreeMap<String, PathBuf>,
    /// Dictionaries of every plugin, by their full names.
    pub(crate) plugin_dictionaries: BTreeMap<String, PluginDictionary>,
}

impl SystemFiles {
    /// Returns the folder of the system file, or an empty path if it was read from text.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Splits `<source>:<path>` into the folder of the source and the path in it, or returns `None`
    /// if the name does not start with a source.
    pub(crate) fn in_source<'a>(&self, name: &'a str) -> Option<(&Path, &'a str)> {
        let (source, path) = name.split_once(':')?;
        Some((self.sources.get(source)?, path))
    }

    /// Finds a dictionary of a plugin by its full name, `<plugin>/<name>`, or by `<name>` if only
    /// one plugin has it, and returns it with its full name.
    ///
    /// # Errors
    ///
    /// Returns the full names of the dictionaries with that name, none if there is no such one.
    pub(crate) fn plugin_dictionary(
        &self,
        name: &str,
    ) -> Result<(&str, &PluginDictionary), Vec<String>> {
        let has_name = |full: &str| {
            full == name || full.split_once('/').is_some_and(|(_, short)| short == name)
        };
        let all = self.plugin_dictionaries.iter();
        let found = all.filter(|(full, _)| has_name(full)).collect::<Vec<_>>();
        match found[..] {
            [(full, dictionary)] => Ok((full, dictionary)),
            _ => Err(found.into_iter().map(|(full, _)| full.clone()).collect()),
        }
    }

    /// Returns the path of a file: that of `<source>:<path>`, or else a path relative to the folder
    /// of the system file.
    pub fn path(&self, name: &Path) -> PathBuf {
        match name.to_str().and_then(|name| self.in_source(name)) {
            Some((source, path)) => source.join(path),
            None => self.dir.join(name),
        }
    }
}

/// Steno system read from a `system.toml` file.
#[derive(Debug, Clone)]
pub struct DataSystem {
    /// Where the files that the system names are.
    pub(crate) files: SystemFiles,
    /// Name of the system.
    name: String,
    /// Version of the system.
    version: String,
    /// Keys of the system.
    kbd: StenoKeyboardLayout,
    /// Steno keys of each kind of device, as in the file.
    system_keys: [DeviceKeys; Machine::ALL.len()],
    /// Steno keys of a Plover HID device, with the changes of a profile.
    hid: DeviceKeys,
    /// Stroke that undoes the last translation when no dictionary maps it.
    undo: Option<Stroke>,
    /// Spelling of words with suffixes.
    orthography: Arc<Orthography>,
    /// File name of the word list of the orthography, as written in the file.
    word_list: Option<String>,
    /// Keys that may be folded into a stroke as a suffix, in order.
    suffixes: Vec<Stroke>,
    /// Keys whose text wraps the translation of the rest of a stroke.
    affix_keys: AffixKeys,
    /// Dictionaries that a profile uses when it lists none, as written in the file.
    default_dictionaries: Vec<String>,
    /// File of the program, as written in the file.
    program_file: Option<String>,
    /// Values for the program.
    program_options: Map<String, Value>,
    /// Program that translates the strokes that no dictionary does, once loaded.
    program: Option<Arc<dyn Program>>,
}

/// System with the keys of a steno machine, which no device presses, and no dictionaries.
const PLACEHOLDER: &str = r##"
format = 1
name = "No system"
version = "0"
keys = "# S- T- K- P- W- H- R- A- O- * -E -U -F -R -P -B -L -G -T -S -D -Z"
implicit_hyphen_keys = "A- O- * -E -U"
keymaps.plover_hid = {}
"##;

impl DataSystem {
    /// Creates a system to run with while that of the profile cannot be read, which does nothing.
    pub(crate) fn placeholder() -> Self {
        Self::from_toml(PLACEHOLDER).unwrap_or_else(|e| unreachable!("the text is valid: {e}"))
    }

    /// Reads a [`DataSystem`] from the text of a `system.toml` file.
    ///
    /// # Errors
    ///
    /// Returns a [`SystemError`] if the file is in another format, does not parse, or describes an
    /// invalid system.
    pub fn from_toml(text: &str) -> Result<Self, SystemError> {
        let header: Header = toml::from_str(text)?;
        if !(1..=FORMAT).contains(&header.format) {
            return Err(SystemError::Format {
                found: header.format,
            });
        }
        let file: SystemFile = toml::from_str(text)?;
        let has_program = file.program.is_some() || !file.program_options.is_empty();
        if has_program && header.format < PROGRAM_FORMAT {
            return Err(SystemError::ProgramFormat);
        }

        let parse_keys = |s: &str| keys::parse_keys(s).ok_or_else(|| SystemError::Key(s.into()));
        let keys = parse_keys(&file.keys)?;
        let implicit = parse_keys(&file.implicit_hyphen_keys)?;
        let range = match implicit.first() {
            None => None,
            Some(first) => {
                let start = keys.iter().position(|k| k == first);
                let start = start
                    .filter(|&i| keys.get(i..i + implicit.len()) == Some(&implicit[..]))
                    .ok_or(SystemError::ImplicitHyphenKeys(file.implicit_hyphen_keys))?;
                Some(start..start + implicit.len())
            }
        };
        let kbd = StenoKeyboardLayout::new(&keys, range)?;

        let stroke = |s: &str| {
            kbd.parse_stroke(s)
                .ok_or_else(|| SystemError::Key(s.into()))
        };
        let undo = file.undo_stroke.as_deref().map(stroke).transpose()?;
        let suffixes = file
            .suffix_keys
            .iter()
            .map(|s| stroke(s))
            .collect::<Result<_, _>>()?;

        let affixes = |texts: BTreeMap<String, String>| {
            let texts = texts.into_iter();
            texts
                .map(|(chord, text)| Ok((stroke(&chord)?, text)))
                .collect::<Result<_, SystemError>>()
        };
        let affix_keys = AffixKeys {
            prefixes: affixes(file.affix_keys.prefixes)?,
            suffixes: affixes(file.affix_keys.suffixes)?,
        };

        let mut hid = DeviceKeys::from_hid(Machine::PloverHid, |_| None);
        hid.remap(&file.keymaps.plover_hid, &kbd)?;
        let mut system_keys =
            Machine::ALL.map(|machine| DeviceKeys::from_hid(machine, |bit| hid.get(bit)));
        for keys in &mut system_keys {
            match keys.machine() {
                Machine::PloverHid => {}
                Machine::GeminiPr => keys.remap(&file.keymaps.gemini_pr, &kbd)?,
                Machine::Keyboard => keys.remap(&file.keymaps.keyboard, &kbd)?,
            }
        }

        if let Some(name) = file
            .dictionaries
            .default
            .iter()
            .filter_map(|d| d.strip_prefix("builtin:"))
            .find(|name| Builtin::from_name(name).is_none())
        {
            return Err(SystemError::Dictionary(name.to_owned()));
        }

        let aliases = file.orthography.aliases.into_iter().collect();
        let orthography = Orthography::new(&file.orthography.rules, aliases)?;

        Ok(Self {
            files: SystemFiles::default(),
            name: file.name,
            version: file.version,
            kbd,
            system_keys,
            hid,
            undo,
            orthography: Arc::new(orthography),
            word_list: file.orthography.word_list,
            suffixes,
            affix_keys,
            default_dictionaries: file.dictionaries.default,
            program_file: file.program,
            program_options: file.program_options,
            program: None,
        })
    }

    /// Changes the keymaps by those of the user, leaving the steno keys that they do not list as
    /// the system has them.
    ///
    /// [`hid_to_keys`](StenoSystem::hid_to_keys) follows that of Plover HID.
    ///
    /// # Errors
    ///
    /// Returns a [`SystemError`] as [`DeviceKeys::remap`] does, and changes nothing.
    pub fn remap(&mut self, keymaps: &Keymaps) -> Result<(), SystemError> {
        for machine in Machine::ALL {
            self.system_keys(machine)
                .remap(keymaps.get(machine), &self.kbd)?;
        }
        let mut hid = self.system_keys(Machine::PloverHid);
        hid.remap(&keymaps.plover_hid, &self.kbd)?;
        self.hid = hid;
        Ok(())
    }

    /// Changes the keymaps as [`remap`](Self::remap) does, once the steno keys that do not fit are
    /// removed from those of the user, and returns the errors of these.
    pub(crate) fn fit(&mut self, keymaps: &mut Keymaps) -> Vec<SystemError> {
        let mut errors = Vec::new();
        for machine in Machine::ALL {
            let keymap = keymaps.get_mut(machine);
            let mut fitting = Keymap::new();
            for (key, device_keys) in std::mem::take(keymap) {
                fitting.insert(key.clone(), device_keys);
                if let Err(e) = self.system_keys(machine).remap(&fitting, &self.kbd) {
                    errors.push(e);
                    fitting.remove(&key);
                }
            }
            *keymap = fitting;
        }
        errors.extend(self.remap(keymaps).err());
        errors
    }

    /// Returns the keys of a [`Machine`] as the file of the system maps them, whatever
    /// [`remap`](Self::remap) changed.
    pub fn system_keys(&self, machine: Machine) -> DeviceKeys {
        let mut keys = self.system_keys.iter();
        let keys = keys.find(|keys| keys.machine() == machine);
        keys.unwrap_or_else(|| unreachable!("every machine has keys"))
            .clone()
    }

    /// Returns the [`Orthography`] of the system.
    pub fn orthography(&self) -> &Orthography {
        &self.orthography
    }

    /// Returns the file name of the word list of the orthography, as written in the file.
    pub fn word_list(&self) -> Option<&str> {
        self.word_list.as_deref()
    }

    /// Loads a word list into the orthography, as Plover's `american_english_words.txt`.
    ///
    /// # Errors
    ///
    /// Returns [`OrthographyError::WordList`] if the text is not a word list.
    pub fn load_word_list(&mut self, text: &str) -> Result<(), OrthographyError> {
        let orthography = self.orthography.as_ref().clone().with_words(text)?;
        self.orthography = Arc::new(orthography);
        Ok(())
    }

    /// Returns the system with a program.
    #[cfg(test)]
    pub(crate) fn with_program(mut self, program: Arc<dyn Program>) -> Self {
        self.program = Some(program);
        self
    }

    /// Returns the file of the program, as written in the file.
    pub fn program_file(&self) -> Option<&str> {
        self.program_file.as_deref()
    }

    /// Loads the WebAssembly module of the program.
    ///
    /// # Errors
    ///
    /// Returns a [`ProgramError`] if it is not a program that qlover can run.
    pub fn load_program(&mut self, module: &[u8]) -> Result<(), ProgramError> {
        let program = WasmProgram::new(module, self.program_options.clone())?;
        self.program = Some(Arc::new(program));
        Ok(())
    }

    /// Returns where the files that the system names are.
    pub fn files(&self) -> &SystemFiles {
        &self.files
    }

    /// Returns the version of the system, as written in its file.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Returns the dictionaries that a profile uses when it lists none, as written in the file:
    /// `builtin:<name>`, or a file as [`SystemFiles::path`] finds it.
    pub fn default_dictionaries(&self) -> &[String] {
        &self.default_dictionaries
    }
}

impl StenoSystem for DataSystem {
    fn name(&self) -> &str {
        &self.name
    }

    fn keyboard(&self) -> &StenoKeyboardLayout {
        &self.kbd
    }

    fn hid_to_keys(&self, bits: u64) -> Vec<LetterWithSide> {
        self.hid.pressed(bits)
    }

    fn undo_stroke(&self) -> Option<Stroke> {
        self.undo
    }

    fn suffix_keys(&self) -> &[Stroke] {
        &self.suffixes
    }

    fn affix_keys(&self) -> &AffixKeys {
        &self.affix_keys
    }

    fn spelling(&self) -> &dyn Spelling {
        &*self.orthography
    }

    fn program(&self) -> Option<&dyn Program> {
        self.program.as_deref()
    }
}
