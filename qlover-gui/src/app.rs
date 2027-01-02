//! State of the GUI, and how events and the user change it.

pub(crate) mod feedback;
#[cfg(test)]
mod test;
pub(crate) mod update;

use std::{
    cell::Cell,
    collections::VecDeque,
    fmt, fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, mpsc},
    thread,
};

use eframe::egui;
use jiff::{ZonedDateTime, civil::Time};
use qlover::{
    EngineCommand, EngineRequest, EntryField,
    cli::Args,
    config::{
        Config, ConfigError, DictionaryConfig, DictionarySource, PluginsDir, Setting, SystemSource,
        app::{AppSetting, AppSettings, Appearance},
        plugin::{
            PluginCommand,
            child::{self, CommandError, RunCommand},
        },
        portable::{self, OtherPlace},
    },
    input::{self, ConnectError, DeviceStatus, Health, Machine},
    model::{
        board::Board,
        dictionary::Builtin,
        entries::{EntryFilter, FoundEntry},
        keys::LetterWithSide,
        suggestions::Suggestion,
    },
    output,
    permission::Permission,
    session::{
        Change, EntryError, Session, SystemKeymaps, Update,
        history::{History, Step},
    },
    state::AppState,
};

use self::{feedback::FeedbackForm, update::Updates};
use crate::{
    i18n::{self, fl, names},
    startup::Startup,
    worker::{Control, Event},
};

/// What to do with the [`App`] later.
type Task = Box<dyn FnOnce(&mut App, &egui::Context) + Send>;

/// Change of the [`Session`] that another thread makes, as it reads files.
struct Loading {
    /// Changed session, with what to do once it is in use.
    result: mpsc::Receiver<(Session, Task)>,
    /// What is read.
    what: Reading,
}

/// What another thread reads files for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reading {
    /// Value that a setting is to take.
    Setting(Setting),
    /// Profile to switch to, by its name.
    Profile(String),
    /// Anything else, as messages call it.
    Other(String),
}

impl fmt::Display for Reading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setting(setting) => setting.fmt(f),
            Self::Profile(name) => f.write_str(&fl!("reading-profile", name = name.as_str())),
            Self::Other(what) => f.write_str(what),
        }
    }
}

/// Number of log lines kept.
const LOG_CAPACITY: usize = 1000;

/// Tab on the right of a wide window, or at the end of a narrow one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LogTab {
    /// Fields to look up an outline or a text.
    Lookup,
    /// Dictionaries of the profile.
    Dictionaries,
    /// Chords, as strokes or not.
    Strokes,
    /// What changed and what failed.
    Messages,
}

/// Page of the settings, by what they belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SettingsPage {
    /// Profiles with the settings of the one in use.
    Profiles,
    /// Keymaps of the systems, which profiles share.
    Keymaps,
    /// Plugins with their folders.
    Plugins,
    /// Settings of the application.
    Application,
    /// Form that sends feedback, if there is a server for it.
    Feedback,
}

impl SettingsPage {
    /// All pages in order.
    pub(crate) const ALL: [Self; 5] = [
        Self::Profiles,
        Self::Keymaps,
        Self::Plugins,
        Self::Application,
        Self::Feedback,
    ];

    /// Returns the name of the page.
    pub(crate) fn label(self) -> String {
        match self {
            Self::Profiles => fl!("page-profiles"),
            Self::Keymaps => fl!("page-keymaps"),
            Self::Plugins => fl!("page-plugins"),
            Self::Application => fl!("page-application"),
            Self::Feedback => fl!("page-feedback"),
        }
    }
}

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
    /// Something changed.
    Message(String),
    /// Something failed.
    Error(String),
}

/// Window that strokes and keys type into, as Plover's tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Window {
    /// Adds an entry to a dictionary.
    AddTranslation {
        /// Outline of the entry.
        outline: String,
        /// Text of the entry.
        text: String,
        /// Index of the dictionary, or `None` if none takes entries.
        target: Option<usize>,
    },
    /// Lists the entries of one dictionary, without a way to change them.
    View {
        /// Dictionary, which may move among the others.
        source: DictionarySource,
        /// Which entries to list.
        filter: EntryFilter,
    },
}

/// Entry that the user changes, with what its fields have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditedEntry {
    /// Entry as the dictionary has it.
    pub entry: FoundEntry,
    /// New outline.
    pub outline: String,
    /// New text.
    pub text: String,
}

/// Profile that a [`NamedProfile`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProfileToName {
    /// Profile of the configuration, by the name that it has.
    Old(String),
    /// Profile that is only added once it has a name.
    New,
}

/// Profile that the user names in its place in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedProfile {
    /// The profile.
    pub profile: ProfileToName,
    /// What the user typed.
    pub typed: String,
    /// Whether the text field still has to take the keyboard focus.
    pub takes_focus: bool,
    /// Name that could not be given to it, with why.
    pub failure: Option<(String, String)>,
}

/// Dictionary whose file the user renames in its row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedDictionary {
    /// The dictionary, by the name that it has.
    pub source: DictionarySource,
    /// What the user typed, without the extension.
    pub typed: String,
    /// Extension with its dot, which stays.
    pub extension: String,
    /// Whether the text field still has to take the keyboard focus.
    pub takes_focus: bool,
}

/// How the user ends naming a profile or a dictionary in its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NamingEnd {
    /// By enter.
    Enter,
    /// By going elsewhere, which takes the name as enter does.
    Leave,
    /// By escape, or as the list went out of sight.
    Cancel,
}

/// Dictionary without entries, for a profile that is to have none of the system.
pub(crate) const EMPTY: DictionarySource = DictionarySource::Builtin(Builtin::Empty);

/// What the user asks for in the list of the dictionaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DictionaryAction {
    /// Show the entries of a dictionary.
    View(usize),
    /// Enable or disable a dictionary.
    Enable(usize, bool),
    /// Remove a dictionary.
    Remove(usize),
    /// Move a dictionary from one index to another.
    Move(usize, usize),
    /// Add a dictionary, by its path or name, at an index.
    Insert(usize, String),
    /// Show the text field that renames the file of a dictionary.
    Rename(usize),
    /// Add a file that the user picks at an index.
    InsertFile(usize),
}

/// What the user picks in the menu of the tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(any(target_os = "macos", windows, target_os = "linux")),
    allow(dead_code, reason = "only a tray icon has the menu")
)]
pub(crate) enum TrayAction {
    /// Show the window.
    Show,
    /// Resume or suspend typing.
    ToggleOutput,
    /// Connect to the device again.
    Reconnect,
    /// End the application.
    Quit,
}

/// State of the GUI.
pub(crate) struct App {
    /// Receives the events of the engine thread.
    events: mpsc::Receiver<Event>,
    /// Sends changes to the engine thread.
    controls: mpsc::Sender<Control>,
    /// Configuration, profile and dictionaries in use.
    pub session: Session,
    /// Whether the engine types translations.
    pub output_enabled: bool,
    /// What outlasts the run, or `None` if nothing does, as in tests.
    state: Option<AppState>,
    /// Configuration directory to switch to in its text field.
    pub config_dir: String,
    /// URL of the plugin to install in its text field.
    pub plugin_url: String,
    /// Installation or update of plugins under way.
    installing: Option<Installing>,
    /// Source that is fetched or removed, until the plugins are read again after it.
    source_change: Option<SourceChange>,
    /// What the last installation or update did, until the user closes the notice of it.
    pub installed: Option<Installed>,
    /// Why the last installation or update failed, if it did.
    pub install_error: Option<InstallFailure>,
    /// Installs or updates plugins, passing on each line that it prints. Tests replace it.
    pub install_plugin: RunCommand,
    /// Returns the folder for the plugin of a URL if something is there. Tests replace it.
    pub taken_dir: fn(&str) -> Option<PathBuf>,
    /// Plugin that the user is asked whether to replace, if any.
    pub replaced_plugin: Option<ReplacedPlugin>,
    /// Folder of the plugin that the user is asked whether to uninstall.
    pub uninstalled_plugin: Option<PathBuf>,
    /// Dictionary selected in the list, which stays selected as it moves.
    pub selected_dictionary: Option<DictionarySource>,
    /// Dictionary that the user renames, if any.
    pub named_dictionary: Option<NamedDictionary>,
    /// Changes of the dictionaries to undo and to do again.
    history: History,
    /// Asks the user for dictionary files, starting from a directory. Tests replace the dialog.
    pub pick_files: fn(&Path) -> Vec<PathBuf>,
    /// Asks the user for one dictionary file, as `pick_files` does for any number.
    pub pick_file: fn(&Path) -> Option<PathBuf>,
    /// Asks the user for a configuration directory, as `pick_files` does for dictionary files.
    pub pick_folder: fn(&Path) -> Option<PathBuf>,
    /// Shows a directory in the file manager. Tests replace it.
    pub show_folder: fn(&Path) -> io::Result<()>,
    /// Entry of the system that starts Qlover at login, if it can have one, and whether it is
    /// there.
    pub startup: Option<(Startup, bool)>,
    /// New versions, or `None` if something else updates Qlover, as a package manager.
    pub updates: Option<Updates>,
    /// Feedback that the user writes, or `None` if there is no server for it.
    pub feedback: Option<FeedbackForm>,
    /// Change of the session under way, during which nothing else may change it.
    loading: Option<Loading>,
    /// What to do after that change, in order.
    deferred: VecDeque<Task>,
    /// Profile that is in use once all that is done.
    next_profile: Option<String>,
    /// Settings that change once all that is done, in order.
    next_settings: Vec<Setting>,
    /// Searches of the lookup without an answer yet.
    searches: Cell<usize>,
    /// How many of them are in dictionaries that others took the place of.
    old_searches: usize,
    /// Context to draw again with, once the first frame starts.
    ctx: Option<egui::Context>,
    /// Profile that the user names in the list, if any.
    pub named_profile: Option<NamedProfile>,
    /// Whether the user is asked to confirm removing the profile in use.
    pub removing_profile: bool,
    /// Device whose keymap the user is asked to confirm resetting.
    pub resetting_keymap: Option<Machine>,
    /// Devices that are plugged in or to be read, which none are before the engine thread looks
    /// for them.
    pub devices: Vec<DeviceStatus>,
    /// Permission that typing lacks, if any.
    pub output_permission: Option<Permission>,
    /// Missing permissions whose advice the user hid.
    hidden_permissions: Vec<Permission>,
    /// Whether the user dismissed the welcome.
    welcome_dismissed: bool,
    /// Whether qlover is portable, or `None` if a new user cannot choose.
    pub portable: Option<bool>,
    /// Makes qlover portable or not, and returns the configuration directory from then on. Tests
    /// replace it.
    pub switch_portable: fn(bool) -> io::Result<PathBuf>,
    /// Returns the folders that qlover keeps everything in if it is portable or not. Tests replace
    /// it.
    pub portable_folders: fn(bool) -> Vec<PathBuf>,
    /// Opens the settings that grant a permission. Tests replace it.
    pub open_settings: fn(&Permission) -> io::Result<()>,
    /// Why the engine thread stopped, if it did.
    pub failure: Option<String>,
    /// Chords, oldest first.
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
    /// Last stroke in steno notation with what it translates to, even if it typed nothing.
    pub last_stroke: Option<(String, String)>,
    /// Outlines of the last words.
    pub suggestions: Vec<Suggestion>,
    /// Section of the settings of the profile that shows, or `None` for the first one.
    pub settings_section: Option<&'static str>,
    /// Device whose keymap the settings show, or `None` for the one of the profile.
    pub keymap_machine: Option<Machine>,
    /// Keymaps of the system that the settings show, or `None` for those of the profile.
    pub other_keymaps: Option<SystemKeymaps>,
    /// Device of the last chord, and its keys by their bits.
    pub last_keys: Option<(Machine, u64)>,
    /// Whether strokes show as Plover's paper tape instead of steno notation.
    pub paper_tape: bool,
    /// Whether the settings show.
    pub show_settings: bool,
    /// Page of the settings that shows.
    pub settings_page: SettingsPage,
    /// Settings of the application that the window follows, or `None` before it first shows.
    shown: Option<AppSettings>,
    /// Whether the profile had problems at the start, which the window has to show.
    has_problems: bool,
    /// Whether a tray icon can show the window again.
    pub has_tray: bool,
    /// Whether the window is hidden.
    pub hidden: bool,
    /// Whether the window closes because the application ends.
    quitting: bool,
    /// Open window, if any.
    pub window: Option<Window>,
    /// Whether the open window still has to take the keyboard focus.
    pub focus_window: bool,
    /// Field that the engine was last told to have the focus.
    focus: Option<EntryField>,
    /// Which entries the lookup lists.
    pub lookup: EntryFilter,
    /// Entry being changed, which shows instead of the lookup.
    pub edited: Option<EditedEntry>,
    /// Whether the text field of a text in the lookup still has to take the keyboard focus.
    pub focus_lookup: bool,
    /// Entries that the lookup lists, and how many there are with those it leaves out.
    pub found_entries: (Vec<FoundEntry>, usize),
    /// Entries of the dictionary that the user views, or `None` until the engine lists them.
    pub viewed: Option<Vec<FoundEntry>>,
    /// Why the last change of an entry failed.
    pub entry_error: Option<String>,
    /// What the outline and the text of a new or changed entry map to.
    pub entry_info: (String, String),
}

/// Returns the dialog of the system for dictionary files.
fn dictionary_dialog(title: &str, dir: &Path) -> rfd::FileDialog {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(fl!("pick-filter"), &["json", "modal"])
        .set_directory(dir)
}

/// Asks the user for dictionary files to add.
fn pick_files(dir: &Path) -> Vec<PathBuf> {
    let dialog = dictionary_dialog(&fl!("pick-dictionaries"), dir);
    dialog.pick_files().unwrap_or_default()
}

/// Asks the user for one dictionary file, for a place among the others.
fn pick_file(dir: &Path) -> Option<PathBuf> {
    dictionary_dialog(&fl!("pick-dictionary"), dir).pick_file()
}

/// Asks the user for a configuration directory.
fn pick_folder(dir: &Path) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(fl!("pick-folder"))
        .set_directory(dir)
        .pick_folder()
}

/// Shows a directory in the file manager of the system, without waiting for it.
fn show_folder(dir: &Path) -> io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = Command::new(program).arg(dir).spawn()?;
    // Its status tells nothing, as Explorer fails even when it opens, but it has to be waited for.
    thread::spawn(move || child.wait());
    Ok(())
}

/// Command on plugins that runs in another thread.
struct Installing {
    /// Command, as in [`RunCommand`].
    command: &'static str,
    /// URL, name or folder that the command is run on.
    target: String,
    /// Source that the command is run on, if it is on one.
    source: Option<String>,
    /// Receives what the command tells.
    events: mpsc::Receiver<Installation>,
}

/// Optional source of a plugin that is fetched or removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceChange {
    /// Folder of the plugin.
    pub plugin: PathBuf,
    /// Name of the source.
    pub name: String,
    /// Whether it is fetched, instead of removed.
    pub fetched: bool,
}

/// Why a command on plugins failed.
#[derive(Debug)]
pub(crate) struct InstallFailure {
    /// What the command was to do, as `installed`.
    pub done: &'static str,
    /// Folder of the plugin, if it was only a source of it.
    pub plugin: Option<PathBuf>,
    /// Name of the source, if it was only that.
    pub source: Option<String>,
    /// Reason.
    pub error: CommandError,
}

/// Plugin to replace with a new copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplacedPlugin {
    /// Folder of the plugin.
    pub dir: PathBuf,
    /// URL to install from, or the name of the plugin to clone it from where it came from.
    target: String,
}

/// Plugins that were just installed, updated or uninstalled, or a source whose change left a
/// problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    /// Name of the plugin or source, or `all plugins`.
    pub name: String,
    /// What was done to it, as `installed`.
    pub done: &'static str,
    /// Folder of the plugin, if it was only a source of it.
    pub plugin: Option<PathBuf>,
    /// Whether it was installed from the welcome.
    pub from_welcome: bool,
    /// Why the system in use does not load with it, if it does not.
    pub problem: Option<String>,
}

/// What the installation of a plugin tells.
enum Installation {
    /// It printed a line.
    Line(String),
    /// It ended.
    Done(Result<(), CommandError>),
}

/// Opens the settings that grant a permission, with qlover listed in them.
fn open_settings(permission: &Permission) -> io::Result<()> {
    permission.prompt();
    permission.open_settings()
}

impl App {
    /// Creates an [`App`] of an engine thread.
    pub(crate) fn new(
        session: Session,
        events: mpsc::Receiver<Event>,
        controls: mpsc::Sender<Control>,
    ) -> Self {
        Self {
            events,
            controls,
            output_enabled: true,
            state: None,
            loading: None,
            deferred: VecDeque::new(),
            next_profile: None,
            next_settings: Vec::new(),
            searches: Cell::new(0),
            old_searches: 0,
            ctx: None,
            config_dir: String::new(),
            plugin_url: String::new(),
            installing: None,
            source_change: None,
            installed: None,
            install_error: None,
            install_plugin: child::run_command,
            taken_dir: PluginCommand::taken_dir,
            replaced_plugin: None,
            uninstalled_plugin: None,
            selected_dictionary: None,
            named_dictionary: None,
            history: History::default(),
            pick_files,
            pick_file,
            pick_folder,
            show_folder,
            startup: None,
            updates: None,
            feedback: None,
            named_profile: None,
            removing_profile: false,
            resetting_keymap: None,
            devices: Vec::new(),
            output_permission: None,
            hidden_permissions: Vec::new(),
            welcome_dismissed: false,
            portable: None,
            switch_portable: portable::switch,
            portable_folders: portable::folders,
            open_settings,
            failure: None,
            chords: VecDeque::new(),
            messages: VecDeque::new(),
            log_tab: LogTab::Lookup,
            unread_errors: 0,
            strokes: 0,
            board: session.board(),
            paper: String::new(),
            last_stroke: None,
            suggestions: Vec::new(),
            settings_section: None,
            keymap_machine: None,
            other_keymaps: None,
            last_keys: None,
            paper_tape: false,
            show_settings: false,
            settings_page: SettingsPage::Profiles,
            shown: None,
            has_problems: false,
            has_tray: false,
            hidden: false,
            quitting: false,
            window: None,
            focus_window: false,
            focus: None,
            lookup: EntryFilter::default(),
            edited: None,
            focus_lookup: false,
            found_entries: (Vec::new(), 0),
            viewed: None,
            entry_error: None,
            entry_info: (String::new(), String::new()),
            session,
        }
    }

    /// Returns the pages of the settings in order, without the one for feedback if there is no
    /// server for it.
    pub(crate) fn settings_pages(&self) -> impl Iterator<Item = SettingsPage> + use<> {
        let has_feedback = self.feedback.is_some();
        let pages = SettingsPage::ALL.into_iter();
        pages.filter(move |page| has_feedback || *page != SettingsPage::Feedback)
    }

    /// Tells which version of qlover started, in the messages.
    pub(crate) fn greet(&mut self) {
        self.push(Entry::Message(fl!("log-started", name = Args::TITLE)));
    }

    /// Shows the problems of the profile that qlover starts with, if any, in a window that does not
    /// start minimized.
    ///
    /// The welcome tells of a missing system instead if it offers to install one.
    pub(crate) fn report(&mut self, mut problems: Vec<Arc<ConfigError>>) {
        self.has_problems |= !problems.is_empty();
        if self.shows_welcome() {
            problems.retain(|e| !matches!(**e, ConfigError::UnknownSystem { .. }));
        }
        if !problems.is_empty() {
            self.log_tab = LogTab::Messages;
        }
        for problem in problems {
            self.fail(&fl!("log-profile-problem"), problem);
        }
    }

    /// Returns the kinds of devices that are read, and how well the devices work.
    pub(crate) fn connection(&self) -> (String, Health) {
        let (_, health) = input::summary(&self.devices);
        (names::inputs(&self.session.inputs()), health)
    }

    /// Returns the permissions that typing and the devices lack.
    pub(crate) fn missing_permissions(&self) -> Vec<Permission> {
        let devices = self.devices.iter().filter_map(DeviceStatus::error);
        let mut missing = Vec::from_iter(self.output_permission.clone());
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

    /// Opens the settings that grant a permission.
    pub(crate) fn grant(&mut self, permission: &Permission) {
        if let Err(e) = (self.open_settings)(permission) {
            self.push(Entry::Error(fl!(
                "log-settings-not-opened",
                error = e.to_string()
            )));
        }
    }

    /// Asks something of the engine thread.
    fn send(&self, control: Control) {
        // This fails only once the engine thread stopped, which `failure` tells the user.
        let _ = self.controls.send(control);
    }

    /// Makes the window follow the settings of the application, if they changed.
    fn follow_app(&mut self, ctx: &egui::Context) {
        let app = self.session.config().app();
        if self.shown == Some(app) {
            return;
        }
        i18n::show(app.language);
        ctx.set_theme(match app.appearance {
            Appearance::System => egui::ThemePreference::System,
            Appearance::Light => egui::ThemePreference::Light,
            Appearance::Dark => egui::ThemePreference::Dark,
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if app.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
        if self.shown.is_none() && app.start_minimized && !self.has_problems {
            if self.keeps_running() {
                self.hide(ctx);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        }
        self.shown = Some(app);
    }

    /// Returns whether the application goes on once the window closes.
    fn keeps_running(&self) -> bool {
        self.has_tray && self.session.config().app().keep_running
    }

    /// Hides the window, which leaves the tray icon.
    fn hide(&mut self, ctx: &egui::Context) {
        self.hidden = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    /// Shows the window above others and focuses it.
    fn show(&mut self, ctx: &egui::Context) {
        if self.hidden {
            self.hidden = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        // A minimized window does not take the focus.
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Takes in whether a tray icon can show the window again, and shows it if it is hidden with no
    /// other way back.
    pub(crate) fn tray_shows_window(&mut self, shows: bool, ctx: &egui::Context) {
        self.has_tray = shows;
        if self.hidden && !shows {
            self.show(ctx);
        }
    }

    /// Does what the user picked in the menu of the tray icon.
    pub(crate) fn tray_action(&mut self, action: TrayAction, ctx: &egui::Context) {
        match action {
            TrayAction::Show => self.request(EngineRequest::Focus, ctx),
            TrayAction::ToggleOutput => self.set_output(!self.output_enabled),
            TrayAction::Reconnect => self.request(EngineRequest::ReconnectMachine, ctx),
            TrayAction::Quit => self.request(EngineRequest::Quit, ctx),
        }
    }

    /// Takes in the events of the engine thread, and follows the settings of the application.
    pub(crate) fn receive(&mut self, ctx: &egui::Context) {
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        self.finish_loading(ctx);
        self.finish_installing();
        self.follow_app(ctx);
        self.follow_updates(ctx);
        self.follow_feedback();
        while let Ok(event) = self.events.try_recv() {
            self.event(event, ctx);
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && !self.quitting && self.keeps_running() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide(ctx);
        }
    }

    /// Changes the session in another thread, as reading files takes long, and then does something
    /// with the result. The rest of the window goes on, but nothing else may change the session.
    fn load<T: Send + 'static>(
        &mut self,
        what: Reading,
        change: impl FnOnce(&mut Session) -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        if self.loading.is_some() {
            let task = |app: &mut Self, _: &egui::Context| app.load(what, change, done);
            self.deferred.push_back(Box::new(task));
            return;
        }
        let (tx, result) = mpsc::channel();
        let mut session = self.session.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let changed = change(&mut session);
            let task: Task = Box::new(|app, _| done(app, changed));
            // The window may be closed by now.
            let _ = tx.send((session, task));
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
        self.loading = Some(Loading { result, what });
        // The controls drawn before this one still show the old value.
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }

    /// Goes on with the session that another thread changed, if it is done.
    fn finish_loading(&mut self, ctx: &egui::Context) {
        while let Some(loading) = &self.loading {
            match loading.result.try_recv() {
                Ok((session, task)) => {
                    self.loading = None;
                    self.session = session;
                    task(self, ctx);
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    let message = fl!("log-crashed", what = loading.what.to_string());
                    self.loading = None;
                    self.source_change = None;
                    self.push(Entry::Error(message));
                }
            }
            while self.loading.is_none()
                && let Some(task) = self.deferred.pop_front()
            {
                task(self, ctx);
            }
        }
        if self.deferred.is_empty() {
            self.next_profile = None;
            self.next_settings.clear();
        }
    }

    /// Does something once no other thread changes the session, whose changes would drop it.
    fn when_loaded(&mut self, act: impl FnOnce(&mut Self) + Send + 'static) {
        if self.loading.is_some() {
            self.deferred.push_back(Box::new(|app, _| act(app)));
        } else {
            act(self);
        }
    }

    /// Does something to the profile that shows as the one in use once it is, or logs why not.
    fn when_in_use(&mut self, what: &str, act: impl FnOnce(&mut Self) + Send + 'static) {
        let (what, profile) = (what.to_owned(), self.shown_profile().to_owned());
        self.when_loaded(move |app| {
            if app.session.profile_name() == profile {
                act(app);
            } else {
                let message = fl!("log-not-in-use", what = what, profile = profile);
                app.push(Entry::Error(message));
            }
        });
    }

    /// Returns what is being read, during which nothing may change the session.
    pub(crate) fn loading(&self) -> Option<&Reading> {
        self.loading.as_ref().map(|loading| &loading.what)
    }

    /// Returns the profile to show as the one in use, which is the next one while it is read.
    pub(crate) fn shown_profile(&self) -> &str {
        match (&self.next_profile, self.loading()) {
            (Some(name), _) | (None, Some(Reading::Profile(name))) => name,
            _ => self.session.profile_name(),
        }
    }

    /// Returns the value to show for a setting, which is the next one while it is read.
    pub(crate) fn shown_setting(&self, setting: Setting) -> Setting {
        let mut next = self.next_settings.iter().rev();
        if let Some(next) = next.find(|next| next.key() == setting.key()) {
            return next.clone();
        }
        match self.loading() {
            Some(Reading::Setting(next)) if next.key() == setting.key() => match next {
                Setting::System(system) => Setting::System(self.session.config().full_name(system)),
                _ => next.clone(),
            },
            _ => setting,
        }
    }

    /// Takes in an event of the engine thread.
    fn event(&mut self, event: Event, ctx: &egui::Context) {
        match event {
            Event::Connected(device) => {
                self.push(Entry::Message(fl!(
                    "log-connected",
                    device = device.to_string()
                )));
            }
            Event::NotConnected(e) => self.push(Entry::Error(e.to_string())),
            Event::Devices(devices) => {
                self.devices = devices;
                self.forget_granted();
            }
            Event::Command(EngineCommand::Translated {
                stroke,
                paper,
                output,
                translation,
                ..
            }) => {
                self.paper.clone_from(&paper);
                let translation = output::summary(&translation);
                self.last_stroke = Some((stroke.clone(), translation.clone()));
                self.strokes += 1;
                self.push(Entry::Stroke {
                    stroke,
                    paper,
                    output: translation,
                });
                // `{PLOVER:quit}` works while typing is suspended too.
                for request in output.iter().filter_map(EngineRequest::of) {
                    self.request(request, ctx);
                }
            }
            Event::Keys(machine, bits) => self.last_keys = Some((machine, bits)),
            Event::Request(request) => self.request(request, ctx),
            Event::Command(EngineCommand::NotTranslated(message)) => {
                self.push(Entry::NotTranslated(message));
            }
            Event::Command(EngineCommand::Disconnected(device)) => {
                self.push(Entry::Message(fl!(
                    "log-disconnected",
                    device = device.to_string()
                )));
            }
            // The words of a field in a window are not those of the text.
            Event::Suggestions(found) if self.focus.is_none() && !found.is_empty() => {
                self.suggestions = found;
            }
            Event::Suggestions(_) => {}
            Event::FoundEntries(found, count) => {
                self.searches.set(self.searches.get().saturating_sub(1));
                // The indices of the dictionaries in it may name others now, or none.
                if self.old_searches > 0 {
                    self.old_searches -= 1;
                } else {
                    self.found_entries = (found, count);
                }
            }
            Event::ViewedEntries(entries) => self.viewed = Some(entries),
            Event::LastEntry(last) => self.open_add_translation(last),
            Event::EntryInfo(outline_info, text_info) => {
                self.entry_info = (outline_info, text_info);
            }
            Event::OutputFailed(reason) | Event::LogFailed(reason) => {
                self.push(Entry::Error(reason));
            }
            Event::UntypableEntries(counts) => self.session.set_untypable(counts),
            Event::OutputPermission(missing) => {
                self.push(match &missing {
                    Some(permission) => Entry::Error(fl!(
                        "log-cannot-type",
                        reason = names::permission(permission)
                    )),
                    None => Entry::Message(fl!("log-can-type")),
                });
                self.output_permission = missing;
                self.forget_granted();
            }
            Event::OutputEnabled(enabled) => {
                self.output_enabled = enabled;
                self.push(Entry::Message(if enabled {
                    fl!("log-steno-enabled")
                } else {
                    fl!("log-steno-disabled")
                }));
                if let Some(Err(e)) = self.state.as_mut().map(|s| s.set_steno(enabled)) {
                    self.fail(&fl!("log-state-not-saved"), e);
                }
            }
            Event::Failed(reason) => {
                log::error!("{reason}");
                self.push(Entry::Error(fl!(
                    "log-engine-stopped",
                    reason = reason.as_str()
                )));
                self.failure = Some(reason);
            }
        }
    }

    /// Does what a `{PLOVER:…}` command asks of the frontend.
    pub(crate) fn request(&mut self, request: EngineRequest, ctx: &egui::Context) {
        if self.loading.is_some() && request != EngineRequest::Quit {
            let task = |app: &mut Self, ctx: &egui::Context| app.request(request, ctx);
            self.deferred.push_back(Box::new(task));
            return;
        }
        match request {
            EngineRequest::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            EngineRequest::Lookup => {
                self.show(ctx);
                self.start_lookup();
            }
            EngineRequest::AddTranslation => {
                self.show(ctx);
                self.ask_add_translation();
            }
            EngineRequest::Configure => {
                self.show(ctx);
                self.show_settings = true;
                self.settings_page = SettingsPage::Profiles;
            }
            // The suggestions always show.
            EngineRequest::Suggestions | EngineRequest::Focus => self.show(ctx),
            EngineRequest::ReloadDictionaries => self.reload_dictionaries(),
            EngineRequest::ReloadConfig => self.reload_config(),
            EngineRequest::SetConfig(options) => match Setting::from_command(&options) {
                Ok(settings) => settings.into_iter().for_each(|s| self.set(s)),
                Err(e) => self.fail(&fl!("log-settings-not-changed"), e),
            },
            EngineRequest::ReconnectMachine => {
                self.reload_dictionaries();
                self.send(Control::Reconnect);
            }
        }
    }

    /// Opens a window, whose first field takes the focus.
    fn open(&mut self, window: Window) {
        self.window = Some(window);
        self.focus_window = true;
        self.viewed = None;
        self.entry_info = (String::new(), String::new());
    }

    /// Shows the lookup, empties it and gives the field of a text the focus, closing the open
    /// window.
    pub(crate) fn start_lookup(&mut self) {
        self.window = None;
        self.lookup = EntryFilter::default();
        self.edited = None;
        self.entry_error = None;
        self.find_entries();
        self.log_tab = LogTab::Lookup;
        self.show_settings = false;
        self.focus_lookup = true;
    }

    /// Shows the tab of the dictionaries, also from the settings.
    pub(crate) fn show_dictionaries(&mut self) {
        self.show_settings = false;
        self.log_tab = LogTab::Dictionaries;
    }

    /// Opens the window that lists the entries of a dictionary, by its index.
    fn open_view(&mut self, index: usize) {
        let source = self.session.dictionaries()[index].source.clone();
        let filter = EntryFilter::default();
        self.selected_dictionary = None;
        self.open(Window::View {
            source: source.clone(),
            filter: filter.clone(),
        });
        self.view_entries(&source, &filter);
    }

    /// Lists the entries of a dictionary that a filter finds, and returns whether the profile has
    /// the dictionary.
    pub(crate) fn view_entries(&self, source: &DictionarySource, filter: &EntryFilter) -> bool {
        let mut dictionaries = self.session.dictionaries().iter();
        let index = dictionaries.position(|d| d.source == *source);
        if let Some(index) = index {
            self.send(Control::ViewEntries(index, filter.clone()));
        }
        index.is_some()
    }

    /// Finds the entries of the lookup.
    pub(crate) fn find_entries(&self) {
        self.searches.set(self.searches.get() + 1);
        self.send(Control::FindEntries(self.lookup.clone()));
    }

    /// Starts to change an entry that the lookup found.
    pub(crate) fn edit_entry(&mut self, entry: FoundEntry) {
        let edited = EditedEntry {
            outline: entry.outline.to_string(),
            text: entry.text.clone(),
            entry,
        };
        self.describe_entry(&edited.outline, &edited.text);
        self.edited = Some(edited);
        self.entry_error = None;
        self.focus_lookup = true;
    }

    /// Goes back from the entry being changed to the lookup.
    pub(crate) fn stop_editing(&mut self) {
        self.edited = None;
        self.entry_error = None;
        self.focus_lookup = true;
    }

    /// Closes the open window.
    pub(crate) fn close_window(&mut self) {
        self.window = None;
        if let Some(edited) = &self.edited {
            self.describe_entry(&edited.outline, &edited.text);
        }
    }

    /// Saves an entry as the user changed it, and returns whether it could be.
    pub(crate) fn replace_entry(&mut self, edited: &EditedEntry) -> bool {
        let EditedEntry {
            entry,
            outline,
            text,
        } = edited;
        let result = self.session.replace_entry(entry, outline, text);
        self.entry_changed(result, &fl!("log-not-changed"))
    }

    /// Removes an entry from its dictionary file.
    pub(crate) fn remove_entry(&mut self, entry: &FoundEntry) {
        let result = self.session.remove_entry(entry);
        self.entry_changed(result, &fl!("log-not-removed"));
    }

    /// Passes on a change of an entry and logs it, or shows why it failed. Returns whether it
    /// succeeded.
    fn entry_changed(
        &mut self,
        result: Result<(String, Update), EntryError>,
        failure: &str,
    ) -> bool {
        match result {
            Ok((message, update)) => {
                self.entry_error = None;
                self.send(Control::Update(update));
                self.find_entries();
                self.entry_edited(message);
                true
            }
            Err(e) => {
                let message = format!("{failure}: {:#}", anyhow::Error::from(e));
                self.entry_error = Some(message.clone());
                self.push(Entry::Error(message));
                false
            }
        }
    }

    /// Logs a change of an entry, and remembers it to undo.
    fn entry_edited(&mut self, message: String) {
        self.push(Entry::Message(message.clone()));
        self.history.entry_changed(message);
    }

    /// Makes the lookup and the open window follow the dictionaries, as an index may name another
    /// one now.
    fn follow_dictionaries(&mut self) {
        self.edited = None;
        self.entry_error = None;
        self.found_entries = (Vec::new(), 0);
        self.old_searches = self.searches.get();
        self.find_entries();
        match &mut self.window {
            Some(Window::AddTranslation { target, .. }) => {
                *target = self.session.writable().first().map(|w| w.0);
            }
            Some(Window::View { source, filter }) => {
                let (source, filter) = (source.clone(), filter.clone());
                if !self.view_entries(&source, &filter) {
                    self.window = None;
                }
            }
            None => {}
        }
    }

    /// Opens the add-translation window once the engine tells what to fill in.
    pub(crate) fn ask_add_translation(&mut self) {
        self.set_focus(None);
        self.send(Control::LastEntry);
    }

    /// Opens the add-translation window with the last stroke or word filled in.
    fn open_add_translation(&mut self, last: Option<(EntryField, String)>) {
        let (outline, text) = match last {
            Some((EntryField::Outline, outline)) => (outline, String::new()),
            Some((EntryField::Text, text)) => (String::new(), text),
            None => (String::new(), String::new()),
        };
        let target = self.session.writable().first().map(|w| w.0);
        self.describe_entry(&outline, &text);
        self.open(Window::AddTranslation {
            outline,
            text,
            target,
        });
    }

    /// Tells the engine which field has the focus, if it changed.
    pub(crate) fn set_focus(&mut self, field: Option<EntryField>) {
        if self.focus != field {
            self.focus = field;
            self.send(Control::Focus(field));
        }
    }

    /// Looks up what the outline and the text of the add-translation window map to.
    pub(crate) fn describe_entry(&self, outline: &str, text: &str) {
        self.send(Control::DescribeEntry(outline.to_owned(), text.to_owned()));
    }

    /// Adds an entry to a dictionary file, by the index of the dictionary, and to the engine.
    pub(crate) fn save_entry(&mut self, target: Option<usize>, outline: &str, text: &str) {
        // Without a target, an index past the end gives the error that no dictionary takes the
        // entry.
        let added = self
            .session
            .add_entry(target.unwrap_or(usize::MAX), outline, text);
        match added {
            Ok((message, update)) => {
                self.send(Control::Update(update));
                self.find_entries();
                self.entry_edited(message);
            }
            Err(e) => self.fail(&fl!("log-not-added"), e),
        }
    }

    /// Returns whether to welcome the user, who has no system yet.
    pub(crate) fn shows_welcome(&self) -> bool {
        !self.welcome_dismissed && self.session.needs_default_plugin()
    }

    /// Hides the welcome, also in later runs.
    pub(crate) fn dismiss_welcome(&mut self) {
        self.welcome_dismissed = true;
        if let Some(Err(e)) = self.state.as_mut().map(AppState::dismiss_welcome) {
            self.fail(&fl!("log-state-not-saved"), e);
        }
    }

    /// Returns the place to keep the settings and plugins that is not in use.
    pub(crate) fn other_place(&self) -> OtherPlace {
        portable::other_place(self.portable, self.session.config())
    }

    /// Keeps the settings and plugins next to the program, or in the folders of the user.
    pub(crate) fn set_portable(&mut self, portable: bool) {
        let dir = match (self.switch_portable)(portable) {
            Ok(dir) => dir,
            Err(e) => {
                self.fail(&fl!("log-place-not-changed"), e);
                self.log_tab = LogTab::Messages;
                return;
            }
        };
        self.portable = Some(portable);
        if let (Some(state), Some(path)) = (&mut self.state, Config::default_state_path())
            && let Err(e) = state.move_to(path)
        {
            self.fail(&fl!("log-state-not-saved"), e);
        }
        self.load(
            Reading::Other(fl!("reading-config")),
            move |session| Ok(session.start_in(&dir)?),
            |app, started: anyhow::Result<_>| {
                let (update, problems) = started.map_or_else(
                    |e| (Err(e), Vec::new()),
                    |(update, problems)| (Ok(update), problems),
                );
                app.reloaded(update, &fl!("reading-config"));
                app.report(problems);
            },
        );
    }

    /// Goes on with the state of the last run, and saves changes of it.
    pub(crate) fn restore(&mut self, state: AppState) {
        self.set_output(state.steno());
        self.welcome_dismissed = state.welcome_dismissed();
        if let Some(form) = &mut self.feedback {
            state.feedback_name().clone_into(&mut form.name);
        }
        self.state = Some(state);
    }

    /// Resumes or suspends typing.
    pub(crate) fn set_output(&mut self, enabled: bool) {
        self.send(Control::Output(enabled));
    }

    /// Applies a [`Change`] to the engine and logs it, with why it was not saved if it was not.
    fn apply(&mut self, change: Change, message: &str) {
        self.send(Control::Update(change.update));
        match change.saved {
            Ok(()) => self.push(Entry::Message(message.to_owned())),
            Err(e) => self.fail(&fl!("log-not-saved", what = message), e),
        }
        self.report_ignored();
    }

    /// Changes a setting and saves it to the profile.
    pub(crate) fn set(&mut self, setting: Setting) {
        let message = fl!(
            "log-setting",
            setting = names::setting(&setting),
            value = setting.to_string()
        );
        if self.loading.is_some() {
            self.next_settings.push(setting.clone());
            self.when_in_use(&message, move |app| app.set(setting));
            return;
        }
        let done = move |app: &mut Self, changed: anyhow::Result<Change>| match changed {
            Ok(change) => {
                let another_system = matches!(change.update, Update::System(_));
                app.follow(&change.update);
                app.apply(change, &message);
                if another_system {
                    app.follow_dictionaries();
                }
            }
            Err(e) => app.fail(&fl!("log-not-changed-setting", what = message), e),
        };
        // Only another system reads files.
        if matches!(setting, Setting::System(_)) {
            let what = Reading::Setting(setting.clone());
            self.load(what, |session| Ok(session.set(setting)?), done);
        } else {
            let changed = self.session.set(setting);
            done(self, changed.map_err(Into::into));
        }
    }

    /// Returns the keymaps that the settings show.
    pub(crate) fn shown_keymaps(&self) -> &SystemKeymaps {
        let in_use = self.session.keymaps();
        self.other_keymaps.as_ref().unwrap_or(in_use)
    }

    /// Shows the keymaps of a system in the settings.
    pub(crate) fn show_keymaps_of(&mut self, system: &SystemSource) {
        if system == self.session.system_name() {
            self.other_keymaps = None;
            return;
        }
        match self.session.keymaps_of(system) {
            Ok(keymaps) => self.other_keymaps = Some(keymaps),
            Err(e) => self.fail(&fl!("log-system-not-read", system = system.to_string()), e),
        }
    }

    /// Changes the keymaps of a system by a function, with a message on what it does.
    fn change_keymaps(
        &mut self,
        system: SystemSource,
        message: String,
        change: impl FnOnce(&mut Session, &mut SystemKeymaps) -> Change + Send + 'static,
    ) {
        // A change of the session under way would drop this one.
        if self.loading.is_some() {
            let task = move |app: &mut Self, _: &egui::Context| {
                app.change_keymaps(system, message, change);
            };
            self.deferred.push_back(Box::new(task));
            return;
        }
        // Another system can show since the user made the change.
        let keymaps = if *self.shown_keymaps().system() == system {
            Ok(self.shown_keymaps().clone())
        } else {
            self.session.keymaps_of(&system)
        };
        let mut keymaps = match keymaps {
            Ok(keymaps) => keymaps,
            Err(e) => {
                self.fail(&fl!("log-not-changed-setting", what = message), e);
                return;
            }
        };
        let change = change(&mut self.session, &mut keymaps);
        if let Some(other) = &mut self.other_keymaps
            && *other.system() == system
        {
            *other = keymaps;
        }
        let message = if system == *self.session.system_name() {
            message
        } else {
            fl!("log-in-system", what = message, system = system.to_string())
        };
        self.follow(&change.update);
        self.apply(change, &message);
    }

    /// Changes the steno key that a key of a device presses in a system, by the bit of the key.
    pub(crate) fn set_key(
        &mut self,
        system: SystemSource,
        machine: Machine,
        bit: usize,
        key: Option<LetterWithSide>,
    ) {
        let name = machine.key_name(bit).unwrap_or_default();
        let pressed = key.map_or_else(|| fl!("keymap-nothing"), |key| key.to_string());
        let message = fl!(
            "log-key",
            machine = names::machine(machine),
            name = name,
            pressed = pressed
        );
        self.change_keymaps(system, message, move |session, keymaps| {
            session.set_key(keymaps, machine, bit, key)
        });
    }

    /// Makes the keys of a device press what the system that shows maps them to again.
    pub(crate) fn reset_keymap(&mut self, machine: Machine) {
        self.resetting_keymap = None;
        let system = self.shown_keymaps().system().clone();
        let message = fl!("log-keymap-reset", machine = names::machine(machine));
        self.change_keymaps(system, message, move |session, keymaps| {
            session.reset_keymap(keymaps, machine)
        });
    }

    /// Changes a setting of the application and saves it.
    pub(crate) fn set_app(&mut self, setting: AppSetting) {
        if self.loading.is_some() {
            // The other thread could read a file that is only written in part.
            self.session.show_app(setting);
            return self.when_loaded(move |app| app.set_app(setting));
        }
        let message = fl!(
            "log-setting",
            setting = names::app_setting(setting),
            value = setting.to_string()
        );
        match self.session.set_app(setting) {
            Ok(()) => self.push(Entry::Message(message)),
            Err(e) => self.fail(&fl!("log-not-saved", what = message), e),
        }
    }

    /// Shows what an [`Update`] of the session changed.
    fn follow(&mut self, update: &Update) {
        if matches!(update, Update::System(_) | Update::Reload(..)) {
            // The file can have other keymaps now.
            self.other_keymaps = None;
        }
        if matches!(update, Update::System(_)) {
            self.window = None;
            self.set_focus(None);
            self.paper.clear();
            self.suggestions.clear();
        }
        self.history.follow(&self.session, update);
        self.board = self.session.board();
    }

    /// Takes the entry of the system that starts Qlover at login, if there can be one.
    pub(crate) fn set_startup(&mut self, startup: Option<Startup>) {
        self.startup = startup.map(|startup| {
            let is_on = startup.is_on();
            (startup, is_on)
        });
    }

    /// Has the system start Qlover at login, or not.
    pub(crate) fn start_at_login(&mut self, on: bool) {
        let Some((startup, is_on)) = &mut self.startup else {
            return;
        };
        let result = startup.set(on);
        *is_on = startup.is_on();
        match result {
            Ok(()) => {
                self.push(Entry::Message(if on {
                    fl!("log-login-on")
                } else {
                    fl!("log-login-off")
                }));
            }
            Err(e) => self.fail(&fl!("log-login-not-changed"), e),
        }
    }

    /// Switches to a profile of the configuration.
    pub(crate) fn switch_profile(&mut self, name: &str) {
        let name = name.to_owned();
        self.next_profile = Some(name.clone());
        let what = Reading::Profile(name.clone());
        // Reading a profile changes nothing, so one that the user already left for this one can be
        // dropped.
        if matches!(self.loading(), Some(Reading::Profile(_))) && self.deferred.is_empty() {
            self.loading = None;
        }
        self.reload(what, move |session| Ok(session.switch_profile(&name)?));
    }

    /// Shows the text field that names a new profile, which has the default settings or is a copy
    /// of the one in use.
    pub(crate) fn ask_new_profile(&mut self) {
        self.show_settings = true;
        self.settings_page = SettingsPage::Profiles;
        self.named_profile = Some(NamedProfile {
            profile: ProfileToName::New,
            typed: String::new(),
            takes_focus: true,
            failure: None,
        });
    }

    /// Shows the text field that renames a profile in its place.
    pub(crate) fn ask_rename_profile(&mut self, name: String) {
        self.named_profile = Some(NamedProfile {
            typed: name.clone(),
            profile: ProfileToName::Old(name),
            takes_focus: true,
            failure: None,
        });
    }

    /// Returns why a profile cannot have the name that the user typed, if so.
    pub(crate) fn naming_problem(&self, named: &NamedProfile) -> Option<String> {
        let typed = named.typed.trim();
        if let Some((name, why)) = &named.failure
            && name == typed
        {
            return Some(why.clone());
        }
        match &named.profile {
            ProfileToName::Old(name) if typed == name => None,
            ProfileToName::Old(_) if typed.is_empty() => Some(fl!("profile-name-blank")),
            _ => {
                let names = self.session.config().profile_names();
                let is_taken = names.contains(&typed);
                is_taken.then(|| fl!("profile-name-taken", name = typed))
            }
        }
    }

    /// Takes the name that the user typed for a profile, unless they cancel. The text field stays
    /// after enter if the profile cannot have that name.
    pub(crate) fn end_naming(&mut self, end: NamingEnd) {
        let Some(mut named) = self.named_profile.take() else {
            return;
        };
        if end == NamingEnd::Cancel {
            return;
        }
        let typed = named.typed.trim().to_owned();
        if self.naming_problem(&named).is_none() {
            let result = match &named.profile {
                ProfileToName::Old(name) if typed == *name => Ok(()),
                ProfileToName::Old(name) => self.rename_profile(name, &typed),
                ProfileToName::New if typed.is_empty() => Ok(()),
                ProfileToName::New => self.add_profile(&typed),
            };
            let Err(why) = result else {
                return;
            };
            named.failure = Some((typed, why));
        }
        named.takes_focus = true;
        self.named_profile = (end == NamingEnd::Enter).then_some(named);
    }

    /// Adds a copy of the profile in use, under a name that is not taken, and switches to it.
    pub(crate) fn clone_profile(&mut self) {
        self.when_in_use(&fl!("log-cloning"), Self::clone_profile_in_use);
    }

    /// Adds a copy of the profile in use at once.
    fn clone_profile_in_use(&mut self) {
        let names = self.session.config().profile_names();
        let copy = fl!("profile-copy-name", name = self.session.profile_name());
        let numbered = (2..).map(|i| format!("{copy} {i}"));
        let mut free = std::iter::once(copy.clone()).chain(numbered);
        if let Some(name) = free.find(|name| !names.contains(&name.as_str())) {
            self.copy_profile(name);
        }
    }

    /// Adds a copy of the profile in use and switches to it.
    fn copy_profile(&mut self, name: String) {
        let what = fl!("reading-profile", name = name.as_str());
        self.load(
            Reading::Other(what.clone()),
            move |session| Ok(session.copy_profile(&name)?),
            move |app, update| app.reloaded(update, &what),
        );
    }

    /// Adds a profile with the default settings, at once or once files are read. The one in use
    /// stays so.
    ///
    /// # Errors
    ///
    /// Returns why it could not, which the log tells too.
    pub(crate) fn add_profile(&mut self, name: &str) -> Result<(), String> {
        if self.loading.is_some() {
            let name = name.to_owned();
            self.when_loaded(move |app| _ = app.add_profile(&name));
            return Ok(());
        }
        match self.session.add_profile(name) {
            Ok(()) => {
                self.push(Entry::Message(fl!("log-profile-added", name = name)));
                Ok(())
            }
            Err(e) => {
                let why = Self::describe(e);
                let what = fl!("log-profile-not-added", name = name);
                self.push(Entry::Error(format!("{what}: {why}")));
                Err(why)
            }
        }
    }

    /// Gives a profile another name, at once or once files are read.
    ///
    /// # Errors
    ///
    /// Returns why it could not, which the log tells too.
    pub(crate) fn rename_profile(&mut self, name: &str, new: &str) -> Result<(), String> {
        if self.loading.is_some() {
            let (name, new) = (name.to_owned(), new.to_owned());
            self.when_loaded(move |app| _ = app.rename_profile(&name, &new));
            return Ok(());
        }
        match self.session.rename_profile(name, new) {
            Ok(()) => {
                let new = new.trim();
                self.push(Entry::Message(fl!(
                    "log-profile-renamed",
                    old = name,
                    new = new
                )));
                Ok(())
            }
            Err(e) => {
                let why = Self::describe(e);
                let what = rename_failure(&fl!("reading-profile", name = name), new.trim());
                self.push(Entry::Error(format!("{what}: {why}")));
                Err(why)
            }
        }
    }

    /// Moves a profile in the list.
    pub(crate) fn move_profile(&mut self, name: &str, to: usize) {
        if self.loading.is_some() {
            let name = name.to_owned();
            return self.when_loaded(move |app| app.move_profile(&name, to));
        }
        if let Err(e) = self.session.move_profile(name, to) {
            self.fail(&fl!("log-profile-not-moved", name = name), e);
        }
    }

    /// Asks whether to remove the profile in use.
    pub(crate) fn ask_remove_profile(&mut self) {
        self.when_in_use(&fl!("log-removing"), |app| app.removing_profile = true);
    }

    /// Removes the profile in use, which gives way to the default one.
    pub(crate) fn remove_profile(&mut self) {
        self.removing_profile = false;
        let name = self.session.profile_name().to_owned();
        let removed = name.clone();
        self.load(
            Reading::Other(fl!("reading-other-profile")),
            move |session| Ok(session.remove_profile(&removed)?),
            move |app, update: anyhow::Result<_>| match update {
                Ok(update) => {
                    app.push(Entry::Message(fl!("log-profile-removed", name = name)));
                    if let Some(update) = update {
                        let what = fl!("reading-profile", name = app.session.profile_name());
                        app.reloaded(Ok(update), &what);
                    }
                }
                Err(e) => app.fail(&fl!("log-profile-not-removed", name = name), e),
            },
        );
    }

    /// Saves the strokes of the log to a file as they show, and shows the message on where.
    pub(crate) fn save_paper_tape(&mut self) {
        let lines = self.chords.iter().filter_map(|entry| match entry {
            Entry::Stroke { stroke, paper, .. } => {
                Some(if self.paper_tape { paper } else { stroke }.as_str())
            }
            _ => None,
        });
        match self.session.save_paper_tape(lines) {
            Ok(message) => self.push(Entry::Message(message)),
            Err(e) => self.fail(&fl!("log-strokes-not-saved"), e),
        }
        self.log_tab = LogTab::Messages;
    }

    /// Makes the profile read a kind of device or not.
    pub(crate) fn turn_machine(&mut self, machine: Machine, on: bool) {
        self.set(Setting::Machine(machine, on));
    }

    /// Makes the profile in use the one that qlover starts with.
    pub(crate) fn save_default_profile(&mut self) {
        self.when_in_use(&fl!("log-making-default"), Self::save_profile_in_use);
    }

    /// Makes the profile in use the default one at once.
    fn save_profile_in_use(&mut self) {
        match self.session.save_default_profile() {
            Ok(()) => {
                let name = self.session.profile_name();
                self.push(Entry::Message(fl!("log-profile-default", name = name)));
            }
            Err(e) => self.fail(&fl!("log-profile-default-not-saved"), e),
        }
    }

    /// Does what the user asks for in the list of the dictionaries, and saves a change of them to
    /// the profile.
    pub(crate) fn change_dictionaries(&mut self, action: DictionaryAction) {
        let index = match action {
            DictionaryAction::View(i) => return self.open_view(i),
            DictionaryAction::Rename(i) => return self.ask_rename_dictionary(i),
            DictionaryAction::Enable(i, _)
            | DictionaryAction::Remove(i)
            | DictionaryAction::Move(i, _) => i,
            DictionaryAction::Insert(i, path) => return self.insert_dictionary(i, &path),
            DictionaryAction::InsertFile(i) => {
                if let Some(path) = self.ask_file() {
                    self.insert_dictionary(i, &path);
                }
                return;
            }
        };
        let before = self.session.dictionaries().to_vec();
        let name = self.session.short_name(&before[index].source);
        let name = name.as_str();
        let (change, message) = match action {
            DictionaryAction::Enable(i, true) => (
                self.session.enable_dictionary(i, true),
                fl!("log-dictionary-enabled", name = name),
            ),
            DictionaryAction::Enable(i, false) => (
                self.session.enable_dictionary(i, false),
                fl!("log-dictionary-disabled", name = name),
            ),
            DictionaryAction::Remove(i) => (
                self.session.remove_dictionary(i),
                fl!("log-dictionary-removed", name = name),
            ),
            DictionaryAction::Move(from, to) => (
                self.session.move_dictionary(from, to),
                fl!("log-dictionary-moved", name = name),
            ),
            DictionaryAction::View(_)
            | DictionaryAction::Rename(_)
            | DictionaryAction::Insert(..)
            | DictionaryAction::InsertFile(_) => return,
        };
        self.apply_edit(change, message, before);
    }

    /// Shows the text field that renames the file of a dictionary in its row.
    fn ask_rename_dictionary(&mut self, index: usize) {
        let source = self.session.dictionaries()[index].source.clone();
        let Some((typed, extension)) = source.name_parts() else {
            return;
        };
        self.named_dictionary = Some(NamedDictionary {
            typed,
            extension,
            source,
            takes_focus: true,
        });
    }

    /// Takes the name that the user typed for a dictionary, unless they cancel. The text field
    /// stays after enter if the file cannot be renamed.
    pub(crate) fn end_naming_dictionary(&mut self, end: NamingEnd) {
        let Some(mut named) = self.named_dictionary.take() else {
            return;
        };
        // The list is about to be replaced, so it takes no names.
        if end == NamingEnd::Cancel || self.loading.is_some() {
            return;
        }
        let before = named.source.clone();
        let name = before.name_as_typed(&named.typed);
        let old_name = self.session.short_name(&before);
        match self.session.rename_dictionary(&before, &name) {
            Ok(after) if after == before => {}
            Ok(after) => {
                let message = fl!(
                    "log-dictionary-renamed",
                    old = old_name,
                    new = self.session.short_name(&after)
                );
                self.renamed(&before, &after);
                self.push(Entry::Message(message.clone()));
                self.history.renamed(message, before, after);
            }
            Err(e) => {
                self.fail(&rename_failure(&old_name, &name), e);
                named.takes_focus = true;
                self.named_dictionary = (end == NamingEnd::Enter).then_some(named);
            }
        }
    }

    /// Follows a dictionary to its new name.
    fn renamed(&mut self, before: &DictionarySource, after: &DictionarySource) {
        if self.selected_dictionary.as_ref() == Some(before) {
            self.selected_dictionary = Some(after.clone());
        }
        self.follow_dictionaries();
    }

    /// Returns how a dictionary shows, given its path or name as the user adds it.
    pub(crate) fn short_name(&self, path: &str) -> String {
        DictionarySource::try_from(path.to_owned()).map_or_else(
            |_| path.to_owned(),
            |source| self.session.short_name(&source),
        )
    }

    /// Returns the directory where the user starts to pick dictionary files.
    fn first_dir(&self) -> PathBuf {
        let config = self.session.config();
        let dir = config.dictionaries_dir();
        if dir.is_dir() {
            dir
        } else {
            config.dir().to_owned()
        }
    }

    /// Returns the path of a dictionary file that the user picks, if any.
    fn ask_file(&self) -> Option<String> {
        let file = (self.pick_file)(&self.first_dir())?;
        Some(file.display().to_string())
    }

    /// Adds a dictionary, by its path or name, at an index, and selects it.
    fn insert_dictionary(&mut self, index: usize, path: &str) {
        let before = self.session.dictionaries().to_vec();
        match self.session.insert_dictionary(index, path) {
            Ok(change) => {
                self.apply_edit(
                    change,
                    fl!("log-dictionary-added", name = self.short_name(path)),
                    before,
                );
                self.select_dictionary(index);
            }
            Err(e) => self.fail(&fl!("log-dictionary-not-added", path = path), e),
        }
    }

    /// Selects a dictionary that was just put in its place.
    fn select_dictionary(&mut self, index: usize) {
        self.selected_dictionary = Some(self.session.dictionaries()[index].source.clone());
    }

    /// Applies a change of the dictionaries, which were others before, and remembers it to undo.
    fn apply_edit(&mut self, change: Change, message: String, before: Vec<DictionaryConfig>) {
        self.apply(change, &message);
        self.follow_dictionaries();
        self.history.list_changed(&self.session, message, before);
    }

    /// Returns what the log called the change that is undone next, or done again next, if any can
    /// be.
    pub(crate) fn next_edit(&self, redo: bool) -> Option<&str> {
        // The dictionaries are about to be others.
        if self.loading.is_some() {
            return None;
        }
        self.history.next(&self.session, redo)
    }

    /// Undoes the last change of the dictionaries or their entries, or does the last undone one
    /// again.
    pub(crate) fn edit_again(&mut self, redo: bool) {
        let Some(edit) = self.next_edit(redo).map(str::to_owned) else {
            return;
        };
        let Some((_, result)) = self.history.step(&mut self.session, redo) else {
            return;
        };
        let edit = edit.as_str();
        let message = match (redo, result.is_ok()) {
            (false, true) => fl!("log-undone", edit = edit),
            (false, false) => fl!("log-not-undone", edit = edit),
            (true, true) => fl!("log-redone", edit = edit),
            (true, false) => fl!("log-not-redone", edit = edit),
        };
        match result {
            Ok(Step::List(change)) => {
                self.apply(change, &message);
                self.follow_dictionaries();
            }
            Ok(Step::Name { from, to }) => {
                self.renamed(&from, &to);
                self.push(Entry::Message(message));
            }
            Ok(Step::Entry(update)) => {
                self.send(Control::Update(update));
                self.edited = None;
                self.entry_error = None;
                self.find_entries();
                self.push(Entry::Message(message));
            }
            Err(e) => self.fail(&message, e),
        }
    }

    /// Adds the dictionary files that the user picks.
    pub(crate) fn open_dictionaries(&mut self) {
        for file in (self.pick_files)(&self.first_dir()) {
            self.add_dictionary(&file.display().to_string());
        }
    }

    /// Creates an empty dictionary in the folder of those of the user, and adds it before the
    /// others, so that it takes the new entries.
    pub(crate) fn create_dictionary(&mut self) {
        match self.session.config().create_dictionary() {
            Ok(path) => _ = self.add_dictionary(&path.display().to_string()),
            Err(e) => self.fail(&fl!("log-dictionary-not-created"), e),
        }
    }

    /// Adds a dictionary by its path or name, and returns whether it could be read, or is about to
    /// be after other files.
    pub(crate) fn add_dictionary(&mut self, path: &str) -> bool {
        if self.loading.is_some() {
            let path = path.to_owned();
            let what = fl!("log-adding", path = path.as_str());
            self.when_in_use(&what, move |app| _ = app.add_dictionary(&path));
            return true;
        }
        let before = self.session.dictionaries().to_vec();
        let added = self.session.add_dictionary(path);
        let path = path.trim();
        match added {
            Ok(change) => {
                self.apply_edit(
                    change,
                    fl!("log-dictionary-added", name = self.short_name(path)),
                    before,
                );
                true
            }
            Err(e) => {
                self.fail(&fl!("log-dictionary-not-added", path = path), e);
                false
            }
        }
    }

    /// Switches to the default profile of the configuration directory in the text field.
    pub(crate) fn switch_config_dir(&mut self) {
        let dir = self.config_dir.clone();
        self.load(
            Reading::Other(fl!("reading-config")),
            move |session| Ok(session.switch_dir(&dir)?),
            |app, update| {
                if update.is_ok() {
                    app.config_dir.clear();
                }
                app.reloaded(update, &fl!("reading-config"));
            },
        );
    }

    /// Switches to the configuration directory that the user picks, if any.
    pub(crate) fn open_config_dir(&mut self) {
        if let Some(dir) = (self.pick_folder)(self.session.config().dir()) {
            self.config_dir = dir.display().to_string();
            self.switch_config_dir();
        }
    }

    /// Shows the directory of the dictionaries of the user in the file manager. It is created if
    /// it does not exist, for the user to put dictionaries into.
    pub(crate) fn show_dictionaries_dir(&mut self) {
        let dir = self.session.config().dictionaries_dir();
        if let Err(e) = fs::create_dir_all(&dir).and_then(|()| (self.show_folder)(&dir)) {
            self.fail(&fl!("log-dictionary-folder-not-opened"), e);
        }
    }

    /// Shows the configuration directory in the file manager.
    pub(crate) fn show_config_dir(&mut self) {
        let path = self.session.config().path().to_owned();
        self.show_folder_of(&path, &fl!("log-config-folder-not-opened"));
    }

    /// Shows a directory of plugins in the file manager. That of the user is created if it does not
    /// exist, for the user to put plugins into.
    pub(crate) fn show_plugins_dir(&mut self, dir: &PluginsDir) {
        let created = match dir {
            PluginsDir::User(path) => fs::create_dir_all(path),
            _ => Ok(()),
        };
        if let Err(e) = created.and_then(|()| (self.show_folder)(dir.path())) {
            self.fail(&fl!("log-plugin-folder-not-opened"), e);
        }
    }

    /// Shows the directory of the log of strokes in the file manager.
    pub(crate) fn show_log_dir(&mut self) {
        let path = self.session.log_path();
        self.show_folder_of(&path, &fl!("log-log-folder-not-opened"));
    }

    /// Shows the directory of a file, which may not exist yet, in the file manager, or logs a
    /// failure.
    fn show_folder_of(&mut self, file: &Path, failure: &str) {
        // A file given without a directory is in the current one, which has an empty path.
        let shown = std::path::absolute(file)
            .and_then(|path| (self.show_folder)(path.parent().unwrap_or(&path)));
        if let Err(e) = shown {
            self.fail(failure, e);
        }
    }

    /// Reads the dictionaries again.
    fn reload_dictionaries(&mut self) {
        let what = Reading::Other(fl!("reading-dictionaries"));
        self.reload(what, |session| Ok(session.reload_dictionaries()?));
    }

    /// Installs the plugin of the URL in the text field, or asks whether to replace the one there.
    pub(crate) fn install_plugin(&mut self) {
        let target = self.plugin_url.trim().to_owned();
        match (self.taken_dir)(&target) {
            Some(dir) => self.replaced_plugin = Some(ReplacedPlugin { dir, target }),
            None => self.run_install("install", target, None),
        }
    }

    /// Asks whether to install an installed plugin again, given its name and folder.
    pub(crate) fn reinstall_plugin(&mut self, name: String, dir: PathBuf) {
        self.replaced_plugin = Some(ReplacedPlugin { dir, target: name });
    }

    /// Replaces the plugin that the user was asked about.
    pub(crate) fn replace_plugin(&mut self) {
        if let Some(plugin) = self.replaced_plugin.take() {
            self.run_install("reinstall", plugin.target, None);
        }
    }

    /// Uninstalls the plugin that the user was asked about.
    pub(crate) fn uninstall_plugin(&mut self) {
        let dir = self.uninstalled_plugin.take();
        if let Some(name) = dir.as_deref().and_then(Path::file_name) {
            self.run_install("uninstall", name.to_string_lossy().into_owned(), None);
        }
    }

    /// Updates the plugin of a name, or all.
    pub(crate) fn update_plugins(&mut self, name: Option<String>) {
        self.run_install("update", name.unwrap_or_default(), None);
    }

    /// Fetches or removes an optional source of the plugin of a folder.
    pub(crate) fn set_source(&mut self, dir: &Path, source: String, fetched: bool) {
        if self.is_installing() {
            return;
        }
        let command = if fetched { "fetch" } else { "unfetch" };
        self.source_change = Some(SourceChange {
            plugin: dir.to_owned(),
            name: source.clone(),
            fetched,
        });
        self.start_install(command, dir.to_string_lossy().into_owned(), Some(source));
    }

    /// Runs a command on plugins in another thread, as they are downloaded. All of the window goes
    /// on meanwhile.
    fn run_install(&mut self, command: &'static str, target: String, source: Option<String>) {
        if !self.is_installing() {
            self.start_install(command, target, source);
        }
    }

    /// Runs a command as [`run_install`](Self::run_install) does, while no other one runs.
    fn start_install(&mut self, command: &'static str, target: String, source: Option<String>) {
        let (tx, events) = mpsc::channel();
        let (install, ctx) = (self.install_plugin, self.ctx.clone());
        let of_source = source.as_deref().unwrap_or_default();
        // ast-grep-ignore
        let line = format!("qlover plugin {command} {target} {of_source}");
        self.push(Entry::Message(line.trim_end().to_owned()));
        let (name, of) = (target.clone(), source.clone());
        thread::spawn(move || {
            let send = |event| {
                // The window may be closed by now.
                let _ = tx.send(event);
                if let Some(ctx) = &ctx {
                    ctx.request_repaint();
                }
            };
            let installed = install(command, &name, of.as_deref(), &|line| {
                send(Installation::Line(line));
            });
            send(Installation::Done(installed));
        });
        self.installing = Some(Installing {
            command,
            target,
            source,
            events,
        });
        self.installed = None;
        self.install_error = None;
    }

    /// Returns whether plugins or their sources are being changed.
    pub(crate) fn is_installing(&self) -> bool {
        self.installing.is_some() || self.source_change.is_some()
    }

    /// Returns the command that runs on plugins, if any.
    pub(crate) fn plugin_command(&self) -> Option<&'static str> {
        self.installing.as_ref().map(|i| i.command)
    }

    /// Returns the source that is being fetched or removed, if any.
    pub(crate) fn changing_source(&self) -> Option<&SourceChange> {
        self.source_change.as_ref()
    }

    /// Logs what the installation or update of plugins prints. Once it ends, reads the plugins
    /// again, or logs why it failed.
    fn finish_installing(&mut self) {
        let installed = loop {
            let Some(result) = self.installing.as_ref().map(|i| i.events.try_recv()) else {
                return;
            };
            match result {
                Ok(Installation::Line(line)) => self.push(Entry::Message(line)),
                Ok(Installation::Done(installed)) => break installed,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(e) => break Err(CommandError::Failed(e.to_string())),
            }
        };
        let Some(Installing {
            command,
            target,
            source,
            ..
        }) = self.installing.take()
        else {
            return;
        };
        let is_update = command == "update";
        let plugin = source.is_some().then(|| PathBuf::from(&target));
        let done = child::done(command);
        match installed {
            Ok(()) => {
                if done == "installed" && self.plugin_url.trim() == target {
                    self.plugin_url.clear();
                }
                let name = if let Some(source) = &source {
                    source.clone()
                } else if target.is_empty() {
                    fl!("plugin-all")
                } else {
                    let name = PluginCommand::plugin_name(&target);
                    name.unwrap_or(&target).to_owned()
                };
                let mut installed = Installed {
                    name,
                    done,
                    plugin,
                    from_welcome: done == "installed" && self.shows_welcome(),
                    problem: None,
                };
                self.load(
                    Reading::Other(fl!("reading-plugins")),
                    |session| Ok(session.reload_plugins()?),
                    |app, update: anyhow::Result<Update>| {
                        installed.problem = update.as_ref().err().map(|e| format!("{e:#}"));
                        app.source_change = None;
                        if installed.plugin.is_none() || installed.problem.is_some() {
                            app.installed = Some(installed);
                        }
                        app.reloaded(update, &fl!("reading-plugins"));
                    },
                );
            }
            Err(e) => {
                let what = match &source {
                    Some(source) => source.clone(),
                    None if is_update => fl!("reading-plugins"),
                    None => fl!("reading-plugin"),
                };
                self.push(Entry::Error(fl!(
                    "plugin-failed-source",
                    what = what,
                    done = names::done(done),
                    error = format!("{e:#}")
                )));
                self.source_change = None;
                self.install_error = Some(InstallFailure {
                    done,
                    plugin,
                    source,
                    error: e,
                });
                // An update that fails may have changed other plugins before, or a part of this
                // one.
                if is_update {
                    self.reload_plugins();
                }
            }
        }
    }

    /// Reads the plugins again, with the system in use.
    pub(crate) fn reload_plugins(&mut self) {
        let what = Reading::Other(fl!("reading-plugins"));
        self.reload(what, |session| Ok(session.reload_plugins()?));
    }

    /// Reads the configuration and the files of the profile in use again.
    pub(crate) fn reload_config(&mut self) {
        let what = Reading::Other(fl!("reading-config"));
        self.reload(what, |session| Ok(session.reload()?));
    }

    /// Reads files for the session in another thread, and then goes on with them.
    fn reload(
        &mut self,
        what: Reading,
        read: impl FnOnce(&mut Session) -> anyhow::Result<Update> + Send + 'static,
    ) {
        let name = what.to_string();
        self.load(what, read, move |app, update| {
            app.reloaded(update, &name);
        });
    }

    /// Passes on an [`Update`] that was read from files and logs it, or why it was not read.
    fn reloaded(&mut self, update: anyhow::Result<Update>, what: &str) {
        match update {
            Ok(update) => {
                self.follow(&update);
                self.removing_profile = false;
                self.resetting_keymap = None;
                self.send(Control::Update(update));
                self.follow_dictionaries();
                self.push(Entry::Message(fl!("log-loaded", what = what)));
                self.report_ignored();
            }
            Err(e) => self.fail(&fl!("log-not-loaded", what = what), e),
        }
    }

    /// Logs what was ignored in the configuration that was read again, if any.
    fn report_ignored(&mut self) {
        for problem in self.session.take_problems() {
            self.fail(&fl!("log-profile-problem"), problem);
        }
    }

    /// Returns the text of an error with its sources.
    fn describe(e: impl Into<anyhow::Error>) -> String {
        let e = e.into();
        let config = e.downcast_ref::<ConfigError>();
        let config = config.or_else(|| e.downcast_ref::<Arc<ConfigError>>().map(|e| &**e));
        config.map_or_else(|| format!("{e:#}"), ConfigError::describe)
    }

    /// Logs an error with its sources.
    fn fail(&mut self, message: &str, e: impl Into<anyhow::Error>) {
        self.push(Entry::Error(format!("{message}: {}", Self::describe(e))));
    }

    /// Appends a line to its tab of the log.
    fn push(&mut self, entry: Entry) {
        self.unread_errors += usize::from(matches!(entry, Entry::Error(_)));
        match entry {
            Entry::Stroke { .. } | Entry::NotTranslated(_) => push_line(&mut self.chords, entry),
            Entry::Message(_) | Entry::Error(_) => {
                push_line(&mut self.messages, (ZonedDateTime::now().time(), entry));
            }
        }
    }
}

/// Returns what the log calls a failure to give something another name, which is empty if the user
/// typed none.
fn rename_failure(old: &str, new: &str) -> String {
    if new.is_empty() {
        fl!("log-rename-empty", old = old)
    } else {
        fl!("log-rename-failed", old = old, new = new)
    }
}

/// Appends a line to a log, dropping the oldest past [`LOG_CAPACITY`].
fn push_line<T>(log: &mut VecDeque<T>, line: T) {
    if log.len() == LOG_CAPACITY {
        log.pop_front();
    }
    log.push_back(line);
}
