//! State of the terminal frontend, and how keys and strokes change it.

#[cfg(test)]
pub(crate) mod test;

use std::{
    collections::VecDeque,
    io,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use jiff::{ZonedDateTime, civil::Time};
use qlover::{
    Engine, EngineCommand, EngineRequest, EntryField,
    cli::Args,
    config::{
        Config, ConfigError, DEFAULT_PLUGIN_URL, DictionaryConfig, DictionarySource, Setting,
        Setup, SpacePlacement, SystemSource,
        plugin::{
            PluginCommand,
            child::{self, CommandError, RunCommand},
        },
        portable::{self, OtherPlace},
        rename_failure,
    },
    hidapi::HidApi,
    input::{
        self, ConnectError, DeviceInfo, DeviceRow, DeviceStatus, Health, Machine, chord::ChordMode,
    },
    model::{
        board::{Board, BoardShape, key_places},
        entries::{EntryFilter, FoundEntry},
        keys::LetterWithSide,
        suggestions::Suggestion,
    },
    output::{self, Output},
    permission::{Permission, PermissionWatch},
    remote::Remote,
    session::{
        Change, EntryError, Session, SystemKeymaps, Update,
        history::{History, Step},
    },
    state::AppState,
};
use ratatui::{
    crossterm::event::{
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
        MouseEventKind,
    },
    layout::{Position, Rect},
};

/// Time between attempts to connect to a device.
const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);

/// Number of lines kept in each tab of the log.
const LOG_CAPACITY: usize = 1000;

/// Most entries that the list of them shows at once.
pub(crate) const ENTRIES_SHOWN: usize = 10;

/// Line of the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entry {
    /// Stroke with the edits it made.
    Stroke {
        /// Stroke in steno notation.
        stroke: String,
        /// Stroke as a line of Plover's paper tape.
        paper: String,
        /// Summary of the edits.
        output: String,
    },
    /// Chord that is not a stroke.
    NotTranslated(String),
    /// Message of the frontend.
    Message(String),
    /// Something failed.
    Error(String),
}

/// Tab of the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogTab {
    /// Chords, as strokes or not.
    Strokes,
    /// What changed and what failed.
    Messages,
}

/// Something on the screen that a click or the selection acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// Does what a key does.
    Key(KeyCode),
    /// Does what a letter with control does.
    Control(char),
    /// Does what a letter does while no window is open.
    Command(char),
    /// Lists the profiles.
    Profile,
    /// Enables or disables steno.
    Steno,
    /// Lists the devices.
    Status,
    /// Lists the dictionaries to change them, with one selected.
    Dictionary(usize),
    /// Enables or disables a dictionary.
    ToggleDictionary(usize),
    /// Shows a tab of the log.
    Log(LogTab),
    /// Switches between steno notation and the paper tape.
    PaperTape,
    /// Saves the strokes to a file.
    SaveStrokes,
    /// Selects a row of the open window, or acts on it if it is selected.
    Row(usize),
    /// Types into a field of the open window.
    Field(EntryField),
    /// Covers what is under the open window.
    Window,
}

/// Text being typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Input {
    /// Text typed so far.
    pub text: String,
    /// Whether all of the text is selected, so that typing replaces it.
    pub selected: bool,
}

impl Input {
    /// Creates an [`Input`] with a text, which typing replaces.
    fn selected(text: String) -> Self {
        Self {
            selected: !text.is_empty(),
            text,
        }
    }

    /// Creates an [`Input`] with a text, which typing adds to.
    fn unselected(text: String) -> Self {
        Self {
            text,
            selected: false,
        }
    }

    /// Edits the text by a key, if it is one that types or erases.
    fn key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(c) => {
                if self.selected {
                    self.text.clear();
                }
                self.text.push(c);
            }
            KeyCode::Backspace if self.selected => self.text.clear(),
            KeyCode::Backspace => {
                self.text.pop();
            }
            _ => return,
        }
        self.selected = false;
    }
}

/// Returns whether a key moves the selected row of a list instead of the selection, and whether it
/// goes down, or `None` for another key.
fn row_step(key: KeyEvent) -> Option<(bool, bool)> {
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    // Terminals that do not report shift with arrows still have the letters.
    match key.code {
        KeyCode::Up => Some((shift, false)),
        KeyCode::Down => Some((shift, true)),
        KeyCode::Char('k') => Some((false, false)),
        KeyCode::Char('j') => Some((false, true)),
        KeyCode::Char('K') => Some((true, false)),
        KeyCode::Char('J') => Some((true, true)),
        _ => None,
    }
}

/// Returns the other field of an entry.
fn other(field: EntryField) -> EntryField {
    match field {
        EntryField::Outline => EntryField::Text,
        EntryField::Text => EntryField::Outline,
    }
}

/// Entries of the dictionaries that start with what the user typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EntryList {
    /// Dictionary whose entries to list, or `None` for those of all.
    pub dictionary: Option<DictionarySource>,
    /// Start of the outlines.
    pub outline: Input,
    /// Start of the texts.
    pub text: Input,
    /// Field that strokes and keys type into.
    pub field: EntryField,
    /// Entries found, all of those of one dictionary, or the first ones of all dictionaries up to
    /// [`ENTRIES_SHOWN`].
    pub found: Vec<FoundEntry>,
    /// Number of entries found.
    pub count: usize,
    /// Position of the selected entry.
    pub selected: usize,
}

impl EntryList {
    /// Returns what the user typed.
    pub(crate) fn filter(&self) -> EntryFilter {
        EntryFilter {
            outline: self.outline.text.clone(),
            text: self.text.text.clone(),
        }
    }
}

/// Row of the list of plugins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PluginRow {
    /// Plugin that is not valid, or a folder of plugins that cannot be read.
    Broken {
        /// Folder of the plugin, if it is one.
        dir: Option<PathBuf>,
        /// What is wrong with it.
        error: String,
    },
    /// Valid plugin.
    Plugin {
        /// Folder of the plugin.
        dir: PathBuf,
        /// Names of its systems and dictionaries.
        has: String,
    },
    /// Optional source of the plugin above.
    Source {
        /// Folder of the plugin.
        dir: PathBuf,
        /// Name of the source.
        name: String,
        /// What it is for, if the plugin tells.
        description: String,
        /// Whether it is there.
        fetched: bool,
    },
}

impl PluginRow {
    /// Returns the folder of the plugin.
    pub(crate) fn dir(&self) -> Option<&Path> {
        match self {
            Self::Broken { dir, .. } => dir.as_deref(),
            Self::Plugin { dir, .. } | Self::Source { dir, .. } => Some(dir),
        }
    }
}

/// Returns the name of a folder, which is that of the plugin in it.
pub(crate) fn folder_name(dir: &Path) -> String {
    let name = dir.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// What a command on plugins tells.
enum Told {
    /// It printed a line.
    Line(String),
    /// It ended.
    Done(Result<(), CommandError>),
}

/// Command on plugins that runs in another thread.
struct Running {
    /// Command, as [`child::run_command`] takes it.
    command: &'static str,
    /// Name of the plugin or source that it is on, or `all plugins`.
    name: String,
    /// Receives what it tells.
    told: mpsc::Receiver<Told>,
}

/// Keys of a kind of device, with the steno keys that they press in a system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyList {
    /// Keymaps of the system.
    pub keymaps: SystemKeymaps,
    /// Kind of device that has the keys.
    pub machine: Machine,
    /// Position of the selected key.
    pub selected: usize,
}

impl KeyList {
    /// Returns the bits of the keys with their names, in the order of their places.
    pub(crate) fn keys(&self) -> Vec<(usize, String)> {
        let mut places = key_places(self.machine);
        places.sort_by_key(|(_, place)| (place.y, place.x));
        let bits = places.into_iter().map(|(bit, _)| bit);
        bits.filter_map(|bit| Some((bit, self.machine.key_name(bit)?)))
            .collect()
    }

    /// Returns what a key can press: nothing, or a steno key of the system.
    pub(crate) fn choices(&self) -> Vec<Option<LetterWithSide>> {
        let steno_keys = self.keymaps.layout().keys.iter().copied();
        [None].into_iter().chain(steno_keys.map(Some)).collect()
    }
}

/// Returns the name of what a key of a device presses.
pub(crate) fn pressed_name(key: Option<LetterWithSide>) -> String {
    key.map_or_else(|| "nothing".to_owned(), |key| key.to_string())
}

/// Window over the log, which takes the keys while it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Window {
    /// Lists the keys.
    Help,
    /// Looks up the outlines of a text, as Plover's lookup window, or the text of an outline.
    Lookup {
        /// Outline to look up.
        outline: Input,
        /// Text to look up.
        text: Input,
        /// Field that strokes and keys type into, and that is looked up.
        field: EntryField,
    },
    /// Adds an entry to a dictionary, as Plover's add-translation window.
    AddTranslation {
        /// Outline of the entry.
        outline: Input,
        /// Text of the entry.
        text: Input,
        /// Field that strokes and keys type into.
        field: EntryField,
        /// Position of the dictionary among the [`writable`](Session::writable) ones.
        target: usize,
    },
    /// Finds entries to change them, as Plover's dictionary editor.
    Entries(EntryList),
    /// Changes an entry, the selected one of the list to go back to.
    EditEntry {
        /// List that the entry was picked from.
        list: EntryList,
        /// New outline.
        outline: Input,
        /// New text.
        text: Input,
        /// Field that strokes and keys type into.
        field: EntryField,
    },
    /// Lists the dictionaries to change them.
    Dictionaries {
        /// Index of the selected dictionary.
        selected: usize,
    },
    /// Lists the settings of the profile to change them.
    Settings {
        /// Position of the selected setting.
        selected: usize,
    },
    /// Lists the values of a setting to pick one.
    Choices {
        /// The setting with each value.
        choices: Vec<Setting>,
        /// Position of the selected value.
        selected: usize,
        /// Whether it was opened from the settings, to go back to them.
        from_settings: bool,
    },
    /// Lists the profiles to switch to one.
    Profiles {
        /// Position of the selected profile.
        selected: usize,
    },
    /// Asks for the name of a profile to add.
    NewProfile {
        /// Name typed so far.
        name: Input,
        /// Whether it is a copy of the profile in use, instead of having the default settings.
        copy: bool,
    },
    /// Asks for another name of a profile.
    RenameProfile {
        /// Name of the profile.
        profile: String,
        /// Name typed so far.
        name: Input,
    },
    /// Asks to confirm removing a profile, by its name.
    RemoveProfile(String),
    /// Lists the devices, to turn them on and off.
    Devices {
        /// Position of the selected row of [`input::rows`].
        selected: usize,
    },
    /// Lists the keys of a kind of device to change what they press.
    Keymap(KeyList),
    /// Lists what the selected key of a kind of device can press.
    PickKey {
        /// List to go back to.
        list: KeyList,
        /// Position of the selected steno key among the [`choices`](KeyList::choices).
        selected: usize,
    },
    /// Asks to confirm giving up the changes of a keymap.
    ResetKeymap(KeyList),
    /// Lists the plugins to change them.
    Plugins {
        /// Position of the selected row of [`App::plugin_rows`].
        selected: usize,
    },
    /// Asks for the URL of a plugin to install.
    InstallPlugin(Input),
    /// Asks to confirm replacing a plugin with a new copy.
    ReplacePlugin {
        /// Folder of the plugin.
        dir: PathBuf,
        /// URL to install from, or the name of the plugin to clone it from where it came from.
        target: String,
    },
    /// Asks to confirm uninstalling the plugin of a folder.
    UninstallPlugin(PathBuf),
    /// Offers a new user to install the first system, and to choose where everything is kept.
    Welcome,
    /// Asks for a dictionary to add.
    AddDictionary {
        /// Path or name typed so far.
        source: Input,
        /// Index that it goes to.
        at: usize,
    },
    /// Asks for another name of the file of a dictionary.
    RenameDictionary {
        /// The dictionary.
        dictionary: DictionarySource,
        /// Name typed so far, without the extension.
        name: Input,
    },
    /// Asks for a configuration directory.
    ConfigDir(Input),
}

/// Appends a line, dropping the oldest past [`LOG_CAPACITY`].
fn push_line<T>(lines: &mut VecDeque<T>, line: T) {
    if lines.len() == LOG_CAPACITY {
        lines.pop_front();
    }
    lines.push_back(line);
}

/// Returns the value after or before one in a list, going around, or the first if it is not there.
fn cycle<T: Clone + PartialEq>(all: &[T], current: &T, up: bool) -> T {
    let next = all.iter().position(|a| a == current).map_or(0, |i| {
        let step = if up { 1 } else { all.len() - 1 };
        (i + step) % all.len()
    });
    all[next].clone()
}

/// Returns a setting with each of its values, given the systems to pick from, or nothing if it is a
/// switch or a number.
fn choices(setting: &Setting, systems: &[SystemSource]) -> Vec<Setting> {
    match setting {
        Setting::System(_) => {
            let systems = systems.iter().cloned();
            systems.map(Setting::System).collect()
        }
        Setting::KeyboardLayout(layout) => {
            let layouts = Setting::keyboard_layouts(layout.as_deref());
            layouts.into_iter().map(Setting::KeyboardLayout).collect()
        }
        Setting::Board(_) => BoardShape::ALL.map(Setting::Board).to_vec(),
        Setting::ChordMode(_) => ChordMode::ALL.map(Setting::ChordMode).to_vec(),
        _ => Vec::new(),
    }
}

/// Returns the next or previous value of a setting, given the systems to pick from. Switches and
/// choices go around.
fn step(setting: Setting, up: bool, systems: &[SystemSource]) -> Setting {
    let number = |n: u64, size: u64| {
        if up {
            (n / size + 1) * size
        } else {
            (n.saturating_sub(1) / size) * size
        }
    };
    match setting {
        Setting::System(_)
        | Setting::KeyboardLayout(_)
        | Setting::Board(_)
        | Setting::ChordMode(_) => cycle(&choices(&setting, systems), &setting, up),
        Setting::SpacePlacement(placement) => Setting::SpacePlacement(match placement {
            SpacePlacement::Before => SpacePlacement::After,
            SpacePlacement::After => SpacePlacement::Before,
        }),
        Setting::PloverHid(on) => Setting::PloverHid(!on),
        Setting::GeminiPr(on) => Setting::GeminiPr(!on),
        Setting::Keyboard(on) => Setting::Keyboard(!on),
        Setting::StartCapitalized(on) => Setting::StartCapitalized(!on),
        Setting::StartAttached(on) => Setting::StartAttached(!on),
        Setting::UnicodeInput(on) => Setting::UnicodeInput(!on),
        Setting::DoubleTapRepeat(on) => Setting::DoubleTapRepeat(!on),
        Setting::RepeatDelayMs(ms) => Setting::RepeatDelayMs(number(ms, 10)),
        Setting::RepeatIntervalMs(ms) => Setting::RepeatIntervalMs(number(ms, 5)),
        Setting::UndoLevels(levels) => {
            let levels = usize::try_from(number(levels.get() as u64, 10)).unwrap_or(usize::MAX);
            Setting::UndoLevels(NonZeroUsize::new(levels).unwrap_or(NonZeroUsize::MIN))
        }
        Setting::KeyDelayMs(ms) => Setting::KeyDelayMs(number(ms, 1)),
        Setting::LogStrokes(on) => Setting::LogStrokes(!on),
        Setting::LogTranslations(on) => Setting::LogTranslations(!on),
    }
}

/// State of the terminal frontend.
pub(crate) struct App {
    /// Engine that reads the device.
    pub engine: Engine,
    /// Configuration, profile and dictionaries in use.
    pub session: Session,
    /// What outlasts the run, or `None` if nothing does, as in tests.
    state: Option<AppState>,
    /// Backend that types into the focused application, or `None` if there is none.
    pub output: Option<Box<dyn Output>>,
    /// Tells the permission that typing lacks.
    pub permissions: PermissionWatch,
    /// Missing permissions whose advice the user hid.
    hidden_permissions: Vec<Permission>,
    /// Commands sent from outside, or `None` if none can be.
    pub remote: Option<Remote>,
    /// Devices that are plugged in or to be read, which none are before the engine looks for them.
    pub devices: Vec<DeviceStatus>,
    /// Time when the engine last looked for devices, or `None` for it to do so at once.
    last_search: Option<Instant>,
    /// Chords made, oldest first.
    pub chords: VecDeque<Entry>,
    /// Messages and errors with the time of each, oldest first.
    pub messages: VecDeque<(Time, Entry)>,
    /// Tab of the log that shows.
    pub log_tab: LogTab,
    /// Number of errors since the messages last showed.
    pub unread_errors: usize,
    /// Number of strokes made.
    pub strokes: usize,
    /// Keys of the system as drawn.
    pub board: Board,
    /// Last stroke as a line of Plover's paper tape, which tells the keys pressed.
    pub paper: String,
    /// Last stroke with its translation, if any.
    pub last_stroke: Option<(String, String)>,
    /// Outlines of the last words.
    pub suggestions: Vec<Suggestion>,
    /// Whether strokes show as Plover's paper tape instead of steno notation.
    pub paper_tape: bool,
    /// Whether the outlines of the last words show.
    pub show_suggestions: bool,
    /// Open window, if any.
    pub window: Option<Window>,
    /// Why what the user did last in the open window failed, if it did.
    pub problem: Option<String>,
    /// Changes of the dictionaries to undo and to do again.
    history: History,
    /// What is on the screen to act on, with its place. What covers another comes later.
    pub targets: Vec<(Rect, Target)>,
    /// What the keys selected while no window is open, if anything.
    pub focus: Option<Target>,
    /// Command on plugins that runs, if any.
    running: Option<Running>,
    /// Runs a command on plugins. Tests replace it.
    pub run_plugin_command: RunCommand,
    /// Returns the folder for the plugin of a URL if something is there. Tests replace it.
    pub taken_dir: fn(&str) -> Option<PathBuf>,
    /// Whether qlover is portable, or `None` if a new user cannot choose.
    pub portable: Option<bool>,
    /// Makes qlover portable or not, and returns the configuration directory from then on. Tests
    /// replace it.
    pub switch_portable: fn(bool) -> io::Result<PathBuf>,
    /// Returns the folders that qlover keeps everything in if it is portable or not. Tests replace
    /// it.
    pub portable_folders: fn(bool) -> Vec<PathBuf>,
    /// Whether the user quit.
    pub quit: bool,
}

impl App {
    /// Creates an [`App`] with no device connected and no backend to type with.
    pub(crate) fn new(setup: Setup) -> Self {
        let (session, start) = Session::new(setup);
        Self {
            engine: start.engine(),
            board: session.board(),
            session,
            state: None,
            output: None,
            permissions: PermissionWatch::default(),
            hidden_permissions: Vec::new(),
            remote: None,
            devices: Vec::new(),
            last_search: None,
            chords: VecDeque::new(),
            messages: VecDeque::new(),
            log_tab: LogTab::Strokes,
            unread_errors: 0,
            strokes: 0,
            paper: String::new(),
            last_stroke: None,
            suggestions: Vec::new(),
            paper_tape: false,
            show_suggestions: true,
            window: None,
            problem: None,
            history: History::default(),
            targets: Vec::new(),
            focus: None,
            running: None,
            run_plugin_command: child::run_command,
            taken_dir: PluginCommand::taken_dir,
            portable: None,
            switch_portable: portable::switch,
            portable_folders: portable::folders,
            quit: false,
        }
    }

    /// Tells which version of qlover started, in the messages.
    pub(crate) fn greet(&mut self) {
        self.push(Entry::Message(format!("{} started", Args::TITLE)));
    }

    /// Shows the problems of what qlover starts with or reads again, if any.
    pub(crate) fn report(&mut self, problems: Vec<Arc<ConfigError>>) {
        if !problems.is_empty() {
            self.log_tab = LogTab::Messages;
        }
        for problem in problems {
            self.fail("profile not fully loaded", problem);
        }
    }

    /// Takes in an event of the terminal, and returns whether it may have changed something.
    pub(crate) fn event(&mut self, event: &Event) -> bool {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.key(*key),
            Event::Mouse(mouse) => return self.mouse(*mouse),
            Event::Resize(..) => {}
            _ => return false,
        }
        true
    }

    /// Changes the state by the mouse, and returns whether it did something.
    fn mouse(&mut self, mouse: MouseEvent) -> bool {
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let at = Position::new(mouse.column, mouse.row);
                let hit = self.targets.iter().rfind(|(area, _)| area.contains(at));
                let Some(&(_, target)) = hit else {
                    return false;
                };
                self.activate(target);
                true
            }
            MouseEventKind::ScrollUp if self.has_rows() => {
                self.activate(Target::Key(KeyCode::Up));
                true
            }
            MouseEventKind::ScrollDown if self.has_rows() => {
                self.activate(Target::Key(KeyCode::Down));
                true
            }
            _ => false,
        }
    }

    /// Changes the state by a key of the terminal.
    pub(crate) fn key(&mut self, key: KeyEvent) {
        self.problem = None;
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c') => self.quit = true,
                KeyCode::Char('o') => self.toggle_steno(),
                KeyCode::Char('x') => self.remove_entry(),
                KeyCode::Char('z') => self.edit_again(false),
                KeyCode::Char('y') => self.edit_again(true),
                _ => {}
            }
            return;
        }
        if self.window.is_some() {
            self.window_key(key);
            return;
        }
        match key.code {
            KeyCode::Tab
            | KeyCode::BackTab
            | KeyCode::Up
            | KeyCode::Down
            | KeyCode::Left
            | KeyCode::Right => self.move_focus(key.code),
            KeyCode::Enter | KeyCode::Char(' ') => {
                // What was selected may be gone from the screen since.
                let shown = |t: &Target| self.targets.iter().any(|shown| shown.1 == *t);
                if let Some(target) = self.focus.filter(shown) {
                    self.activate(target);
                }
            }
            KeyCode::Esc if self.focus.is_some() => self.focus = None,
            _ => self.main_key(key),
        }
    }

    /// Returns the position of the selected row of the open window, if it has one.
    pub(crate) fn selected(&self) -> Option<usize> {
        match self.window.as_ref()? {
            Window::Entries(list) => Some(list.selected),
            Window::Keymap(list) => Some(list.selected),
            Window::Dictionaries { selected }
            | Window::PickKey { selected, .. }
            | Window::Plugins { selected }
            | Window::Settings { selected }
            | Window::Choices { selected, .. }
            | Window::Profiles { selected }
            | Window::Devices { selected } => Some(*selected),
            Window::AddDictionary { source, .. } => {
                let unused = self.session.unused_dictionaries();
                unused.iter().position(|name| *name == source.text)
            }
            _ => None,
        }
    }

    /// Returns whether the open window has rows to select.
    fn has_rows(&self) -> bool {
        self.selected().is_some() || matches!(self.window, Some(Window::AddDictionary { .. }))
    }

    /// Selects a row of the open window.
    fn select(&mut self, row: usize) {
        match &mut self.window {
            Some(Window::Entries(list)) => list.selected = row,
            Some(Window::Keymap(list)) => list.selected = row,
            Some(
                Window::Dictionaries { selected }
                | Window::PickKey { selected, .. }
                | Window::Plugins { selected }
                | Window::Settings { selected }
                | Window::Choices { selected, .. }
                | Window::Profiles { selected }
                | Window::Devices { selected },
            ) => *selected = row,
            Some(Window::AddDictionary { source, .. }) => {
                if let Some(name) = self.session.unused_dictionaries().into_iter().nth(row) {
                    *source = Input::selected(name);
                }
            }
            _ => {}
        }
    }

    /// Does what something on the screen is for.
    pub(crate) fn activate(&mut self, target: Target) {
        self.problem = None;
        let press = |code| KeyEvent::new(code, KeyModifiers::NONE);
        match target {
            Target::Key(code) => self.key(press(code)),
            Target::Control(c) => {
                self.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
            }
            Target::Command(c) => {
                if self.window == Some(Window::Help) {
                    self.close();
                }
                self.main_key(press(KeyCode::Char(c)));
            }
            Target::Profile => self.open_profiles(),
            Target::Steno => self.toggle_steno(),
            Target::Status => self.open(Window::Devices { selected: 0 }),
            Target::Dictionary(selected) => self.open(Window::Dictionaries { selected }),
            Target::ToggleDictionary(index) => {
                if let Some(Window::Dictionaries { selected }) = &mut self.window {
                    *selected = index;
                }
                self.toggle_dictionary(index);
            }
            Target::Log(tab) => self.show_log(tab),
            Target::PaperTape => self.paper_tape = !self.paper_tape,
            Target::SaveStrokes => self.save_paper_tape(),
            Target::Row(row) if self.selected() == Some(row) => self.key(press(KeyCode::Enter)),
            Target::Row(row) => self.select(row),
            Target::Field(to) => {
                let field = match &self.window {
                    Some(Window::Entries(list)) => list.field,
                    Some(
                        Window::Lookup { field, .. }
                        | Window::AddTranslation { field, .. }
                        | Window::EditEntry { field, .. },
                    ) => *field,
                    _ => return,
                };
                if field != to {
                    self.key(press(KeyCode::Tab));
                }
            }
            Target::Window => {}
        }
    }

    /// Selects what comes next on the screen in the direction of a key.
    fn move_focus(&mut self, code: KeyCode) {
        let targets = &self.targets;
        let Some(last) = targets.len().checked_sub(1) else {
            return;
        };
        let current = targets.iter().position(|t| Some(t.1) == self.focus);
        let next = match (current, code) {
            (None, KeyCode::BackTab) => last,
            (None, _) => 0,
            (Some(i), KeyCode::Tab) => (i + 1) % targets.len(),
            (Some(i), KeyCode::BackTab) => i.checked_sub(1).unwrap_or(last),
            (Some(i), _) => {
                let from = targets[i].0;
                let ahead = targets
                    .iter()
                    .enumerate()
                    .filter(|(_, (to, _))| match code {
                        KeyCode::Up => to.y < from.y,
                        KeyCode::Down => to.y > from.y,
                        KeyCode::Left => to.y == from.y && to.x < from.x,
                        _ => to.y == from.y && to.x > from.x,
                    });
                let nearest =
                    ahead.min_by_key(|(_, (to, _))| (to.y.abs_diff(from.y), to.x.abs_diff(from.x)));
                nearest.map_or(i, |(next, _)| next)
            }
        };
        self.focus = Some(targets[next].1);
    }

    /// Changes the state by a key while no window is open.
    fn main_key(&mut self, key: KeyEvent) {
        // The keyboard as a steno machine only lets letters through with a modifier.
        let code = match key.code {
            KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
            code => code,
        };
        match code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('?' | 'h') => self.open(Window::Help),
            KeyCode::Char('l') => self.open_lookup(),
            KeyCode::Char('a') => self.open_add_translation(),
            KeyCode::Char('f') => self.open(Window::Entries(EntryList {
                field: EntryField::Text,
                ..EntryList::default()
            })),
            KeyCode::Char('d') => self.open(Window::Dictionaries { selected: 0 }),
            KeyCode::Char('e') => self.open(Window::Settings { selected: 0 }),
            KeyCode::Char('p') => self.open_profiles(),
            KeyCode::Char('k') => self.open_keymap(),
            KeyCode::Char('u') => self.open(Window::Plugins { selected: 0 }),
            KeyCode::Char('i') => self.open(Window::Devices { selected: 0 }),
            KeyCode::Char('c') => self.open_config_dir(),
            KeyCode::Char('g') => self.toggle_permissions(),
            KeyCode::Char('m') => {
                self.step_setting(&Setting::ChordMode(self.session.chord_mode()), true)
            }
            KeyCode::Char('o') => self.toggle_steno(),
            KeyCode::Char('t') => self.paper_tape = !self.paper_tape,
            KeyCode::Char('v') => self.show_log(match self.log_tab {
                LogTab::Strokes => LogTab::Messages,
                LogTab::Messages => LogTab::Strokes,
            }),
            KeyCode::Char('w') => self.save_paper_tape(),
            KeyCode::Char('s') => self.show_suggestions = !self.show_suggestions,
            _ => {}
        }
    }

    /// Opens a window, giving its field the focus of the engine if it has one.
    fn open(&mut self, window: Window) {
        let field = match &window {
            Window::Lookup { field, .. }
            | Window::AddTranslation { field, .. }
            | Window::EditEntry { field, .. } => Some(*field),
            Window::Entries(list) => Some(list.field),
            _ => None,
        };
        self.engine.focus_entry(field);
        self.window = Some(window);
    }

    /// Goes on with the state of the last run, which [`save_state`](Self::save_state) saves.
    pub(crate) fn restore(&mut self, state: AppState) {
        self.engine.set_output(state.steno());
        if !state.steno() {
            self.push(Entry::Message("steno disabled".to_owned()));
        }
        self.state = Some(state);
    }

    /// Saves what the next run goes on with, if it changed.
    pub(crate) fn save_state(&mut self) {
        let steno = self.engine.output_enabled();
        if let Some(Err(e)) = self.state.as_mut().map(|s| s.set_steno(steno)) {
            self.fail("state not saved", e);
        }
    }

    /// Enables or disables steno.
    fn toggle_steno(&mut self) {
        self.engine.toggle_output();
        let enabled = self.engine.output_enabled();
        let state = if enabled { "enabled" } else { "disabled" };
        self.push(Entry::Message(format!("steno {state}")));
    }

    /// Shows a tab of the log.
    fn show_log(&mut self, tab: LogTab) {
        self.log_tab = tab;
        if tab == LogTab::Messages {
            self.unread_errors = 0;
        }
    }

    /// Lists the values of a setting, with its own selected. Returns whether it has a list.
    fn open_choices(&mut self, setting: &Setting, from_settings: bool) -> bool {
        let choices = choices(setting, &self.session.systems());
        if choices.is_empty() {
            return false;
        }
        let selected = choices.iter().position(|c| c == setting).unwrap_or(0);
        self.open(Window::Choices {
            choices,
            selected,
            from_settings,
        });
        true
    }

    /// Lists the settings, with one selected whatever its value.
    fn open_settings_at(&mut self, setting: &Setting) {
        let same = |s: &Setting| std::mem::discriminant(s) == std::mem::discriminant(setting);
        let selected = self.session.settings().iter().position(same).unwrap_or(0);
        self.open(Window::Settings { selected });
    }

    /// Opens an empty lookup window.
    fn open_lookup(&mut self) {
        self.open(Window::Lookup {
            outline: Input::default(),
            text: Input::default(),
            field: EntryField::Text,
        });
    }

    /// Opens the add-translation window with the last stroke or word filled in.
    fn open_add_translation(&mut self) {
        self.engine.focus_entry(None);
        let mut outline = Input::default();
        let mut text = Input::default();
        match self.engine.last_entry() {
            Some((EntryField::Outline, last)) => outline = Input::selected(last),
            Some((EntryField::Text, last)) => text = Input::selected(last),
            None => {}
        }
        // The one filled in leaves the other to type.
        let field = if outline.text.is_empty() && !text.text.is_empty() {
            EntryField::Outline
        } else {
            EntryField::Text
        };
        self.open(Window::AddTranslation {
            outline,
            text,
            field,
            target: 0,
        });
    }

    /// Saves the strokes of the log to a file as they show.
    fn save_paper_tape(&mut self) {
        let lines = self.chords.iter().filter_map(|entry| match entry {
            Entry::Stroke { stroke, paper, .. } => {
                Some(if self.paper_tape { paper } else { stroke }.as_str())
            }
            _ => None,
        });
        match self.session.save_paper_tape(lines) {
            Ok(message) => self.push(Entry::Message(message)),
            Err(e) => self.fail("strokes not saved", e),
        }
        self.show_log(LogTab::Messages);
    }

    /// Opens the list of profiles, with the one in use selected.
    fn open_profiles(&mut self) {
        let names = self.session.config().profile_names();
        let current = self.session.profile_name();
        let selected = names.iter().position(|n| *n == current).unwrap_or(0);
        self.open(Window::Profiles { selected });
    }

    /// Asks for a configuration directory, starting from the current one.
    fn open_config_dir(&mut self) {
        let dir = self.session.config().dir().display().to_string();
        self.open(Window::ConfigDir(Input::unselected(dir)));
    }

    /// Closes the window, giving the focus back to the text typed before.
    fn close(&mut self) {
        self.engine.focus_entry(None);
        self.window = None;
    }

    /// Changes the open window by a key.
    fn window_key(&mut self, key: KeyEvent) {
        let code = key.code;
        if code == KeyCode::Esc {
            match self.window.take() {
                Some(Window::EditEntry { list, .. }) => self.list_entries(list),
                Some(
                    Window::InstallPlugin(_)
                    | Window::ReplacePlugin { .. }
                    | Window::UninstallPlugin(_),
                ) => self.open(Window::Plugins { selected: 0 }),
                Some(Window::Welcome) => self.dismiss_welcome(),
                Some(Window::PickKey { list, .. } | Window::ResetKeymap(list)) => {
                    self.open(Window::Keymap(list));
                }
                Some(Window::Choices {
                    choices,
                    from_settings: true,
                    ..
                }) => self.open_settings_at(&choices[0]),
                Some(Window::Entries(EntryList {
                    dictionary: Some(dictionary),
                    ..
                }))
                | Some(Window::RenameDictionary { dictionary, .. }) => {
                    self.open_dictionaries_at(&dictionary);
                }
                Some(Window::AddDictionary { at, .. }) => {
                    let last = self.session.dictionaries().len().saturating_sub(1);
                    self.open(Window::Dictionaries {
                        selected: at.min(last),
                    });
                }
                Some(
                    Window::NewProfile { .. }
                    | Window::RenameProfile { .. }
                    | Window::RemoveProfile(_),
                ) => self.open_profiles(),
                _ => self.close(),
            }
            return;
        }
        let writable = self.session.writable().len();
        let Some(window) = &mut self.window else {
            return;
        };
        match window {
            Window::Help => self.close(),
            Window::Entries(_) => self.entries_key(code),
            Window::EditEntry { .. } => self.edit_entry_key(code),
            Window::Keymap(_) => self.keymap_key(code),
            Window::Plugins { selected } => {
                let selected = *selected;
                self.plugins_key(code, selected);
            }
            Window::InstallPlugin(url) if code == KeyCode::Enter => {
                let target = url.text.trim().to_owned();
                if target.is_empty() {
                    self.open(Window::Plugins { selected: 0 });
                } else if let Some(dir) = (self.taken_dir)(&target) {
                    self.open(Window::ReplacePlugin { dir, target });
                } else {
                    self.run_on_plugins("install", target, None);
                }
            }
            Window::ReplacePlugin { target, .. } if code == KeyCode::Enter => {
                let target = target.clone();
                self.run_on_plugins("reinstall", target, None);
            }
            Window::UninstallPlugin(dir) if code == KeyCode::Enter => {
                let name = folder_name(dir);
                self.run_on_plugins("uninstall", name, None);
            }
            Window::Welcome => match code {
                KeyCode::Enter => {
                    self.run_on_plugins("install", DEFAULT_PLUGIN_URL.to_owned(), None);
                }
                KeyCode::Up | KeyCode::Char('k') => self.set_portable(false),
                KeyCode::Down | KeyCode::Char('j') => self.set_portable(true),
                _ => {}
            },
            Window::ReplacePlugin { .. } | Window::UninstallPlugin(_) => {}
            Window::PickKey { list, selected } => {
                let choices = list.choices();
                match code {
                    KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => {
                        *selected = (*selected + 1).min(choices.len() - 1);
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        let (list, key) = (list.clone(), choices[*selected]);
                        self.set_key(list, key);
                    }
                    KeyCode::Char('q') => self.close(),
                    _ => {}
                }
            }
            Window::ResetKeymap(list) if code == KeyCode::Enter => {
                let list = list.clone();
                self.reset_keymap(list);
            }
            Window::ResetKeymap(_) => {}
            Window::Dictionaries { selected } => {
                let selected = *selected;
                self.dictionaries_key(key, selected);
            }
            Window::Settings { selected } => {
                let settings = self.session.settings();
                let last = settings.len() - 1;
                match code {
                    KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => *selected = (*selected + 1).min(last),
                    KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Enter
                    | KeyCode::Char('-' | '+' | ' ') => {
                        let setting = settings[*selected].clone();
                        if !self.open_choices(&setting, true) {
                            let up = !matches!(code, KeyCode::Left | KeyCode::Char('-'));
                            self.step_setting(&setting, up);
                        }
                    }
                    KeyCode::Char('e' | 'q') => self.close(),
                    _ => {}
                }
            }
            Window::Choices {
                choices,
                selected,
                from_settings,
            } => match code {
                KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    *selected = (*selected + 1).min(choices.len() - 1);
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let choice = choices[*selected].clone();
                    let from_settings = *from_settings;
                    self.close();
                    if !self.session.settings().contains(&choice) {
                        self.set(choice.clone());
                    }
                    if from_settings {
                        self.open_settings_at(&choice);
                    }
                }
                KeyCode::Char('q') => self.close(),
                _ => {}
            },
            Window::Profiles { selected } => {
                let names = self.session.config().profile_names();
                if let Some((move_it, down)) = row_step(key) {
                    let from = *selected;
                    let to = if down {
                        (from + 1).min(names.len() - 1)
                    } else {
                        from.saturating_sub(1)
                    };
                    let name = names[from].to_owned();
                    if !move_it || (to != from && self.move_profile(&name, to)) {
                        self.window = Some(Window::Profiles { selected: to });
                    }
                    return;
                }
                match code {
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        let name = names[*selected].to_owned();
                        self.close();
                        let update = self.session.switch_profile(&name);
                        self.reload(update, &format!("profile {name}"));
                    }
                    KeyCode::Char('s') => self.save_default_profile(),
                    KeyCode::Char(c @ ('n' | 'c')) => self.open(Window::NewProfile {
                        name: Input::default(),
                        copy: c == 'c',
                    }),
                    KeyCode::Char('r') => {
                        let profile = names[*selected].to_owned();
                        let name = Input::unselected(profile.clone());
                        self.open(Window::RenameProfile { profile, name });
                    }
                    KeyCode::Char('x') | KeyCode::Delete => {
                        let name = names[*selected].to_owned();
                        self.open(Window::RemoveProfile(name));
                    }
                    KeyCode::Char('p' | 'q') => self.close(),
                    _ => {}
                }
            }
            Window::Devices { selected } => match code {
                KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let rows = input::rows(&self.devices, &self.session.inputs()).len();
                    *selected = (*selected + 1).min(rows.saturating_sub(1));
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let row = *selected;
                    self.toggle_device(row);
                }
                KeyCode::Char('i' | 'q') => self.close(),
                _ => {}
            },
            Window::NewProfile { name, copy } if code == KeyCode::Enter => {
                let (name, copy) = (std::mem::take(&mut name.text), *copy);
                self.close();
                let update = if copy {
                    self.session.copy_profile(&name)
                } else {
                    match self.session.add_profile(&name) {
                        Ok(()) => self.session.switch_profile(name.trim()),
                        Err(e) => Err(e),
                    }
                };
                self.reload(update, &format!("profile {}", name.trim()));
            }
            Window::RenameProfile { profile, name } if code == KeyCode::Enter => {
                let (profile, name) = (std::mem::take(profile), std::mem::take(&mut name.text));
                self.rename_profile(&profile, &name);
            }
            Window::RemoveProfile(name) if code == KeyCode::Enter => {
                let name = std::mem::take(name);
                self.close();
                self.remove_profile(&name);
            }
            Window::RemoveProfile(_) => {}
            Window::Lookup {
                outline,
                text,
                field,
            } => match (code, *field) {
                (KeyCode::Enter, _) => self.close(),
                (KeyCode::Tab | KeyCode::BackTab, from) => {
                    *field = other(from);
                    self.engine.focus_entry(Some(other(from)));
                }
                (_, EntryField::Outline) => outline.key(code),
                (_, EntryField::Text) => text.key(code),
            },
            Window::AddDictionary { source, .. } if matches!(code, KeyCode::Up | KeyCode::Down) => {
                let unused = self.session.unused_dictionaries();
                if !unused.is_empty() {
                    let text = cycle(&unused, &source.text, code == KeyCode::Down);
                    *source = Input::selected(text);
                }
            }
            Window::AddDictionary { source, at } if code == KeyCode::Enter => {
                let (path, at) = (source.text.trim().to_owned(), *at);
                if path.is_empty() {
                    self.window_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
                } else if self.insert_dictionary(at, &path) {
                    self.open(Window::Dictionaries { selected: at });
                }
            }
            Window::RenameDictionary { dictionary, name } if code == KeyCode::Enter => {
                let (dictionary, name) = (dictionary.clone(), name.text.clone());
                self.rename_dictionary(&dictionary, &name);
            }
            Window::ConfigDir(input) if code == KeyCode::Enter => {
                let dir = std::mem::take(&mut input.text);
                self.close();
                self.switch_config_dir(&dir);
            }
            Window::AddDictionary { source: input, .. }
            | Window::RenameDictionary { name: input, .. }
            | Window::InstallPlugin(input)
            | Window::ConfigDir(input)
            | Window::NewProfile { name: input, .. }
            | Window::RenameProfile { name: input, .. } => {
                input.key(code);
            }
            Window::AddTranslation {
                outline,
                text,
                field,
                target,
            } => match code {
                KeyCode::Tab | KeyCode::BackTab => {
                    *field = other(*field);
                    let field = *field;
                    self.engine.focus_entry(Some(field));
                }
                KeyCode::Down if writable > 0 => *target = (*target + 1) % writable,
                KeyCode::Up if writable > 0 => *target = (*target + writable - 1) % writable,
                KeyCode::Enter => {
                    let (outline, text) = (outline.text.clone(), text.text.clone());
                    let target = *target;
                    self.close();
                    self.save_entry(target, &outline, &text);
                }
                _ => match field {
                    EntryField::Outline => outline.key(code),
                    EntryField::Text => text.key(code),
                },
            },
        }
    }

    /// Offers to install the first system if there is none, unless the user dismissed that.
    pub(crate) fn welcome(&mut self) {
        let is_dismissed = self.state.as_ref().is_some_and(AppState::welcome_dismissed);
        if !is_dismissed && self.session.needs_default_plugin() {
            self.portable = portable::choice(self.session.config());
            self.open(Window::Welcome);
        }
    }

    /// Returns the place to keep the settings and plugins that is not in use.
    pub(crate) fn other_place(&self) -> OtherPlace {
        portable::other_place(self.portable, self.session.config())
    }

    /// Keeps the settings and plugins next to the program, or in the folders of the user, if the
    /// welcome lets the user choose.
    fn set_portable(&mut self, portable: bool) {
        // A plugin may be on its way into the other folder.
        let other = self.other_place();
        if self.running.is_some() || !other.available || other.portable != portable {
            return;
        }
        let dir = match (self.switch_portable)(portable) {
            Ok(dir) => dir,
            Err(e) => return self.fail("place of the settings not changed", e),
        };
        self.portable = Some(portable);
        if let (Some(state), Some(path)) = (&mut self.state, Config::default_state_path())
            && let Err(e) = state.move_to(path)
        {
            self.fail("state not saved", e);
        }
        match self.session.start_in(&dir) {
            Ok((update, problems)) => {
                self.reload(Ok(update), "configuration");
                self.report(problems);
                self.open(Window::Welcome);
            }
            Err(e) => self.reload(Err(e), "configuration"),
        }
    }

    /// Closes the welcome, also in later runs.
    fn dismiss_welcome(&mut self) {
        self.close();
        if let Some(Err(e)) = self.state.as_mut().map(AppState::dismiss_welcome) {
            self.fail("state not saved", e);
        }
    }

    /// Returns the plugins that are not valid and then the others, each with its optional sources
    /// below it.
    pub(crate) fn plugin_rows(&self) -> Vec<PluginRow> {
        let errors = self.session.plugin_errors().iter();
        let mut rows = errors
            .map(|e| PluginRow::Broken {
                dir: e.plugin_dir().map(Path::to_owned),
                error: e.describe(),
            })
            .collect::<Vec<_>>();
        let systems = self.session.systems();
        for plugin in self.session.plugins() {
            let is_ready = |name: &&str| {
                let name = format!("{}/{name}", plugin.name());
                systems.iter().any(|system| system.0 == Path::new(&name))
            };
            let ready = plugin.system_names().filter(is_ready);
            let has = ready.chain(plugin.dictionary_names()).collect::<Vec<_>>();
            rows.push(PluginRow::Plugin {
                dir: plugin.dir().to_owned(),
                has: has.join(", "),
            });
            rows.extend(plugin.optional_sources().map(|source| PluginRow::Source {
                dir: plugin.dir().to_owned(),
                name: source.name.to_owned(),
                description: source.description.unwrap_or_default().to_owned(),
                fetched: source.fetched,
            }));
        }
        rows
    }

    /// Returns the command that runs on plugins with what it is on, if any.
    pub(crate) fn plugin_command(&self) -> Option<(&'static str, &str)> {
        self.running.as_ref().map(|r| (r.command, r.name.as_str()))
    }

    /// Changes the plugins by a key, given the position of the selected row.
    fn plugins_key(&mut self, code: KeyCode, selected: usize) {
        let mut rows = self.plugin_rows();
        let select = |selected| Some(Window::Plugins { selected });
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.window = select(selected.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => {
                self.window = select((selected + 1).min(rows.len().saturating_sub(1)));
            }
            KeyCode::Char('a') => {
                // Most users start with it.
                let url = if self.session.has_default_plugin() {
                    String::new()
                } else {
                    DEFAULT_PLUGIN_URL.to_owned()
                };
                self.open(Window::InstallPlugin(Input::selected(url)));
            }
            KeyCode::Char('U') => self.run_on_plugins("update", String::new(), None),
            KeyCode::Char('l') => {
                let update = self.session.reload_plugins();
                self.reload_in_plugins(update);
            }
            KeyCode::Char('q') => self.close(),
            KeyCode::Char('u' | 'r' | 'x' | ' ') | KeyCode::Delete | KeyCode::Enter
                if selected < rows.len() =>
            {
                let row = rows.swap_remove(selected);
                self.plugin_key(code, row);
            }
            _ => {}
        }
    }

    /// Changes the plugin or the source of a row by a key.
    fn plugin_key(&mut self, code: KeyCode, row: PluginRow) {
        let Some(dir) = row.dir().map(Path::to_owned) else {
            return;
        };
        let name = folder_name(&dir);
        let dirs = self.session.config().plugins_dirs();
        if !dirs.iter().any(|d| d.can_change(&dir)) {
            let message = format!("not changed, {name}: only plugins in the default folder can");
            self.problem = Some(message);
            return;
        }
        match (code, row) {
            (KeyCode::Char('u'), _) => self.run_on_plugins("update", name, None),
            (KeyCode::Char('r'), _) => self.open(Window::ReplacePlugin { dir, target: name }),
            (KeyCode::Char('x') | KeyCode::Delete, _) => self.open(Window::UninstallPlugin(dir)),
            (_, PluginRow::Source { name, fetched, .. }) => {
                let command = if fetched { "unfetch" } else { "fetch" };
                self.run_on_plugins(command, dir.to_string_lossy().into_owned(), Some(name));
            }
            _ => {}
        }
    }

    /// Runs a command on plugins in another thread, as they are downloaded, and shows the plugins.
    /// One runs at a time.
    fn run_on_plugins(&mut self, command: &'static str, target: String, source: Option<String>) {
        let selected = match self.window {
            Some(Window::Plugins { selected }) => selected,
            _ => 0,
        };
        self.open(Window::Plugins { selected });
        if self.running.is_some() {
            self.problem = Some("busy with a plugin".to_owned());
            return;
        }
        let of_source = source.as_deref().unwrap_or_default();
        let line = format!("qlover plugin {command} {target} {of_source}");
        self.push(Entry::Message(line.trim_end().to_owned()));
        let name = match &source {
            Some(source) => source,
            None if target.is_empty() => "all plugins",
            None => PluginCommand::plugin_name(&target).unwrap_or(&target),
        };
        let name = name.to_owned();
        let (tell, told) = mpsc::channel();
        let run = self.run_plugin_command;
        thread::spawn(move || {
            // The user may have quit by now.
            let result = run(command, &target, source.as_deref(), &|line| {
                let _ = tell.send(Told::Line(line));
            });
            let _ = tell.send(Told::Done(result));
        });
        self.running = Some(Running {
            command,
            name,
            told,
        });
    }

    /// Logs what the command on plugins tells. Once it ends, reads the plugins again, or tells why
    /// it failed.
    pub(crate) fn follow_plugins(&mut self) {
        let result = loop {
            let Some(told) = self.running.as_ref().map(|r| r.told.try_recv()) else {
                return;
            };
            match told {
                Ok(Told::Line(line)) => self.push(Entry::Message(line)),
                Ok(Told::Done(result)) => break result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(e) => break Err(CommandError::Failed(e.to_string())),
            }
        };
        let Some(Running { command, name, .. }) = self.running.take() else {
            return;
        };
        let done = child::done(command);
        let failed = result.is_err();
        // An update that fails may have changed other plugins before, or a part of this one.
        if !failed || command == "update" {
            let update = self.session.reload_plugins();
            self.reload_in_plugins(update);
        }
        match result {
            Ok(()) => self.push(Entry::Message(format!("{done} {name}"))),
            Err(e) => self.fail(&format!("{name} not {done}"), e),
        }
    }

    /// Takes in the plugins that were read again, and shows them if they were on the screen.
    fn reload_in_plugins(&mut self, update: Result<Update, ConfigError>) {
        let selected = match self.window {
            Some(Window::Plugins { selected }) => Some(selected),
            _ => None,
        };
        self.reload(update, "plugins");
        if let Some(selected) = selected {
            let last = self.plugin_rows().len().saturating_sub(1);
            self.open(Window::Plugins {
                selected: selected.min(last),
            });
        }
    }

    /// Lists the keys of the first kind of device that is read, in the system of the profile, or in
    /// another one if that cannot be read.
    fn open_keymap(&mut self) {
        let keymaps = if self.session.has_system() {
            Some(self.session.keymaps().clone())
        } else {
            let systems = self.session.systems();
            systems.iter().find_map(|s| self.session.keymaps_of(s).ok())
        };
        let Some(keymaps) = keymaps else {
            self.error("no keymap: it needs a system".to_owned());
            self.show_log(LogTab::Messages);
            return;
        };
        let inputs = self.session.inputs();
        let machine = Machine::ALL.into_iter().find(|m| inputs.has_machine(*m));
        self.open(Window::Keymap(KeyList {
            keymaps,
            machine: machine.unwrap_or_default(),
            selected: 0,
        }));
    }

    /// Changes the list of the keys of a device by a key.
    fn keymap_key(&mut self, code: KeyCode) {
        let Some(Window::Keymap(list)) = &mut self.window else {
            return;
        };
        let keys = list.keys();
        match code {
            KeyCode::Up | KeyCode::Char('k') => list.selected = list.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                list.selected = (list.selected + 1).min(keys.len() - 1);
            }
            KeyCode::Tab | KeyCode::Right | KeyCode::BackTab | KeyCode::Left => {
                let next = matches!(code, KeyCode::Tab | KeyCode::Right);
                list.machine = cycle(&Machine::ALL, &list.machine, next);
                list.selected = 0;
            }
            KeyCode::Char('s') => {
                let systems = self.session.systems();
                let system = cycle(&systems, list.keymaps.system(), true);
                match self.session.keymaps_of(&system) {
                    Ok(keymaps) => list.keymaps = keymaps,
                    Err(e) => self.fail(&format!("no keymap of {system}"), e),
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let current = list
                    .keymaps
                    .device_keys(list.machine)
                    .get(keys[list.selected].0);
                let choices = list.choices();
                let selected = choices.iter().position(|key| *key == current).unwrap_or(0);
                let list = list.clone();
                self.open(Window::PickKey { list, selected });
            }
            KeyCode::Char('x') | KeyCode::Delete => {
                let list = list.clone();
                let of_system = list.keymaps.system_keys(list.machine);
                let key = of_system.get(keys[list.selected].0);
                self.set_key(list, key);
            }
            KeyCode::Char('r') if list.keymaps.is_changed(list.machine) => {
                let list = list.clone();
                self.open(Window::ResetKeymap(list));
            }
            KeyCode::Char('q') => self.close(),
            _ => {}
        }
    }

    /// Changes the steno key that the selected key of a device presses, unless it does already, and
    /// goes back to the list.
    fn set_key(&mut self, mut list: KeyList, key: Option<LetterWithSide>) {
        let machine = list.machine;
        let (bit, name) = list.keys().swap_remove(list.selected);
        if list.keymaps.device_keys(machine).get(bit) != key {
            let change = self.session.set_key(&mut list.keymaps, machine, bit, key);
            let pressed = pressed_name(key);
            self.follow(&change.update);
            self.apply(
                change,
                &format!("{} key {name} presses {pressed}", machine.label()),
            );
        }
        self.open(Window::Keymap(list));
    }

    /// Makes the keys of a device press what the system maps them to again, and goes back to the
    /// list.
    fn reset_keymap(&mut self, mut list: KeyList) {
        let change = self.session.reset_keymap(&mut list.keymaps, list.machine);
        self.follow(&change.update);
        self.apply(change, &format!("{} keymap reset", list.machine.label()));
        self.open(Window::Keymap(list));
    }

    /// Changes the list of entries by a key.
    fn entries_key(&mut self, code: KeyCode) {
        let Some(Window::Entries(list)) = &mut self.window else {
            return;
        };
        let last = list.found.len().saturating_sub(1);
        match code {
            KeyCode::Up => list.selected = list.selected.saturating_sub(1),
            KeyCode::Down => list.selected = (list.selected + 1).min(last),
            KeyCode::PageUp => list.selected = list.selected.saturating_sub(ENTRIES_SHOWN),
            KeyCode::PageDown => list.selected = (list.selected + ENTRIES_SHOWN).min(last),
            KeyCode::Tab | KeyCode::BackTab => {
                list.field = other(list.field);
                let field = list.field;
                self.engine.focus_entry(Some(field));
            }
            KeyCode::Enter => {
                if let Some(entry) = list.found.get(list.selected) {
                    let window = Window::EditEntry {
                        outline: Input::unselected(entry.outline.to_string()),
                        text: Input::unselected(entry.text.clone()),
                        field: EntryField::Text,
                        list: list.clone(),
                    };
                    self.open(window);
                }
            }
            _ => {
                let mut list = std::mem::take(list);
                match list.field {
                    EntryField::Outline => list.outline.key(code),
                    EntryField::Text => list.text.key(code),
                }
                list.selected = 0;
                self.list_entries(list);
            }
        }
    }

    /// Changes the entry being edited by a key.
    fn edit_entry_key(&mut self, code: KeyCode) {
        let Some(Window::EditEntry {
            list,
            outline,
            text,
            field,
        }) = &mut self.window
        else {
            return;
        };
        match code {
            KeyCode::Tab | KeyCode::BackTab => {
                *field = other(*field);
                let field = *field;
                self.engine.focus_entry(Some(field));
            }
            KeyCode::Enter => {
                let result = self.session.replace_entry(
                    &list.found[list.selected],
                    &outline.text,
                    &text.text,
                );
                self.entry_changed(result, "not changed");
            }
            _ => match field {
                EntryField::Outline => outline.key(code),
                EntryField::Text => text.key(code),
            },
        }
    }

    /// Removes the selected entry of the list of them, if it is open.
    fn remove_entry(&mut self) {
        if let Some(Window::Entries(list)) = &self.window
            && let Some(entry) = list.found.get(list.selected)
        {
            let result = self.session.remove_entry(entry);
            self.entry_changed(result, "not removed");
        }
    }

    /// Undoes the last change of the dictionaries or their entries, or does the last undone one
    /// again, unless a window without them is open.
    fn edit_again(&mut self, redo: bool) {
        if !matches!(
            self.window,
            None | Some(Window::Entries(_) | Window::Dictionaries { .. })
        ) {
            return;
        }
        match self.history.step(&mut self.session, redo) {
            Some((message, Ok(Step::List(change)))) => self.apply(change, &message),
            Some((message, Ok(Step::Name { from, to }))) => {
                if let Some(Window::Entries(list)) = &mut self.window
                    && list.dictionary.as_ref() == Some(&from)
                {
                    list.dictionary = Some(to);
                }
                self.push(Entry::Message(message));
            }
            Some((message, Ok(Step::Entry(update)))) => {
                update.apply(&mut self.engine);
                self.push(Entry::Message(message));
            }
            Some((message, Err(e))) => self.fail(&message, e),
            None => {
                let what = if redo {
                    "not redone: nothing to redo"
                } else {
                    "not undone: nothing to undo"
                };
                self.problem = Some(what.to_owned());
                self.error(what.to_owned());
            }
        }
        // An index may name another dictionary now.
        match self.window.take() {
            Some(Window::Entries(list)) => self.list_entries(list),
            Some(Window::Dictionaries { selected }) => {
                let last = self.session.dictionaries().len().saturating_sub(1);
                self.window = Some(Window::Dictionaries {
                    selected: selected.min(last),
                });
            }
            window => self.window = window,
        }
    }

    /// Applies a change of an entry and goes back to the list of them, or shows why it failed.
    fn entry_changed(&mut self, result: Result<(String, Update), EntryError>, failure: &str) {
        match result {
            Ok((message, update)) => {
                update.apply(&mut self.engine);
                self.push(Entry::Message(message.clone()));
                self.history.entry_changed(message);
                if let Some(Window::Entries(list) | Window::EditEntry { list, .. }) =
                    self.window.take()
                {
                    self.list_entries(list);
                }
            }
            Err(e) => self.fail(failure, e),
        }
    }

    /// Opens a list of entries, finding them anew.
    fn list_entries(&mut self, mut list: EntryList) {
        let dictionaries = self.engine.dictionaries();
        let filter = list.filter();
        let layout = self.session.layout();
        if let Some(dictionary) = &list.dictionary {
            let Some(index) = self.position_of(dictionary) else {
                self.open(Window::Dictionaries { selected: 0 });
                return;
            };
            list.found = filter.find_in(dictionaries, index, layout);
            list.count = list.found.len();
        } else {
            (list.found, list.count) = filter.find(dictionaries, layout, ENTRIES_SHOWN);
        }
        list.selected = list.selected.min(list.found.len().saturating_sub(1));
        self.open(Window::Entries(list));
    }

    /// Returns how a dictionary shows, by its index.
    pub(crate) fn dictionary_name(&self, index: usize) -> String {
        let source = &self.session.dictionaries()[index].source;
        self.session.short_name(source)
    }

    /// Returns the index of a dictionary of the profile.
    fn position_of(&self, source: &DictionarySource) -> Option<usize> {
        let mut dictionaries = self.session.dictionaries().iter();
        dictionaries.position(|d| d.source == *source)
    }

    /// Lists the dictionaries, with one selected.
    fn open_dictionaries_at(&mut self, source: &DictionarySource) {
        let selected = self.position_of(source).unwrap_or(0);
        self.open(Window::Dictionaries { selected });
    }

    /// Applies a change of the dictionaries, which were others before, and remembers it to undo.
    fn apply_edit(&mut self, change: Change, message: String, before: Vec<DictionaryConfig>) {
        self.apply(change, &message);
        self.history.list_changed(&self.session, message, before);
    }

    /// Adds a dictionary by its path or name at an index, and returns whether it could be read.
    fn insert_dictionary(&mut self, at: usize, path: &str) -> bool {
        let before = self.session.dictionaries().to_vec();
        // The dictionaries may have been read again since the index was chosen.
        let at = at.min(before.len());
        match self.session.insert_dictionary(at, path) {
            Ok(change) => {
                let name = self.dictionary_name(at);
                self.apply_edit(change, format!("added {name}"), before);
                true
            }
            Err(e) => {
                self.fail(&format!("not added {path}"), e);
                false
            }
        }
    }

    /// Creates an empty dictionary in the folder of those of the user, and adds it before the
    /// others, so that it takes the new entries.
    fn create_dictionary(&mut self) {
        match self.session.config().create_dictionary() {
            Ok(path) => {
                if self.insert_dictionary(0, &path.display().to_string()) {
                    self.window = Some(Window::Dictionaries { selected: 0 });
                }
            }
            Err(e) => self.fail("dictionary not created", e),
        }
    }

    /// Asks for another name of a dictionary, by its index, if its file can have one.
    fn ask_rename_dictionary(&mut self, index: usize) {
        let dictionary = self.session.dictionaries()[index].source.clone();
        match dictionary.name_parts() {
            Some((name, _)) if self.session.config().can_rename(&dictionary) => {
                self.open(Window::RenameDictionary {
                    dictionary,
                    name: Input::unselected(name),
                });
            }
            _ => {
                let message = rename_failure(&self.dictionary_name(index), "");
                self.fail(&message, ConfigError::ForeignDictionary(dictionary));
            }
        }
    }

    /// Renames the file of a dictionary by what the user typed, and goes back to the list, or shows
    /// why it cannot.
    fn rename_dictionary(&mut self, before: &DictionarySource, typed: &str) {
        let old_name = self.session.short_name(before);
        let name = before.name_as_typed(typed);
        match self.session.rename_dictionary(before, &name) {
            Ok(after) => {
                if after != *before {
                    let new_name = self.session.short_name(&after);
                    let message = format!("renamed {old_name} to {new_name}");
                    self.push(Entry::Message(message.clone()));
                    self.history.renamed(message, before.clone(), after.clone());
                }
                self.open_dictionaries_at(&after);
            }
            Err(e) => self.fail(&rename_failure(&old_name, &name), e),
        }
    }

    /// Lists the entries of a dictionary, by its index.
    fn view_dictionary(&mut self, index: usize) {
        let dictionary = self.session.dictionaries()[index].source.clone();
        self.list_entries(EntryList {
            dictionary: Some(dictionary),
            field: EntryField::Text,
            ..EntryList::default()
        });
    }

    /// Enables or disables a dictionary, by its index.
    fn toggle_dictionary(&mut self, index: usize) {
        let Some(dictionary) = self.session.dictionaries().get(index) else {
            return;
        };
        let enabled = !dictionary.enabled;
        let name = self.dictionary_name(index);
        let before = self.session.dictionaries().to_vec();
        let change = self.session.enable_dictionary(index, enabled);
        let state = if enabled { "enabled" } else { "disabled" };
        self.apply_edit(change, format!("{state} {name}"), before);
    }

    /// Changes the dictionaries by a key, given the index of the selected one.
    fn dictionaries_key(&mut self, key: KeyEvent, selected: usize) {
        let len = self.session.dictionaries().len();
        if let Some((move_it, down)) = row_step(key) {
            let next = if down {
                (selected + 1).min(len.saturating_sub(1))
            } else {
                selected.saturating_sub(1)
            };
            if move_it && next != selected {
                let name = self.dictionary_name(selected);
                let before = self.session.dictionaries().to_vec();
                let change = self.session.move_dictionary(selected, next);
                let direction = if down { "down" } else { "up" };
                self.apply_edit(change, format!("moved {name} {direction}"), before);
            }
            self.window = Some(Window::Dictionaries { selected: next });
            return;
        }
        match key.code {
            KeyCode::Char('d' | 'q') => self.close(),
            KeyCode::Char(c @ ('a' | 'i')) => self.open(Window::AddDictionary {
                source: Input::default(),
                at: if c == 'i' { selected } else { 0 },
            }),
            KeyCode::Char('n') => self.create_dictionary(),
            KeyCode::Char('r') if selected < len => self.ask_rename_dictionary(selected),
            KeyCode::Char('v') if selected < len => self.view_dictionary(selected),
            KeyCode::Char(' ') | KeyCode::Enter => self.toggle_dictionary(selected),
            KeyCode::Char('x') | KeyCode::Delete if selected < len => {
                let name = self.dictionary_name(selected);
                let before = self.session.dictionaries().to_vec();
                let change = self.session.remove_dictionary(selected);
                self.apply_edit(change, format!("removed {name} (its file stays)"), before);
                self.window = Some(Window::Dictionaries {
                    selected: selected.min(len.saturating_sub(2)),
                });
            }
            _ => {}
        }
    }

    /// Adds an entry to one of the writable dictionaries, by its position among them.
    fn save_entry(&mut self, target: usize, outline: &str, text: &str) {
        // Without a writable dictionary, an index past the end gives the error that none takes the
        // entry.
        let index = self
            .session
            .writable()
            .get(target)
            .map_or(usize::MAX, |w| w.0);
        match self.session.add_entry(index, outline, text) {
            Ok((message, update)) => {
                update.apply(&mut self.engine);
                self.push(Entry::Message(message.clone()));
                self.history.entry_changed(message);
            }
            Err(e) => self.fail("not added", e),
        }
    }

    /// Applies a [`Change`] to the engine and logs it, with why it was not saved if it was not.
    fn apply(&mut self, change: Change, message: &str) {
        change.update.apply(&mut self.engine);
        self.last_search = None;
        match change.saved {
            Ok(()) => self.push(Entry::Message(message.to_owned())),
            Err(e) => self.fail(&format!("{message}, but not saved"), e),
        }
        let problems = self.session.take_problems();
        self.report(problems);
    }

    /// Applies an [`Update`] that was read from files and logs it, or why it was not read.
    fn reload(&mut self, update: Result<Update, ConfigError>, what: &str) {
        match update {
            Ok(update) => {
                // The entries and the keymaps listed may be others now.
                if matches!(
                    self.window,
                    Some(
                        Window::Entries(_)
                            | Window::EditEntry { .. }
                            | Window::Keymap(_)
                            | Window::PickKey { .. }
                            | Window::ResetKeymap(_)
                    )
                ) {
                    self.close();
                }
                if matches!(update, Update::System(_)) {
                    self.window = None;
                }
                self.follow(&update);
                update.apply(&mut self.engine);
                self.push(Entry::Message(format!("{what} loaded")));
                let problems = self.session.take_problems();
                self.report(problems);
            }
            Err(e) => self.fail(&format!("{what} not loaded"), e),
        }
    }

    /// Shows what an [`Update`] of the session changed.
    fn follow(&mut self, update: &Update) {
        if matches!(update, Update::System(_)) {
            self.last_stroke = None;
            self.paper.clear();
            self.suggestions.clear();
        }
        self.history.follow(&self.session, update);
        self.board = self.session.board();
    }

    /// Changes a setting to its next or previous value and saves it.
    fn step_setting(&mut self, setting: &Setting, up: bool) {
        self.set(step(setting.clone(), up, &self.session.systems()));
    }

    /// Changes a setting and saves it.
    fn set(&mut self, setting: Setting) {
        let message = format!("{}: {setting}", setting.label());
        match self.session.set(setting) {
            Ok(change) => {
                self.follow(&change.update);
                self.apply(change, &message);
            }
            Err(e) => self.fail(&format!("not changed, {message}"), e),
        }
    }

    /// Makes the profile read the kind of device of a row of the devices, or not. A row of one
    /// device has nothing to change.
    fn toggle_device(&mut self, row: usize) {
        let inputs = self.session.inputs();
        let row = input::rows(&self.devices, &inputs).get(row).copied();
        if let Some(DeviceRow::Machine(machine, _)) = row {
            self.set(Setting::of_machine(machine, !inputs.has_machine(machine)));
        }
    }

    /// Moves a profile in the list, and returns whether it did.
    fn move_profile(&mut self, name: &str, to: usize) -> bool {
        let moved = self.session.move_profile(name, to);
        let done = moved.is_ok();
        if let Err(e) = moved {
            self.fail(&format!("not moved, profile {name}"), e);
        }
        done
    }

    /// Renames a profile and goes back to the list with it selected.
    fn rename_profile(&mut self, name: &str, new: &str) {
        let new = new.trim();
        let renamed = self.session.rename_profile(name, new);
        let now = if renamed.is_ok() { new } else { name };
        let names = self.session.config().profile_names();
        let selected = names.iter().position(|n| *n == now).unwrap_or(0);
        self.open(Window::Profiles { selected });
        match renamed {
            Ok(()) if new == name => {}
            Ok(()) => self.push(Entry::Message(format!("renamed profile {name} to {new}"))),
            Err(e) => self.fail(&rename_failure(&format!("profile {name}"), new), e),
        }
    }

    /// Removes a profile. The one in use gives way to the default one.
    fn remove_profile(&mut self, name: &str) {
        match self.session.remove_profile(name) {
            Ok(update) => {
                self.push(Entry::Message(format!("removed profile {name}")));
                if let Some(update) = update {
                    let what = format!("profile {}", self.session.profile_name());
                    self.reload(Ok(update), &what);
                }
            }
            Err(e) => self.fail(&format!("not removed, profile {name}"), e),
        }
    }

    /// Returns the kinds of devices that are read, and how well the devices work.
    pub(crate) fn connection(&self) -> (String, Health) {
        let (_, health) = input::summary(&self.devices);
        (self.session.inputs().label(), health)
    }

    /// Returns the permissions that typing and the devices lack.
    pub(crate) fn missing_permissions(&self) -> Vec<Permission> {
        let devices = self.devices.iter().filter_map(DeviceStatus::error);
        let mut missing = Vec::from_iter(self.permissions.missing().cloned());
        for permission in devices.filter_map(ConnectError::permission) {
            if !missing.contains(permission) {
                missing.push(permission.clone());
            }
        }
        missing
    }

    /// Returns the missing permissions whose advice shows, which are those the user did not hide.
    pub(crate) fn shown_permissions(&self) -> Vec<Permission> {
        let mut shown = self.missing_permissions();
        shown.retain(|p| !self.hidden_permissions.contains(p));
        shown
    }

    /// Hides the advice on the missing permissions, or shows it again if all of it is hidden.
    pub(crate) fn toggle_permissions(&mut self) {
        self.hidden_permissions = if self.shown_permissions().is_empty() {
            Vec::new()
        } else {
            self.missing_permissions()
        };
    }

    /// Forgets that the user hid permissions granted since, so that they show if they lack again.
    fn forget_granted(&mut self) {
        let missing = self.missing_permissions();
        self.hidden_permissions.retain(|p| missing.contains(p));
    }

    /// Checks the permission that typing lacks, and starts to type once it is granted.
    pub(crate) fn check_permission(&mut self) {
        if !self.permissions.poll() {
            return;
        }
        self.forget_granted();
        if let Some(permission) = self.permissions.missing() {
            self.error(format!("Qlover cannot type: {permission}"));
        } else {
            self.push(Entry::Message("Qlover can type now".to_owned()));
            self.start_output();
        }
    }

    /// Creates the backend to type with.
    pub(crate) fn start_output(&mut self) {
        match output::new() {
            Ok(output) => self.output = Some(output),
            // The missing permission is the reason, which already shows.
            Err(_) if self.permissions.missing().is_some() => {}
            Err(e) => self.error(format!("Qlover cannot type: {e}")),
        }
    }

    /// Takes in the devices as of now, with those that connected and the errors since the last
    /// time.
    pub(crate) fn devices_changed(
        &mut self,
        devices: Vec<DeviceStatus>,
        news: Vec<Result<DeviceInfo, ConnectError>>,
    ) {
        for new in news {
            match new {
                Ok(device) => self.push(Entry::Message(format!("connected to {device}"))),
                Err(e) => self.error(e.to_string()),
            }
        }
        self.devices = devices;
        self.forget_granted();
    }

    /// Makes the profile in use the one that qlover starts with.
    fn save_default_profile(&mut self) {
        match self.session.save_default_profile() {
            Ok(()) => {
                let name = self.session.profile_name();
                self.push(Entry::Message(format!("default profile: {name}")));
            }
            Err(e) => self.fail("default profile not saved", e),
        }
    }

    /// Switches to the default profile of a configuration directory typed by the user.
    fn switch_config_dir(&mut self, dir: &str) {
        let update = self.session.switch_dir(dir);
        let what = format!(
            "profile {} of {}",
            self.session.profile_name(),
            self.session.config().path().display()
        );
        let what = if update.is_ok() { &what } else { dir };
        self.reload(update, what);
    }

    /// Counts the entries that the keyboard layout lacks keys for, if they may have changed.
    pub(crate) fn count_untypable(&mut self) {
        if let Some(backend) = &mut self.output
            && let Some(counts) = self.engine.count_untypable(backend.as_mut())
        {
            self.session.set_untypable(counts);
        }
    }

    /// Takes in the commands of the engine, and makes it look for devices every now and then.
    pub(crate) fn update(&mut self, hid: &mut HidApi) {
        self.run_remote_commands();
        self.follow_plugins();
        self.check_permission();
        self.count_untypable();
        for command in self.engine.poll() {
            self.command(command);
        }
        let is_due = |t: Instant| t.elapsed() >= RECONNECT_INTERVAL;
        let news = if self.last_search.is_none_or(is_due) {
            self.last_search = Some(Instant::now());
            self.engine.connect(hid)
        } else {
            Vec::new()
        };
        if !news.is_empty() || self.engine.devices() != self.devices {
            self.devices_changed(self.engine.devices().to_vec(), news);
        }
    }

    /// Runs the commands sent from outside.
    pub(crate) fn run_remote_commands(&mut self) {
        let commands = self.remote.iter().flat_map(Remote::commands);
        for command in commands.collect::<Vec<_>>() {
            if let Some(request) = self.engine.run_command(&command) {
                self.request(request);
            }
        }
    }

    /// Takes in a command of the engine, typing its edits.
    pub(crate) fn command(&mut self, command: EngineCommand) {
        match command {
            EngineCommand::Translated {
                stroke,
                paper,
                output,
                translation,
                ..
            } => {
                if let Some(backend) = &mut self.output {
                    match self.engine.send(backend.as_mut(), &output) {
                        Ok(missing) => {
                            if let Some(message) = missing.describe() {
                                self.error(message);
                            }
                        }
                        Err(e) => self.fail("failed to type", e),
                    }
                }
                if let Some(error) = self.engine.take_log_error() {
                    self.error(error);
                }
                // The words of a field in a window are not those of the text.
                if self.window.is_none() {
                    let found = self.engine.suggest();
                    if !found.is_empty() {
                        self.suggestions = found;
                    }
                }
                self.strokes += 1;
                self.paper.clone_from(&paper);
                let translation = output::summary(&translation);
                self.last_stroke = Some((stroke.clone(), translation.clone()));
                self.push(Entry::Stroke {
                    stroke,
                    paper,
                    output: translation,
                });
                for request in output.iter().filter_map(EngineRequest::of) {
                    self.request(request);
                }
            }
            EngineCommand::NotTranslated(message) => self.push(Entry::NotTranslated(message)),
            EngineCommand::Disconnected(device) => {
                self.push(Entry::Message(format!("disconnected {device}")));
            }
        }
    }

    /// Does what a `{PLOVER:…}` command asks of the frontend.
    fn request(&mut self, request: EngineRequest) {
        match request {
            EngineRequest::Quit => self.quit = true,
            EngineRequest::Lookup => self.open_lookup(),
            EngineRequest::AddTranslation => self.open_add_translation(),
            EngineRequest::Suggestions => self.show_suggestions = true,
            EngineRequest::Configure => self.open(Window::Settings { selected: 0 }),
            EngineRequest::Focus => {
                self.push(Entry::Message("a terminal cannot focus itself".to_owned()));
            }
            EngineRequest::ReloadDictionaries => {
                let update = self.session.reload_dictionaries();
                self.reload(update, "dictionaries");
            }
            EngineRequest::ReloadConfig => {
                let update = self.session.reload();
                self.reload(update, "configuration");
            }
            EngineRequest::SetConfig(options) => match Setting::from_command(&options) {
                Ok(settings) => settings.into_iter().for_each(|s| self.set(s)),
                Err(e) => self.fail("settings not changed", e),
            },
            EngineRequest::ReconnectMachine => {
                let update = self.session.reload_dictionaries();
                self.reload(update, "dictionaries");
                self.engine.disconnect();
                // The threads of the devices need a moment to close them.
                self.last_search = Some(Instant::now());
                self.push(Entry::Message("reconnecting".to_owned()));
            }
        }
    }

    /// Logs an error with its sources, and shows it in the open window.
    fn fail(&mut self, message: &str, e: impl Into<anyhow::Error>) {
        let message = format!("{message}: {:#}", e.into());
        // A window that opens later has nothing to do with it.
        self.problem = self.window.is_some().then(|| message.clone());
        self.error(message);
    }

    /// Logs that something failed.
    pub(crate) fn error(&mut self, message: String) {
        self.push(Entry::Error(message));
    }

    /// Appends an entry to its tab of the log.
    pub(crate) fn push(&mut self, entry: Entry) {
        match entry {
            Entry::Stroke { .. } | Entry::NotTranslated(_) => push_line(&mut self.chords, entry),
            Entry::Message(_) | Entry::Error(_) => {
                if matches!(entry, Entry::Error(_)) && self.log_tab != LogTab::Messages {
                    self.unread_errors += 1;
                }
                push_line(&mut self.messages, (ZonedDateTime::now().time(), entry));
            }
        }
    }
}
