//! The profile that a frontend runs, and the changes that the user makes to it.
//!
//! A [`Session`] holds the configuration. Each change returns an [`Update`] for the [`Engine`],
//! which may live on another thread.

pub mod history;
mod problem;
#[cfg(test)]
mod test;

pub use problem::DictionaryProblem;

use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use crate::{
    Engine,
    config::{
        self, Config, ConfigError, DEFAULT_PLUGIN, DictionaryConfig, DictionarySource, Profile,
        Setting, Setup, SystemSource, app::AppSetting, expand_home, plugin::Plugin,
    },
    input::{
        Inputs, Machine,
        chord::{ChordMode, Repeat},
    },
    model::{
        board::{Board, BoardShape, DeviceKeymap},
        dictionary::{
            Builtin, Dictionaries, EntryChange, Outline, Output, Skipped, StenoDictionary,
            Untypable, unescape,
        },
        entries::FoundEntry,
        formatting::FormatOptions,
        keymap::{DeviceKeys, Keymap, Keymaps},
        keys::{LetterWithSide, StenoKeyboardLayout},
        systems::{
            StenoSystem,
            data::{DataSystem, SystemFiles},
        },
    },
    stroke_log::{self, LogOptions},
};

/// Settings of a [`Profile`] that an [`Engine`] takes at any time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Devices to connect to.
    pub inputs: Inputs,
    /// What the keys of each kind of device press, apart as the [`actions`](Self::actions) are.
    pub device_keys: Box<[DeviceKeys; Machine::ALL.len()]>,
    /// When chords are reported.
    pub chord_mode: ChordMode,
    /// Double-tap repeat, or `None` if off.
    pub repeat: Option<Repeat>,
    /// Output settings.
    pub format: FormatOptions,
    /// Number of strokes that undo can erase at least.
    pub undo_levels: usize,
    /// Time to wait after each key typed.
    pub key_delay: Duration,
    /// Keyboard layout to type by, or `None` for that of the session.
    pub keyboard_layout: Option<String>,
    /// Whether characters without a key are typed by their code points.
    pub unicode_input: bool,
    /// What `{@name}` does, apart, as a change of the session carries the settings.
    pub actions: Box<crate::action::Actions>,
    /// What to log and where.
    pub log: LogOptions,
}

impl Settings {
    /// Returns the settings of a [`Session`].
    fn of(session: &Session) -> Self {
        let Session {
            profile, config, ..
        } = session;
        Self {
            inputs: profile.inputs(),
            device_keys: Box::new(Machine::ALL.map(|machine| session.device_keys(machine))),
            chord_mode: profile.chord_mode,
            repeat: profile.repeat(),
            format: profile.format_options(),
            undo_levels: profile.undo_levels.get(),
            key_delay: Duration::from_millis(profile.key_delay_ms),
            keyboard_layout: profile.keyboard_layout.clone(),
            unicode_input: profile.unicode_input,
            actions: Box::new(config.actions(profile)),
            log: profile.log_options(config.dir()),
        }
    }

    /// Applies the settings to an [`Engine`].
    fn apply(self, engine: &mut Engine) {
        engine.set_inputs(self.inputs);
        for keys in *self.device_keys {
            engine.set_device_keys(keys);
        }
        engine.set_chord_mode(self.chord_mode);
        engine.set_repeat(self.repeat);
        engine.set_format_options(self.format);
        engine.set_undo_levels(self.undo_levels);
        engine.key_delay = self.key_delay;
        engine.keyboard_layout = self.keyboard_layout;
        engine.unicode_input = self.unicode_input;
        engine.set_actions(*self.actions);
        engine.log.set_options(self.log);
    }
}

/// What an [`Engine`] starts from.
#[derive(Debug)]
pub struct Start {
    /// System of the profile.
    system: Box<DataSystem>,
    /// Dictionaries of the profile.
    dicts: Dictionaries,
    /// Settings of the profile.
    settings: Settings,
}

impl Start {
    /// Creates the [`Engine`], with no device.
    pub fn engine(self) -> Engine {
        let mut engine = Engine::new(self.system, self.settings.chord_mode);
        engine.dicts = self.dicts;
        self.settings.apply(&mut engine);
        engine
    }
}

/// Change of an [`Engine`] that follows a change of its [`Session`].
#[derive(Debug)]
pub enum Update {
    /// Another system or keymap with its dictionaries, which drops the translations.
    System(Start),
    /// Dictionaries and settings read again, which keeps the translations.
    Reload(Dictionaries, Settings),
    /// Dictionaries read again, which keeps the translations.
    Dictionaries(Dictionaries),
    /// Other settings.
    Settings(Settings),
    /// A dictionary to enable or disable, by its index.
    EnableDictionary(usize, bool),
    /// A new dictionary, with its index.
    InsertDictionary(usize, StenoDictionary),
    /// A dictionary to remove, by its index.
    RemoveDictionary(usize),
    /// A dictionary to move from one index to another.
    MoveDictionary(usize, usize),
    /// Changes of the entries of a dictionary, by the index of the dictionary.
    EditEntries(usize, Vec<EntryChange>),
}

impl Update {
    /// Applies the update to an [`Engine`] that every earlier update of the [`Session`] was applied
    /// to.
    pub fn apply(self, engine: &mut Engine) {
        let layout = (engine.keyboard_layout.clone(), engine.unicode_input);
        let keeps_entries = matches!(self, Self::Settings(_) | Self::EnableDictionary(..));
        match self {
            Self::System(start) => {
                engine.set_system(start.system, start.dicts);
                start.settings.apply(engine);
            }
            Self::Reload(dicts, settings) => {
                engine.set_dictionaries(dicts);
                settings.apply(engine);
            }
            Self::Dictionaries(dicts) => engine.set_dictionaries(dicts),
            Self::Settings(settings) => settings.apply(engine),
            Self::EnableDictionary(index, enabled) => engine.set_dictionary_enabled(index, enabled),
            Self::InsertDictionary(index, dict) => engine.insert_dictionary(index, dict),
            Self::RemoveDictionary(index) => engine.remove_dictionary(index),
            Self::MoveDictionary(from, to) => engine.move_dictionary(from, to),
            Self::EditEntries(index, changes) => engine.edit_entries(index, changes),
        }
        let changed = layout != (engine.keyboard_layout.clone(), engine.unicode_input);
        engine.untypable_is_stale |= !keeps_entries || changed;
    }
}

/// Change of a [`Session`], which holds even if saving it to the configuration file failed.
#[must_use]
#[derive(Debug)]
pub struct Change {
    /// Change for the [`Engine`].
    pub update: Update,
    /// Whether the configuration file took the change.
    pub saved: Result<(), ConfigError>,
}

/// What the keys of the devices press in a system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemKeymaps {
    /// Name of the system.
    system: SystemSource,
    /// Steno keys of the system.
    layout: StenoKeyboardLayout,
    /// Keys of each kind of device, without the changes of the user.
    of_system: [DeviceKeys; Machine::ALL.len()],
    /// What the user changed.
    changes: Keymaps,
}

impl SystemKeymaps {
    /// Creates the [`SystemKeymaps`] of a system with a name, whose changes in the [`Config`] fit
    /// it.
    fn new(config: &Config, name: SystemSource, system: &DataSystem) -> Self {
        Self {
            layout: system.keyboard().clone(),
            of_system: Machine::ALL.map(|machine| system.system_keys(machine)),
            changes: config.keymaps(&name),
            system: name,
        }
    }

    /// Returns the name of the system.
    pub fn system(&self) -> &SystemSource {
        &self.system
    }

    /// Returns the steno keys of the system.
    pub fn layout(&self) -> &StenoKeyboardLayout {
        &self.layout
    }

    /// Returns what the keys of a [`Machine`] press without the changes of the user.
    pub fn system_keys(&self, machine: Machine) -> &DeviceKeys {
        let of_machine = self.of_system.iter().find(|k| k.machine() == machine);
        of_machine.unwrap_or_else(|| unreachable!("every machine has keys"))
    }

    /// Returns what the keys of a [`Machine`] press.
    pub fn device_keys(&self, machine: Machine) -> DeviceKeys {
        let mut keys = self.system_keys(machine).clone();
        if let Err(e) = keys.remap(self.changes.get(machine), &self.layout) {
            log::error!("the keymap was valid when it was read: {e}");
        }
        keys
    }

    /// Returns whether the user changed what the keys of a [`Machine`] press.
    pub fn is_changed(&self, machine: Machine) -> bool {
        !self.changes.get(machine).is_empty()
    }
}

/// Configuration, profile and dictionaries that a frontend runs.
///
/// Changes that read files can take long. A frontend can make them to a clone in another thread,
/// and go on with that one in the place of the original, if nothing changes the original meanwhile.
#[derive(Debug, Clone)]
pub struct Session {
    /// Configuration that changes are saved to.
    config: Config,
    /// Name of the profile in use.
    profile_name: String,
    /// Profile in use, with the settings changed since it was read.
    profile: Profile,
    /// Dictionaries of the profile, in the order that the [`Engine`] has them.
    dictionaries: Vec<DictionaryConfig>,
    /// Whether a placeholder stands in for the system, as in [`Setup::start`].
    system_missing: bool,
    /// Why the system could not be read the last time, if so.
    system_error: Option<Arc<ConfigError>>,
    /// Dictionaries that could not be read the last time, with why.
    broken: Vec<(DictionarySource, Arc<ConfigError>)>,
    /// Entries that were left out of the dictionaries as they were read.
    skipped: Vec<(DictionarySource, Skipped)>,
    /// Entries of the dictionaries that the keyboard layout lacks keys for, or that do actions not
    /// defined on this platform.
    untypable: Vec<(DictionarySource, Untypable)>,
    /// Where the files of the system in use are.
    files: SystemFiles,
    /// Systems to pick from.
    systems: Vec<SystemSource>,
    /// Systems of the plugins that need no optional source.
    basic_systems: Vec<SystemSource>,
    /// Plugins that the systems come from.
    plugins: Vec<Arc<Plugin>>,
    /// Errors of the plugins that are not valid.
    plugin_errors: Vec<Arc<ConfigError>>,
    /// Dictionary files in the folder of the system, and its default ones from elsewhere.
    system_files: Vec<DictionarySource>,
    /// What the keys of the devices press in the system in use.
    keymaps: SystemKeymaps,
    /// Changes of entries that [`undo_entry`](Self::undo_entry) takes back, the last one last.
    undo: Vec<EntryUndo>,
    /// Undone changes of entries that [`redo_entry`](Self::redo_entry) does again, the last undone one
    /// last.
    redo: Vec<EntryUndo>,
}

/// Returns the shortest end of a name, from after a `/` or `:`, that no other name has too, or all
/// of it if there is none.
fn shortest_end<'a>(name: &'a str, others: &[String]) -> &'a str {
    let has_end = |other: &String, end: &str| {
        let start = other.strip_suffix(end);
        start.is_some_and(|start| start.is_empty() || start.ends_with(['/', ':']))
    };
    name.rmatch_indices(['/', ':'])
        .map(|(i, _)| &name[i + 1..])
        .find(|end| !end.is_empty() && !others.iter().any(|other| has_end(other, end)))
        .unwrap_or(name)
}

/// Returns the entries that were left out of dictionaries, which have been read in the same order.
fn skipped(sources: &[DictionaryConfig], read: &Dictionaries) -> Vec<(DictionarySource, Skipped)> {
    let read = sources.iter().zip(&read.stack);
    read.filter_map(|(d, dict)| Some((d.source.clone(), dict.skipped()?.clone())))
        .collect()
}

/// Returns the errors of the plugins of a configuration, which clones of a [`Session`] share.
fn plugin_errors(config: &Config) -> Vec<Arc<ConfigError>> {
    config.plugin_errors().into_iter().map(Arc::new).collect()
}

/// Changes that take back an edit of a dictionary file, or do it again.
#[derive(Debug, Clone)]
struct EntryUndo {
    /// Dictionary file.
    path: PathBuf,
    /// Changes to make.
    changes: Vec<EntryChange>,
}

impl Session {
    /// Creates a [`Session`] of a [`Setup`], and what its [`Engine`] starts from.
    pub fn new(mut setup: Setup) -> (Self, Start) {
        setup.profile.system = setup.config.full_name(&setup.profile.system);
        let dictionaries = setup.profile.dictionary_sources(&setup.system);
        let session = Self {
            skipped: skipped(&dictionaries, &setup.dicts),
            untypable: Vec::new(),
            dictionaries,
            system_missing: setup.system_missing,
            system_error: setup.system_error,
            broken: setup.broken,
            files: setup.system.files().clone(),
            systems: setup.config.systems(),
            basic_systems: setup.config.basic_systems(),
            plugins: setup.config.plugins(),
            plugin_errors: plugin_errors(&setup.config),
            system_files: DictionarySource::of_system(&setup.system),
            keymaps: SystemKeymaps::new(&setup.config, setup.profile.system.clone(), &setup.system),
            undo: Vec::new(),
            redo: Vec::new(),
            config: setup.config,
            profile_name: setup.profile_name,
            profile: setup.profile,
        };
        let start = Start {
            system: Box::new(setup.system),
            dicts: setup.dicts,
            settings: Settings::of(&session),
        };
        (session, start)
    }

    /// Returns the [`Config`] that changes are saved to.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Returns the name of the profile in use.
    pub fn profile_name(&self) -> &str {
        &self.profile_name
    }

    /// Returns the dictionaries, the first taking precedence.
    pub fn dictionaries(&self) -> &[DictionaryConfig] {
        &self.dictionaries
    }

    /// Returns why the system of the profile could not be read the last time, if so.
    pub fn system_error(&self) -> Option<&Arc<ConfigError>> {
        self.system_error.as_ref()
    }

    /// Returns why a dictionary of the profile could not be read the last time, if so.
    pub fn dictionary_error(&self, source: &DictionarySource) -> Option<&Arc<ConfigError>> {
        let mut broken = self.broken.iter();
        broken.find(|(s, _)| s == source).map(|(_, e)| e)
    }

    /// Takes in what [`Engine::count_untypable`] counted for the dictionaries of the profile.
    pub fn set_untypable(&mut self, counts: Vec<Option<Untypable>>) {
        let counts = self.dictionaries.iter().zip(counts);
        self.untypable = counts
            .filter_map(|(d, count)| Some((d.source.clone(), count?)))
            .collect();
    }

    /// Returns which entries of a dictionary the keyboard layout lacks keys for, or which do
    /// actions not defined on this platform, if any.
    pub fn untypable_entries(&self, source: &DictionarySource) -> Option<&Untypable> {
        let mut untypable = self.untypable.iter();
        untypable.find(|(s, _)| s == source).map(|(_, u)| u)
    }

    /// Returns which entries were left out of a dictionary of the profile as it was read, if any.
    pub fn skipped_entries(&self, source: &DictionarySource) -> Option<&Skipped> {
        let mut skipped = self.skipped.iter();
        skipped.find(|(s, _)| s == source).map(|(_, s)| s)
    }

    /// Finds out whether the system or which dictionaries cannot be read, after reading them all
    /// has failed.
    fn find_broken(&mut self) {
        // Without the system, they are all broken already.
        if self.system_missing {
            return;
        }
        let system = self.config.load_system(&self.profile);
        self.system_error = system.err().map(Arc::new);
        let read =
            DictionaryConfig::load_all(&self.dictionaries, &self.keymaps.layout, &self.files);
        let read = self.dictionaries.iter().zip(read);
        self.broken = read
            .filter_map(|(d, read)| Some((d.source.clone(), Arc::new(read.err()?))))
            .collect();
    }

    /// Returns the devices in use.
    pub fn inputs(&self) -> Inputs {
        self.profile.inputs()
    }

    /// Returns the keyboard that the profile shows.
    pub fn board_shape(&self) -> BoardShape {
        self.profile.board
    }

    /// Returns the [`ChordMode`] in use.
    pub fn chord_mode(&self) -> ChordMode {
        self.profile.chord_mode
    }

    /// Returns the settings in use that [`set`](Self::set) changes, in the order to list them.
    pub fn settings(&self) -> Vec<Setting> {
        self.profile.settings()
    }

    /// Returns the keys of the system in use.
    pub fn layout(&self) -> &StenoKeyboardLayout {
        &self.keymaps.layout
    }

    /// Returns the plugins as of when the configuration was last read, sorted by name.
    pub fn plugins(&self) -> &[Arc<Plugin>] {
        &self.plugins
    }

    /// Returns whether the system in use is in a folder, such as that of a plugin.
    pub fn has_system_in(&self, dir: &Path) -> bool {
        !self.system_missing && self.files.dir().starts_with(dir)
    }

    /// Returns the errors of the plugins that are not valid, as of when
    /// [`plugins`](Self::plugins) were read.
    pub fn plugin_errors(&self) -> &[Arc<ConfigError>] {
        &self.plugin_errors
    }

    /// Returns whether the plugin with the default system is installed.
    pub fn has_default_plugin(&self) -> bool {
        self.plugins.iter().any(|p| p.name() == DEFAULT_PLUGIN)
    }

    /// Returns whether the system is missing and the plugin with the default one is not installed,
    /// as when qlover first starts.
    pub fn needs_default_plugin(&self) -> bool {
        self.system_missing && !self.has_default_plugin()
    }

    /// Returns the names of what a [`Plugin`] has without any optional source: its systems and then
    /// its dictionaries.
    pub fn basics_of<'a>(&self, plugin: &'a Plugin) -> Vec<&'a str> {
        let is_basic = |name: &&str| {
            let name = format!("{}/{name}", plugin.name());
            self.basic_systems
                .iter()
                .any(|system| system.0 == Path::new(&name))
        };
        let systems = plugin.system_names().filter(is_basic);
        systems.chain(plugin.basic_dictionary_names()).collect()
    }

    /// Returns the systems to pick from, with the one in use.
    pub fn systems(&self) -> Vec<SystemSource> {
        let mut systems = self.systems.clone();
        if !systems.contains(&self.profile.system) {
            systems.push(self.profile.system.clone());
        }
        systems
    }

    /// Returns the file that strokes and translations are logged to, if the profile logs any.
    pub fn log_path(&self) -> PathBuf {
        self.profile.log_options(self.config.dir()).path
    }

    /// Returns the keys of the system in use as on the keyboard that the profile shows.
    pub fn board(&self) -> Board {
        self.board_as(self.profile.board)
    }

    /// Returns the keys of the system in use as on a keyboard.
    pub fn board_as(&self, shape: BoardShape) -> Board {
        let keymap = if self.system_missing {
            DeviceKeymap::by_name(self.layout())
        } else {
            DeviceKeymap::of(self.layout(), &self.device_keys(shape.machine()))
        };
        Board::new(self.layout(), &keymap, shape)
    }

    /// Returns what the keys of a [`Machine`] press in the system in use.
    pub fn device_keys(&self, machine: Machine) -> DeviceKeys {
        // A placeholder for the system has other steno keys than the keymap may name.
        if self.system_missing {
            return self.keymaps.system_keys(machine).clone();
        }
        self.keymaps.device_keys(machine)
    }

    /// Returns what the keys of the devices press in the system in use.
    pub fn keymaps(&self) -> &SystemKeymaps {
        &self.keymaps
    }

    /// Reads what the keys of the devices press in one of the [`systems`](Self::systems).
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::load_system`] does.
    pub fn keymaps_of(&self, system: &SystemSource) -> Result<SystemKeymaps, ConfigError> {
        if *system == self.profile.system && !self.system_missing {
            return Ok(self.keymaps.clone());
        }
        let profile = Profile {
            system: system.clone(),
            ..Profile::default()
        };
        let read = self.config.load_system(&profile)?;
        Ok(SystemKeymaps::new(&self.config, system.clone(), &read))
    }

    /// Returns whether the steno keys are those of the system of the profile, which
    /// [`set_key`](Self::set_key) can map.
    pub fn has_system(&self) -> bool {
        !self.system_missing
    }

    /// Changes the steno key that a key of a [`Machine`] presses in a system, by the bit of the
    /// key, and saves it for every profile with the system.
    ///
    /// The translations survive.
    pub fn set_key(
        &mut self,
        keymaps: &mut SystemKeymaps,
        machine: Machine,
        bit: usize,
        key: Option<LetterWithSide>,
    ) -> Change {
        let mut keys = keymaps.device_keys(machine);
        keys.set(bit, key);
        let keymap = keys.changes_from(keymaps.system_keys(machine), &keymaps.layout);
        self.set_keymap(keymaps, machine, keymap)
    }

    /// Makes the keys of a [`Machine`] press what a system maps them to again.
    pub fn reset_keymap(&mut self, keymaps: &mut SystemKeymaps, machine: Machine) -> Change {
        self.set_keymap(keymaps, machine, Keymap::new())
    }

    /// Changes the [`Keymap`] of a [`Machine`], which fits its system, and saves it.
    fn set_keymap(
        &mut self,
        keymaps: &mut SystemKeymaps,
        machine: Machine,
        keymap: Keymap,
    ) -> Change {
        let saved = self.config.save_keymap(&keymaps.system, machine, &keymap);
        *keymaps.changes.get_mut(machine) = keymap;
        if keymaps.system == self.keymaps.system {
            self.keymaps.changes = keymaps.changes.clone();
        }
        Change {
            update: Update::Settings(Settings::of(self)),
            saved,
        }
    }

    /// Returns those of the [`available_dictionaries`](Self::available_dictionaries) that the
    /// profile does not have.
    pub fn unused_dictionaries(&self) -> Vec<String> {
        let available = self.available_dictionaries().into_iter();
        let unused = available.filter(|(_, at)| at.is_none());
        unused.map(|(name, _)| name).collect()
    }

    /// Returns the files in the folder of the dictionaries of the user, the builtin dictionaries
    /// with entries, and those of the system and of plugins, as
    /// [`add_dictionary`](Self::add_dictionary) takes them, each with its index among those of the
    /// profile, if it is there.
    ///
    /// It reads the folder, as the user can put files there any time.
    pub fn available_dictionaries(&self) -> Vec<(String, Option<usize>)> {
        let dir = self.config.dictionaries_dir();
        let builtins = Builtin::ALL.into_iter();
        let builtins = builtins.filter(|builtin| *builtin != Builtin::Empty);
        DictionarySource::names_in(&dir)
            .into_iter()
            .map(|name| DictionarySource::File(dir.join(name)))
            .chain(builtins.map(DictionarySource::Builtin))
            .chain(self.system_files.iter().cloned())
            .chain(self.plugin_dictionaries())
            .map(|source| {
                let at = self.position_of(&source);
                (self.config.source_name(&source), at)
            })
            .collect()
    }

    /// Returns the dictionaries of the plugins by their full names.
    fn plugin_dictionaries(&self) -> impl Iterator<Item = DictionarySource> {
        let names = self.plugins.iter().flat_map(|plugin| {
            let names = plugin.dictionary_names();
            names.map(|name| format!("{}/{name}", plugin.name()))
        });
        names.map(DictionarySource::Plugin)
    }

    /// Returns the index of a dictionary of the profile, which can name one of a plugin without the
    /// plugin.
    fn position_of(&self, source: &DictionarySource) -> Option<usize> {
        let full_name = |source: &DictionarySource| match source {
            DictionarySource::Plugin(name) => {
                let found = self.files.plugin_dictionary(name);
                found.map_or_else(
                    |_| source.clone(),
                    |(name, _)| DictionarySource::Plugin(name.to_owned()),
                )
            }
            source => source.clone(),
        };
        let source = full_name(source);
        let mut dictionaries = self.dictionaries.iter();
        dictionaries.position(|d| full_name(&d.source) == source)
    }

    /// Returns a [`DictionarySource`] as short as tells it from the others of the profile and of
    /// the system: a file of the system by the end of its path, one in the folder of the
    /// dictionaries of the user by its path there, and others as the configuration file names them.
    pub fn short_name(&self, source: &DictionarySource) -> String {
        let source = &self.config.resolve_source(source.clone());
        if let DictionarySource::File(path) = source
            && let Ok(name) = path.strip_prefix(self.config.dictionaries_dir())
        {
            let beside = DictionarySource::File(self.config.dir().join(name));
            if self.position_of(&beside).is_none() {
                return name.display().to_string();
            }
        }
        let name = self.config.source_name(source);
        if !matches!(
            source,
            DictionarySource::System(_) | DictionarySource::Plugin(_)
        ) {
            return name;
        }
        let plugin_dictionaries = self.plugin_dictionaries().collect::<Vec<_>>();
        let sources = self.dictionaries.iter().map(|d| &d.source);
        let others = sources
            .chain(&self.system_files)
            .chain(&plugin_dictionaries)
            .filter(|other| *other != source)
            .map(|other| self.config.source_name(other))
            .collect::<Vec<_>>();
        shortest_end(&name, &others).to_owned()
    }

    /// Returns the path of a dictionary of the system in use or of a plugin, or `None` for others.
    pub fn system_path(&self, source: &DictionarySource) -> Option<PathBuf> {
        match source {
            DictionarySource::System(_) | DictionarySource::Plugin(_) => source.path(&self.files),
            DictionarySource::File(_) | DictionarySource::Builtin(_) => None,
        }
    }

    /// Returns the name of the system in use, as the profile has it.
    pub fn system_name(&self) -> &SystemSource {
        &self.profile.system
    }

    /// Returns the enabled dictionary files, which can take new entries, with their indices.
    ///
    /// Plover offers the first one unless the user picks another.
    pub fn writable(&self) -> Vec<(usize, &Path)> {
        let files = self.dictionaries.iter().enumerate();
        files
            .filter(|(_, d)| d.enabled)
            .filter_map(|(i, d)| Some((i, d.source.writable()?)))
            .collect()
    }

    /// Reads the configuration of a directory typed by the user and switches to its default
    /// profile.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Setup::load_dir`] does, and changes nothing.
    pub fn switch_dir(&mut self, dir: &str) -> Result<Update, ConfigError> {
        let (session, start) = Self::new(Setup::load_dir(&expand_home(dir.trim()))?);
        *self = session;
        Ok(Update::System(start))
    }

    /// Switches to the default profile of a configuration directory, which may not exist, and
    /// returns its problems, as when qlover starts.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::load_new_dir`] and [`Setup::start`] do, and changes
    /// nothing.
    pub fn start_in(&mut self, dir: &Path) -> Result<(Update, Vec<Arc<ConfigError>>), ConfigError> {
        let (setup, problems) = Setup::start(Config::load_new_dir(dir)?, None)?;
        let (session, start) = Self::new(setup);
        *self = session;
        Ok((Update::System(start), problems))
    }

    /// Returns the errors of what was left out of the configuration file when it was last read,
    /// once.
    pub fn take_problems(&mut self) -> Vec<Arc<ConfigError>> {
        self.config.take_problems()
    }

    /// Reads the configuration file again, as `{PLOVER:reload_config}`.
    ///
    /// The translations survive, as in Plover, unless the system or its keymap is another.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Setup::reload`] does, and changes nothing but the errors
    /// of the [system](Self::system_error) and the [dictionaries](Self::dictionary_error).
    pub fn reload(&mut self) -> Result<Update, ConfigError> {
        let profile = self.profile_name.clone();
        let update = self.switch_profile(&profile);
        if update.is_err() {
            self.find_broken();
        }
        update
    }

    /// Reads the plugins again, with the configuration and the system in use, which drops the
    /// translations.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Setup::reload`] does, and changes nothing but the plugins,
    /// the systems to pick from and the errors of the [system](Self::system_error) and the
    /// [dictionaries](Self::dictionary_error).
    pub fn reload_plugins(&mut self) -> Result<Update, ConfigError> {
        match Setup::reload(&self.config, &self.profile_name) {
            Ok(setup) => {
                let (session, start) = Self::new(setup);
                *self = session;
                Ok(Update::System(start))
            }
            Err(e) => {
                self.plugins = self.config.plugins();
                self.plugin_errors = plugin_errors(&self.config);
                self.systems = self.config.systems();
                self.basic_systems = self.config.basic_systems();
                self.find_broken();
                Err(e)
            }
        }
    }

    /// Reads the configuration file again and switches to one of its profiles, by name.
    ///
    /// The translations survive unless the system or its keymap is another.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Setup::reload`] does, and changes nothing.
    pub fn switch_profile(&mut self, profile: &str) -> Result<Update, ConfigError> {
        Ok(self.replace(Setup::reload(&self.config, profile)?))
    }

    /// Runs another [`Setup`], keeping the translations unless the system or its keymap is another.
    fn replace(&mut self, setup: Setup) -> Update {
        let (session, start) = Self::new(setup);
        let same_system = !self.system_missing
            && session.profile.system == self.profile.system
            && session.keymaps.changes == self.keymaps.changes;
        *self = session;
        if same_system {
            Update::Reload(start.dicts, start.settings)
        } else {
            Update::System(start)
        }
    }

    /// Reads the dictionaries again, as `{PLOVER:reload_dictionaries}`, with the configuration if
    /// the system is missing.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if a dictionary, or the missing system, cannot be read or is not
    /// valid, and changes nothing but the errors of the [system](Self::system_error) and the
    /// [dictionaries](Self::dictionary_error).
    pub fn reload_dictionaries(&mut self) -> Result<Update, ConfigError> {
        if self.system_missing {
            return self.reload();
        }
        match self.load_dictionaries(&self.dictionaries) {
            Ok(dicts) => {
                self.broken.clear();
                self.skipped = skipped(&self.dictionaries, &dicts);
                Ok(Update::Dictionaries(dicts))
            }
            Err(e) => {
                self.find_broken();
                Err(e)
            }
        }
    }

    /// Reads dictionaries for the [`Engine`] to use instead of its own.
    fn load_dictionaries(
        &self,
        dictionaries: &[DictionaryConfig],
    ) -> Result<Dictionaries, ConfigError> {
        let stack = DictionaryConfig::load_all(dictionaries, &self.keymaps.layout, &self.files)
            .into_iter()
            .collect::<Result<_, _>>()?;
        Ok(Dictionaries { stack })
    }

    /// Puts dictionaries in the place of all those of the profile, as to undo changes of them.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if a dictionary cannot be read or is not valid, and changes
    /// nothing.
    pub fn set_dictionaries(
        &mut self,
        dictionaries: Vec<DictionaryConfig>,
    ) -> Result<Change, ConfigError> {
        let dicts = self.load_dictionaries(&dictionaries)?;
        self.dictionaries = dictionaries;
        self.broken.clear();
        self.skipped = skipped(&self.dictionaries, &dicts);
        Ok(self.save_dictionaries(Update::Dictionaries(dicts)))
    }

    /// Adds a profile with the default settings, and leaves the one in use alone.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::add_profile`] does, and changes nothing.
    pub fn add_profile(&mut self, name: &str) -> Result<(), ConfigError> {
        self.config.add_profile(name, None)
    }

    /// Adds a copy of the profile in use and switches to it.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::add_profile`] and
    /// [`switch_profile`](Self::switch_profile) do.
    pub fn copy_profile(&mut self, name: &str) -> Result<Update, ConfigError> {
        self.config.add_profile(name, Some(&self.profile_name))?;
        self.switch_profile(name.trim())
    }

    /// Removes a profile, leaving its dictionary files alone.
    ///
    /// Returns an [`Update`] if it was the one in use, which gives way to the default one.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::remove_profile`] and [`Setup::reload`] do, and
    /// changes nothing.
    pub fn remove_profile(&mut self, name: &str) -> Result<Option<Update>, ConfigError> {
        let next = self.config.default_without(name).map(str::to_owned);
        let Some(next) = next.filter(|_| name == self.profile_name) else {
            self.config.remove_profile(name)?;
            return Ok(None);
        };
        // The next profile is read first, so that a broken one leaves the one in use alone.
        let mut setup = Setup::reload(&self.config, &next)?;
        setup.config.remove_profile(name)?;
        Ok(Some(self.replace(setup)))
    }

    /// Renames a profile, which stays in use if it is.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::rename_profile`] does, and changes nothing.
    pub fn rename_profile(&mut self, name: &str, new: &str) -> Result<(), ConfigError> {
        self.config.rename_profile(name, new)?;
        if self.profile_name == name {
            new.trim().clone_into(&mut self.profile_name);
        }
        Ok(())
    }

    /// Moves a profile to an index of the list of profiles.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::move_profile`] does, and changes nothing.
    pub fn move_profile(&mut self, name: &str, to: usize) -> Result<(), ConfigError> {
        self.config.move_profile(name, to)
    }

    /// Changes a setting of the application and saves it, whichever profile is in use.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::save_app_setting`] does, with which the setting
    /// still holds.
    pub fn set_app(&mut self, setting: AppSetting) -> Result<(), ConfigError> {
        self.config.save_app_setting(setting)
    }

    /// Changes a setting of the application without saving it, as while another thread reads the
    /// configuration.
    pub fn show_app(&mut self, setting: AppSetting) {
        self.config.show_app_setting(setting);
    }

    /// Makes the profile in use the one that qlover starts with.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::save_default_profile`] does.
    pub fn save_default_profile(&mut self) -> Result<(), ConfigError> {
        self.config.save_default_profile(&self.profile_name)
    }

    /// Writes the lines of a paper tape to a new file in `paper-tapes` next to the configuration
    /// file, and returns a message for the user.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] as [`stroke_log::save_paper_tape`] does.
    pub fn save_paper_tape<'a>(
        &self,
        lines: impl IntoIterator<Item = &'a str>,
    ) -> io::Result<String> {
        let dir = self.config.dir().join("paper-tapes");
        let path = stroke_log::save_paper_tape(&dir, lines)?;
        Ok(format!("saved the strokes to {}", path.display()))
    }

    /// Changes a [`Setting`] of the profile.
    ///
    /// The dictionaries follow another system: all of its default ones come in their order in the
    /// place of those of the system before it, or after the others if the profile has none of
    /// those.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the system or a dictionary cannot be read or is not valid, and
    /// changes nothing.
    pub fn set(&mut self, setting: Setting) -> Result<Change, ConfigError> {
        if let Setting::System(source) = &setting
            && (self.system_missing || *source != self.profile.system)
        {
            return self.set_system(source.clone());
        }
        setting.clone().apply(&mut self.profile);
        Ok(Change {
            update: Update::Settings(Settings::of(self)),
            saved: self.config.save_setting(&self.profile_name, setting),
        })
    }

    /// Changes the system of the profile, as [`set`](Self::set) does.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`set`](Self::set) does.
    fn set_system(&mut self, source: SystemSource) -> Result<Change, ConfigError> {
        let defaults = |config: &mut Config, source: &SystemSource| {
            let profile = Profile {
                system: source.clone(),
                ..Profile::default()
            };
            let system = config.load_fitting_system(&profile)?;
            let dictionaries = profile.dictionary_sources(&system);
            Ok::<_, ConfigError>((system, dictionaries))
        };
        // The files of the old system may be gone since they were read.
        let old = defaults(&mut self.config, &self.profile.system).map(|d| d.1);
        let old = old.unwrap_or_default();
        let (system, new) = defaults(&mut self.config, &source)?;
        let mut dictionaries = self.dictionaries.clone();
        let is_listed = {
            let profile = self.config.profile(&self.profile_name);
            profile.is_ok_and(|p| p.dictionaries.is_some())
        };
        // A system that was only missing until now changes no list of the user.
        if !is_listed || source != self.profile.system {
            let is_old = |d: &DictionaryConfig| {
                matches!(d.source, DictionarySource::System(_))
                    || old.iter().chain(&new).any(|o| o.source == d.source)
            };
            let first = dictionaries.iter().position(is_old);
            dictionaries.retain(|d| !is_old(d));
            let at = first.unwrap_or(dictionaries.len());
            dictionaries.splice(at..at, new.iter().cloned());
        }
        let profile = Profile {
            system: source.clone(),
            // A profile without a list keeps following its system.
            dictionaries: (dictionaries != new).then_some(dictionaries),
            ..self.profile.clone()
        };
        let dicts = profile.load_dictionaries(&system)?;
        let mut saved = self
            .config
            .save_setting(&self.profile_name, Setting::System(source));
        let listed = self
            .config
            .profile(&self.profile_name)
            .is_ok_and(|p| p.dictionaries.is_some());
        let setup = Setup {
            config: self.config.clone(),
            profile_name: self.profile_name.clone(),
            profile,
            system,
            dicts,
            system_missing: false,
            system_error: None,
            broken: Vec::new(),
        };
        let (session, start) = Self::new(setup);
        *self = session;
        if saved.is_ok() && (listed || self.profile.dictionaries.is_some()) {
            saved = self
                .config
                .save_dictionaries(&self.profile_name, &self.dictionaries);
        }
        Ok(Change {
            update: Update::System(start),
            saved,
        })
    }

    /// Writes the dictionaries to the configuration file, for a [`Change`].
    fn save_dictionaries(&mut self, update: Update) -> Change {
        Change {
            update,
            saved: self
                .config
                .save_dictionaries(&self.profile_name, &self.dictionaries),
        }
    }

    /// Enables or disables a dictionary, by its index.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at the index.
    pub fn enable_dictionary(&mut self, index: usize, enabled: bool) -> Change {
        self.dictionaries[index].enabled = enabled;
        self.save_dictionaries(Update::EnableDictionary(index, enabled))
    }

    /// Adds a dictionary typed by the user before the others, so that it takes precedence.
    ///
    /// The text is a [`DictionarySource`] as serialized, where the path of a file is relative to
    /// the directory of the configuration file.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] if the profile has the dictionary already, or if it cannot be read
    /// or is not valid, and changes nothing.
    pub fn add_dictionary(&mut self, text: &str) -> Result<Change, ConfigError> {
        self.insert_dictionary(0, text)
    }

    /// Adds a dictionary typed by the user at an index, as
    /// [`add_dictionary`](Self::add_dictionary) does before the others.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`add_dictionary`](Self::add_dictionary) does.
    ///
    /// # Panics
    ///
    /// Panics if the index is past the end.
    pub fn insert_dictionary(&mut self, index: usize, text: &str) -> Result<Change, ConfigError> {
        let (source, dict) = self.read_dictionary(text)?;
        self.broken.retain(|(broken, _)| *broken != source);
        self.skipped.retain(|(other, _)| *other != source);
        let skipped = dict.skipped().cloned();
        self.skipped.extend(skipped.map(|s| (source.clone(), s)));
        self.dictionaries.insert(index, source.into());
        Ok(self.save_dictionaries(Update::InsertDictionary(index, dict)))
    }

    /// Reads a dictionary typed by the user that the profile does not have yet.
    fn read_dictionary(
        &self,
        text: &str,
    ) -> Result<(DictionarySource, StenoDictionary), ConfigError> {
        let source = match DictionarySource::try_from(text.trim().to_owned()) {
            Ok(DictionarySource::File(_)) => DictionarySource::File(expand_home(text.trim())),
            Ok(source) => source,
            Err(e) => return Err(ConfigError::UnknownBuiltin(e)),
        };
        let source = self.config.resolve_source(source);
        if self.position_of(&source).is_some() {
            return Err(ConfigError::DictionaryTwice(source));
        }
        let dict = source.load(&self.keymaps.layout, &self.files)?;
        Ok((source, dict))
    }

    /// Removes a dictionary from the profile, by its index, leaving its file alone.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at the index.
    pub fn remove_dictionary(&mut self, index: usize) -> Change {
        self.dictionaries.remove(index);
        self.save_dictionaries(Update::RemoveDictionary(index))
    }

    /// Renames the file of a dictionary of the profile, as [`Config::rename_dictionary`] does, and
    /// returns the dictionary by its new name.
    ///
    /// The [`Engine`] goes on with it as it is.
    ///
    /// # Errors
    ///
    /// Returns a [`ConfigError`] as [`Config::rename_dictionary`] does, and changes nothing.
    pub fn rename_dictionary(
        &mut self,
        source: &DictionarySource,
        name: &str,
    ) -> Result<DictionarySource, ConfigError> {
        let new = self.config.rename_dictionary(source, name)?;
        let of_list = self.dictionaries.iter_mut().map(|d| &mut d.source);
        let broken = self.broken.iter_mut().map(|(s, _)| s);
        let skipped = self.skipped.iter_mut().map(|(s, _)| s);
        let untypable = self.untypable.iter_mut().map(|(s, _)| s);
        for old in of_list.chain(broken).chain(skipped).chain(untypable) {
            if old == source {
                *old = new.clone();
            }
        }
        if let (DictionarySource::File(from), DictionarySource::File(to)) = (source, &new) {
            for edit in self.undo.iter_mut().chain(&mut self.redo) {
                if edit.path == *from {
                    edit.path.clone_from(to);
                }
            }
        }
        Ok(new)
    }

    /// Moves a dictionary from one index to another.
    ///
    /// # Panics
    ///
    /// Panics if there is no dictionary at either index.
    pub fn move_dictionary(&mut self, from: usize, to: usize) -> Change {
        let dictionary = self.dictionaries.remove(from);
        self.dictionaries.insert(to, dictionary);
        self.save_dictionaries(Update::MoveDictionary(from, to))
    }

    /// Adds an entry typed by the user to one of the [`writable`](Self::writable) dictionaries, by
    /// its index, and returns a message for the user with the update.
    ///
    /// # Errors
    ///
    /// Returns an [`EntryError`] if the outline or the text is not valid, the dictionary does not
    /// take entries, or its file cannot be written.
    pub fn add_entry(
        &mut self,
        index: usize,
        outline: &str,
        text: &str,
    ) -> Result<(String, Update), EntryError> {
        let (parsed, output) = self.parse_entry(outline, text)?;
        let writable = self.writable();
        let &(_, path) = writable
            .iter()
            .find(|w| w.0 == index)
            .ok_or(EntryError::NoDictionary)?;
        let message = format!("added {parsed} → {} to {}", text.trim(), file_name(path));
        let update = self.edit_entries(index, vec![(parsed, Some(output))])?;
        Ok((message, update))
    }

    /// Reads the outline and the text of an entry typed by the user.
    fn parse_entry(&self, outline: &str, text: &str) -> Result<(Outline, Output), EntryError> {
        let parsed = Outline::parse(outline, &self.keymaps.layout)
            .ok_or_else(|| EntryError::Outline(outline.to_owned()))?;
        let text = text.trim();
        if text.is_empty() {
            return Err(EntryError::NoText);
        }
        Ok((parsed, Output::String(unescape(text))))
    }

    /// Changes the outline and the text of an entry to those typed by the user, and returns a
    /// message for the user with the update.
    ///
    /// # Errors
    ///
    /// Returns an [`EntryError`] if the outline or the text is not valid, the dictionary is not a
    /// Plover JSON file, or it cannot be written.
    pub fn replace_entry(
        &mut self,
        entry: &FoundEntry,
        outline: &str,
        text: &str,
    ) -> Result<(String, Update), EntryError> {
        let (parsed, output) = self.parse_entry(outline, text)?;
        let message = format!("changed {} to {parsed} → {}", entry.outline, text.trim());
        let mut changes = Vec::new();
        if parsed != entry.outline {
            changes.push((entry.outline.clone(), None));
        }
        changes.push((parsed, Some(output)));
        let update = self.edit_entries(entry.dictionary, changes)?;
        Ok((message, update))
    }

    /// Removes an entry, and returns a message for the user with the update.
    ///
    /// # Errors
    ///
    /// Returns an [`EntryError`] if the dictionary is not a Plover JSON file or cannot be written.
    pub fn remove_entry(&mut self, entry: &FoundEntry) -> Result<(String, Update), EntryError> {
        let changes = vec![(entry.outline.clone(), None)];
        let update = self.edit_entries(entry.dictionary, changes)?;
        Ok((
            format!("removed {} → {}", entry.outline, entry.text),
            update,
        ))
    }

    /// Returns whether there is a change of an entry to undo, since the profile was loaded.
    pub fn can_undo_entry(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Takes back the last change of an entry, added ones included, and returns a message for the
    /// user with the update.
    ///
    /// # Errors
    ///
    /// Returns an [`EntryError`] if there is no change to undo, the profile no longer has the
    /// dictionary, or its file cannot be written.
    pub fn undo_entry(&mut self) -> Result<(String, Update), EntryError> {
        let undo = self.undo.last().cloned().ok_or(EntryError::NoUndo)?;
        let (outlines, redo, update) = self.take_back(undo)?;
        self.undo.pop();
        self.redo.push(redo);
        Ok((format!("undid the change of {outlines}"), update))
    }

    /// Returns whether there is an undone change of an entry to do again.
    ///
    /// Another change leaves none.
    pub fn can_redo_entry(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Does the last undone change of an entry again, and returns a message for the user with the
    /// update.
    ///
    /// # Errors
    ///
    /// Returns an [`EntryError`] as [`undo_entry`](Self::undo_entry) does.
    pub fn redo_entry(&mut self) -> Result<(String, Update), EntryError> {
        let redo = self.redo.last().cloned().ok_or(EntryError::NoRedo)?;
        let (outlines, undo, update) = self.take_back(redo)?;
        self.redo.pop();
        self.undo.push(undo);
        Ok((format!("redid the change of {outlines}"), update))
    }

    /// Writes the changes of an [`EntryUndo`], and returns the outlines for display with what takes
    /// those changes back in turn.
    fn take_back(&self, edit: EntryUndo) -> Result<(String, EntryUndo, Update), EntryError> {
        let EntryUndo { path, changes } = edit;
        let mut dictionaries = self.dictionaries.iter();
        let index = dictionaries.position(|d| d.source.writable() == Some(&path));
        let index = index.ok_or(EntryError::NoDictionary)?;
        let outlines = changes.iter().map(|c| c.0.to_string()).collect::<Vec<_>>();
        let back = config::edit_entries(&path, &changes, &self.keymaps.layout).map_err(Box::new)?;
        let back = EntryUndo {
            path,
            changes: back,
        };
        let update = Update::EditEntries(index, changes);
        Ok((outlines.join(" and "), back, update))
    }

    /// Changes entries of a dictionary file, by the index of the dictionary, so that they can be
    /// undone.
    fn edit_entries(
        &mut self,
        index: usize,
        changes: Vec<EntryChange>,
    ) -> Result<Update, EntryError> {
        let dictionary = self.dictionaries.get(index);
        let dictionary = dictionary.ok_or(EntryError::NoDictionary)?;
        let path = dictionary.source.writable();
        let path = path.ok_or_else(|| EntryError::ReadOnly(dictionary.source.to_string()))?;
        let undo = config::edit_entries(path, &changes, &self.keymaps.layout).map_err(Box::new)?;
        let path = path.to_owned();
        self.redo.clear();
        self.undo.push(EntryUndo {
            path,
            changes: undo,
        });
        Ok(Update::EditEntries(index, changes))
    }
}

/// Returns the name of a file for display, or its whole path if it has none.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |n| n.display().to_string())
}

/// Error of changing an entry in a [`Session`].
#[derive(Debug, thiserror::Error)]
pub enum EntryError {
    /// The outline has no stroke, or one that the system lacks.
    #[error("invalid outline {0:?}")]
    Outline(String),
    /// The text is blank.
    #[error("no text")]
    NoText,
    /// The dictionary is disabled, missing or not a file.
    #[error("builtin dictionaries and those of the system are read-only: add or enable a file")]
    NoDictionary,
    /// The dictionary is built in or of a format that is only read.
    #[error("{0} cannot be changed")]
    ReadOnly(String),
    /// No entry was changed since the profile was loaded.
    #[error("nothing to undo")]
    NoUndo,
    /// No change of an entry was undone since the last other one.
    #[error("nothing to redo")]
    NoRedo,
    /// The dictionary file cannot be read or written.
    #[error(transparent)]
    Write(#[from] Box<ConfigError>),
}
