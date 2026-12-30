//! State of the terminal frontend, and how keys and strokes change it.

#[cfg(test)]
pub(crate) mod test;

use std::{
    collections::VecDeque,
    num::NonZeroUsize,
    time::{Duration, Instant},
};

use jiff::{ZonedDateTime, civil::Time};
use qlover::{
    Engine, EngineCommand, EngineRequest, EntryField,
    config::{Args, ConfigError, Setting, Setup, SpacePlacement, SystemSource},
    hidapi::HidApi,
    input::{self, ConnectError, DeviceInfo, Machine, chord::ChordMode, gemini_pr},
    model::{
        board::{Board, BoardShape},
        entries::{EntryFilter, FoundEntry},
        suggestions::Suggestion,
    },
    output::{self, Output},
    permission::{Permission, PermissionWatch},
    remote::Remote,
    session::{Change, EntryError, Session, Update},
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

/// Most entries that the list of them shows.
const ENTRIES_SHOWN: usize = 10;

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
    /// Lists the protocols.
    Protocol,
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
    /// Start of the outlines.
    pub outline: Input,
    /// Start of the texts.
    pub text: Input,
    /// Field that strokes and keys type into.
    pub field: EntryField,
    /// First entries found, up to [`ENTRIES_SHOWN`].
    pub found: Vec<FoundEntry>,
    /// Number of entries found.
    pub count: usize,
    /// Position of the selected entry.
    pub selected: usize,
    /// Why the last change failed, until the next key.
    pub error: Option<String>,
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
    /// Lists the devices plugged in to pick one.
    Devices {
        /// Devices found, or `None` until [`App::update`] looks for them.
        found: Option<Vec<DeviceInfo>>,
        /// Position of the selected device.
        selected: usize,
    },
    /// Asks for a dictionary to add.
    AddDictionary(Input),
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
        Setting::Machine(_) => Machine::ALL.map(Setting::Machine).to_vec(),
        Setting::SerialPort(port) => {
            let ports = gemini_pr::port_choices(port.as_deref());
            ports.into_iter().map(Setting::SerialPort).collect()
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
    // Numbers go from one multiple of a size to another.
    let number = |n: u64, size: u64| {
        if up {
            (n / size + 1) * size
        } else {
            (n.saturating_sub(1) / size) * size
        }
    };
    match setting {
        Setting::System(_)
        | Setting::Machine(_)
        | Setting::SerialPort(_)
        | Setting::KeyboardLayout(_)
        | Setting::Board(_)
        | Setting::ChordMode(_) => cycle(&choices(&setting, systems), &setting, up),
        Setting::SpacePlacement(placement) => Setting::SpacePlacement(match placement {
            SpacePlacement::Before => SpacePlacement::After,
            SpacePlacement::After => SpacePlacement::Before,
        }),
        Setting::StartCapitalized(on) => Setting::StartCapitalized(!on),
        Setting::StartAttached(on) => Setting::StartAttached(!on),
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
    /// Whether a device is connected.
    pub connected: bool,
    /// Why no device is connected, once connecting failed.
    waiting: Option<ConnectError>,
    /// Time of the last attempt to connect, or `None` before the first.
    last_attempt: Option<Instant>,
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
    /// What is on the screen to act on, with its place. What covers another comes later.
    pub targets: Vec<(Rect, Target)>,
    /// What the keys selected while no window is open, if anything.
    pub focus: Option<Target>,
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
            connected: false,
            waiting: None,
            last_attempt: None,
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
            targets: Vec::new(),
            focus: None,
            quit: false,
        }
    }

    /// Tells which version of qlover started, in the messages.
    pub(crate) fn greet(&mut self) {
        self.push(Entry::Message(format!("{} started", Args::VERSION)));
    }

    /// Shows the problems of the profile that qlover starts with, if any.
    pub(crate) fn report(&mut self, problems: Vec<ConfigError>) {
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
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c') => self.quit = true,
                KeyCode::Char('o') => self.toggle_steno(),
                KeyCode::Char('x') => self.remove_entry(),
                KeyCode::Char('z') => self.undo_entry(),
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
            Window::Dictionaries { selected }
            | Window::Settings { selected }
            | Window::Choices { selected, .. }
            | Window::Profiles { selected }
            | Window::Devices { selected, .. } => Some(*selected),
            Window::AddDictionary(input) => {
                let unused = self.session.unused_builtins();
                unused.iter().position(|name| *name == input.text)
            }
            _ => None,
        }
    }

    /// Returns whether the open window has rows to select.
    fn has_rows(&self) -> bool {
        self.selected().is_some() || matches!(self.window, Some(Window::AddDictionary(_)))
    }

    /// Selects a row of the open window.
    fn select(&mut self, row: usize) {
        match &mut self.window {
            Some(Window::Entries(list)) => {
                list.error = None;
                list.selected = row;
            }
            Some(
                Window::Dictionaries { selected }
                | Window::Settings { selected }
                | Window::Choices { selected, .. }
                | Window::Profiles { selected }
                | Window::Devices { selected, .. },
            ) => *selected = row,
            Some(Window::AddDictionary(input)) => {
                if let Some(name) = self.session.unused_builtins().into_iter().nth(row) {
                    *input = Input::selected(name);
                }
            }
            _ => {}
        }
    }

    /// Does what something on the screen is for.
    pub(crate) fn activate(&mut self, target: Target) {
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
            Target::Protocol => {
                self.open_choices(&Setting::Machine(self.session.machine()), false);
            }
            Target::Steno => self.toggle_steno(),
            Target::Status => self.open_devices(),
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
        // The keyboard as the machine only lets letters through with a modifier.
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
            KeyCode::Char('i') => self.open_devices(),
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

    /// Lists the devices, once [`App::update`] finds them.
    fn open_devices(&mut self) {
        self.open(Window::Devices {
            found: None,
            selected: 0,
        });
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
                Some(Window::Choices {
                    choices,
                    from_settings: true,
                    ..
                }) => self.open_settings_at(&choices[0]),
                Some(Window::AddDictionary(_)) => self.open(Window::Dictionaries { selected: 0 }),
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
            Window::Devices { found, selected } => {
                let found = found.as_deref().unwrap_or_default();
                match code {
                    KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => {
                        *selected = (*selected + 1).min(found.len().saturating_sub(1));
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        if let Some(device) = found.get(*selected).cloned() {
                            self.close();
                            self.use_device(&device);
                        }
                    }
                    KeyCode::Char('i' | 'q') => self.close(),
                    _ => {}
                }
            }
            Window::NewProfile { name, copy } if code == KeyCode::Enter => {
                let (name, copy) = (std::mem::take(&mut name.text), *copy);
                self.close();
                let update = self.session.add_profile(&name, copy);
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
            Window::AddDictionary(input) if matches!(code, KeyCode::Up | KeyCode::Down) => {
                let unused = self.session.unused_builtins();
                if !unused.is_empty() {
                    let text = cycle(&unused, &input.text, code == KeyCode::Down);
                    *input = Input::selected(text);
                }
            }
            Window::AddDictionary(input) if code == KeyCode::Enter => {
                let path = std::mem::take(&mut input.text);
                self.open(Window::Dictionaries { selected: 0 });
                if path.trim().is_empty() {
                    return;
                }
                let added = self.session.add_dictionary(&path);
                match added {
                    Ok(change) => self.apply(change, &format!("added {}", path.trim())),
                    Err(e) => self.fail(&format!("not added {}", path.trim()), e),
                }
            }
            Window::ConfigDir(input) if code == KeyCode::Enter => {
                let dir = std::mem::take(&mut input.text);
                self.close();
                self.switch_config_dir(&dir);
            }
            Window::AddDictionary(input)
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

    /// Changes the list of entries by a key.
    fn entries_key(&mut self, code: KeyCode) {
        let Some(Window::Entries(list)) = &mut self.window else {
            return;
        };
        list.error = None;
        match code {
            KeyCode::Up => list.selected = list.selected.saturating_sub(1),
            KeyCode::Down => {
                list.selected = (list.selected + 1).min(list.found.len().saturating_sub(1));
            }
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
        list.error = None;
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

    /// Takes back the last change of an entry, if the list of them is open.
    fn undo_entry(&mut self) {
        if matches!(self.window, Some(Window::Entries(_))) {
            let result = self.session.undo_entry();
            self.entry_changed(result, "not undone");
        }
    }

    /// Applies a change of an entry and goes back to the list of them, or shows why it failed.
    fn entry_changed(&mut self, result: Result<(String, Update), EntryError>, failure: &str) {
        match result {
            Ok((message, update)) => {
                update.apply(&mut self.engine);
                self.push(Entry::Message(message));
                if let Some(Window::Entries(list) | Window::EditEntry { list, .. }) =
                    self.window.take()
                {
                    self.list_entries(list);
                }
            }
            Err(e) => {
                let message = format!("{failure}: {:#}", anyhow::Error::from(e));
                if let Some(Window::Entries(list) | Window::EditEntry { list, .. }) =
                    &mut self.window
                {
                    list.error = Some(message.clone());
                }
                self.error(message);
            }
        }
    }

    /// Opens a list of entries, finding them anew.
    fn list_entries(&mut self, mut list: EntryList) {
        let dictionaries = self.engine.dictionaries();
        let filter = list.filter();
        (list.found, list.count) = filter.find(dictionaries, self.session.layout(), ENTRIES_SHOWN);
        list.selected = list.selected.min(list.found.len().saturating_sub(1));
        self.open(Window::Entries(list));
    }

    /// Returns the name of a dictionary as the configuration file has it, by its index.
    pub(crate) fn dictionary_name(&self, index: usize) -> String {
        let source = &self.session.dictionaries()[index].source;
        self.session.config().source_name(source)
    }

    /// Enables or disables a dictionary, by its index.
    fn toggle_dictionary(&mut self, index: usize) {
        let Some(dictionary) = self.session.dictionaries().get(index) else {
            return;
        };
        let enabled = !dictionary.enabled;
        let name = self.dictionary_name(index);
        let change = self.session.enable_dictionary(index, enabled);
        let state = if enabled { "enabled" } else { "disabled" };
        self.apply(change, &format!("{state} {name}"));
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
                let change = self.session.move_dictionary(selected, next);
                let direction = if down { "down" } else { "up" };
                self.apply(change, &format!("moved {name} {direction}"));
            }
            self.window = Some(Window::Dictionaries { selected: next });
            return;
        }
        match key.code {
            KeyCode::Char('d' | 'q') => self.close(),
            KeyCode::Char('a') => self.open(Window::AddDictionary(Input::default())),
            KeyCode::Char(' ') | KeyCode::Enter => self.toggle_dictionary(selected),
            KeyCode::Char('x') | KeyCode::Delete if selected < len => {
                let name = self.dictionary_name(selected);
                let change = self.session.remove_dictionary(selected);
                self.apply(change, &format!("removed {name} (its file stays)"));
                self.window = Some(Window::Dictionaries {
                    selected: selected.min(len.saturating_sub(2)),
                });
            }
            _ => {}
        }
    }

    /// Adds an entry to one of the writable dictionaries, by its position among them.
    fn save_entry(&mut self, target: usize, outline: &str, text: &str) {
        // Without any, an index past the end tells so.
        let index = self
            .session
            .writable()
            .get(target)
            .map_or(usize::MAX, |w| w.0);
        match self.session.add_entry(index, outline, text) {
            Ok((message, update)) => {
                update.apply(&mut self.engine);
                self.push(Entry::Message(message));
            }
            Err(e) => self.fail("not added", e),
        }
    }

    /// Applies a [`Change`] to the engine and logs it, with why it was not saved if it was not.
    fn apply(&mut self, change: Change, message: &str) {
        change.update.apply(&mut self.engine);
        match change.saved {
            Ok(()) => self.push(Entry::Message(message.to_owned())),
            Err(e) => self.fail(&format!("{message}, but not saved"), e),
        }
    }

    /// Applies an [`Update`] that was read from files and logs it, or why it was not read.
    fn reload(&mut self, update: Result<Update, ConfigError>, what: &str) {
        match update {
            Ok(update) => {
                // The entries listed may be gone.
                if matches!(
                    self.window,
                    Some(Window::Entries(_) | Window::EditEntry { .. })
                ) {
                    self.close();
                }
                if matches!(update, Update::System(_)) {
                    self.window = None;
                }
                self.follow(&update);
                update.apply(&mut self.engine);
                self.push(Entry::Message(format!("{what} loaded")));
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

    /// Makes the profile use a device.
    fn use_device(&mut self, device: &DeviceInfo) {
        for setting in Setting::of_device(device) {
            if !self.session.settings().contains(&setting) {
                self.set(setting);
            }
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
            Err(e) => self.fail(&format!("not renamed, profile {name}"), e),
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

    /// Returns what a user interface calls the connected device.
    pub(crate) fn device(&self) -> String {
        self.engine
            .device()
            .map_or_else(|| "a device".to_owned(), ToString::to_string)
    }

    /// Returns a few words on why no device is connected, with whether something failed.
    pub(crate) fn connection(&self) -> (String, bool) {
        let machine = self.session.machine();
        let error = self
            .waiting
            .clone()
            .unwrap_or(ConnectError::NotFound(machine));
        let failed = error.is_failure();
        (error.status(machine), failed)
    }

    /// Returns the permissions that typing and the device lack.
    pub(crate) fn missing_permissions(&self) -> Vec<Permission> {
        let device = self.waiting.as_ref().and_then(ConnectError::permission);
        let mut missing = Vec::from_iter(self.permissions.missing().cloned());
        missing.extend(device.filter(|&p| !missing.contains(p)).cloned());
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
            self.error(format!("not typing: {permission}"));
        } else {
            self.push(Entry::Message("typing is allowed now".to_owned()));
            self.start_output();
        }
    }

    /// Creates the backend to type with.
    pub(crate) fn start_output(&mut self) {
        match output::new() {
            Ok(output) => self.output = Some(output),
            // The missing permission is the reason, which already shows.
            Err(_) if self.permissions.missing().is_some() => {}
            Err(e) => self.error(format!("not typing: {e}")),
        }
    }

    /// Takes in the outcome of connecting to a device.
    pub(crate) fn connection_changed(&mut self, result: Result<(), ConnectError>) {
        self.connected = result.is_ok();
        let error = result.err();
        match &error {
            None => self.push(Entry::Message(format!("connected to {}", self.device()))),
            Some(e) if e.is_failure() && error != self.waiting => self.error(e.to_string()),
            Some(_) => {}
        }
        self.waiting = error;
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

    /// Connects to a device if it is time to retry, or takes in the commands of the engine.
    pub(crate) fn update(&mut self, hid: &mut HidApi) {
        if let Some(Window::Devices { found, .. }) = &mut self.window {
            found.get_or_insert_with(|| input::devices(hid));
        }
        self.run_remote_commands();
        self.check_permission();
        if self.connected {
            for command in self.engine.poll() {
                self.command(command);
            }
            return;
        }
        if self
            .last_attempt
            .is_none_or(|t| t.elapsed() >= RECONNECT_INTERVAL)
        {
            self.last_attempt = Some(Instant::now());
            let result = self.engine.connect(hid);
            self.connection_changed(result);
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
                if let Some(backend) = &mut self.output
                    && let Err(e) = self.engine.send(backend.as_mut(), &output)
                {
                    self.fail("failed to type", e);
                }
                if let Some(error) = self.engine.take_log_error() {
                    self.error(error);
                }
                // Before any window opens, which sets the translations aside.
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
            EngineCommand::Disconnected => {
                self.connected = false;
                self.error("disconnected".to_owned());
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
                self.connected = false;
                self.last_attempt = None;
                self.push(Entry::Message("reconnecting".to_owned()));
            }
        }
    }

    /// Logs an error with its sources.
    fn fail(&mut self, message: &str, e: impl Into<anyhow::Error>) {
        self.error(format!("{message}: {:#}", e.into()));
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
