//! The GUI frontend of qlover.

use std::{collections::VecDeque, path::PathBuf, sync::mpsc, thread, time::Duration};

use eframe::egui::{self, RichText};
use qlover::{
    Engine, EngineCommand, EngineRequest, EntryField,
    config::{self, Args, Command, Config, DictionaryConfig, Profile, Report, Setup},
    hidapi::HidApi,
    input::chord::{ChordMode, Repeat},
    model::{
        dictionary::{Dictionaries, Output as Translation},
        formatting::FormatOptions,
        suggestions::{self, Suggestion},
        systems::{StenoSystem, data::DataSystem},
    },
    output,
};

/// Time the engine thread sleeps when the device has nothing new.
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Number of log lines kept.
const LOG_CAPACITY: usize = 1000;

/// Event that the engine thread sends to the UI.
enum EngineEvent {
    /// A device connected.
    Connected,
    /// The engine reported a command.
    Command(EngineCommand),
    /// Typing into the focused application failed, with the reason.
    OutputFailed(String),
    /// Typing was resumed or suspended.
    OutputEnabled(bool),
    /// The engine thread stopped, with the reason.
    Failed(String),
    /// Outlines of the text of the lookup window.
    Suggestions(Vec<Suggestion>),
    /// What the dictionaries map the outline and the text of the add-translation window to.
    EntryInfo(String, String),
    /// An entry was added, with a message.
    Added(String),
    /// An entry was not added, with the reason.
    NotAdded(String),
}

/// Change that the UI asks of the engine thread.
enum Control {
    /// Switch to a chord mode.
    ChordMode(ChordMode),
    /// Turn double-tap repeat on or off.
    Repeat(Option<Repeat>),
    /// Resume or suspend typing.
    Output(bool),
    /// Switch to a system and its dictionaries.
    System(Box<DataSystem>, Dictionaries),
    /// Apply output settings.
    Format(FormatOptions),
    /// Give a field of a window the focus of the engine, or take it back.
    Focus(Option<EntryField>),
    /// Look up the outlines of a text.
    Lookup(String),
    /// Describe what an outline and a text map to.
    DescribeEntry(String, String),
    /// Add an entry, of an outline and a text, to the first dictionary file.
    AddEntry(String, String),
    /// Use another dictionary file for new entries, by index and path.
    Writable(Option<(usize, PathBuf)>),
    /// Enable or disable a dictionary, by index.
    DictionaryEnabled(usize, bool),
    /// Replace the dictionaries, keeping the translations.
    Dictionaries(Dictionaries),
    /// Drop the device and connect again.
    Reconnect,
}

/// Describes what the dictionaries map an outline and a text to, as Plover's add-translation
/// window does.
fn describe_entry(engine: &Engine, outline: &str, text: &str) -> (String, String) {
    let dicts = engine.dictionaries();
    let outline_info = match engine.parse_outline(outline) {
        None => String::new(),
        Some(parsed) => match dicts.get(&parsed) {
            Some(Translation::String(t)) => format!("{parsed} maps to {t}"),
            None => format!("{parsed} is not mapped in any dictionary"),
        },
    };
    let text = text.trim();
    let text_info = if text.is_empty() {
        String::new()
    } else {
        let mut found = dicts
            .reverse_lookup(&Translation::String(text.to_owned()))
            .into_iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        found.sort();
        if found.is_empty() {
            format!("{text} is not in the dictionary")
        } else {
            format!("{text} is mapped to: {}", found.join(", "))
        }
    };
    (outline_info, text_info)
}

/// Adds an entry to a dictionary file and to the engine, returning a message or the reason it
/// was not added.
fn add_entry(
    engine: &mut Engine,
    writable: Option<&(usize, PathBuf)>,
    outline: &str,
    text: &str,
) -> Result<String, String> {
    let parsed = engine
        .parse_outline(outline)
        .ok_or_else(|| format!("not added: invalid outline {outline:?}"))?;
    let text = text.trim();
    if text.is_empty() {
        return Err("not added: no text".to_owned());
    }
    let (index, path) =
        writable.ok_or_else(|| "not added: the profile has no dictionary file".to_owned())?;
    let output = Translation::String(text.to_owned());
    config::add_entry(path, &parsed, &output, engine.system.keyboard())
        .map_err(|e| format!("not added: {:#}", anyhow::Error::from(e)))?;
    let message = format!("added {parsed} → {text} to {}", path.display());
    engine.add_entry(*index, parsed, output);
    Ok(message)
}

/// Runs the engine on a thread of its own, waking the UI on each event.
///
/// Returns the receiver of its events and the sender of [`Control`]s, which take effect while a
/// device is connected.
///
/// On macOS, hidapi runs the run loop of the calling thread while it enumerates devices, which must
/// not happen on the main thread under winit.
fn spawn_engine(
    ctx: egui::Context,
    mode: ChordMode,
    system: DataSystem,
    dicts: Dictionaries,
    mut writable: Option<(usize, PathBuf)>,
) -> (mpsc::Receiver<EngineEvent>, mpsc::Sender<Control>) {
    let (tx, rx) = mpsc::channel();
    let (control_tx, control_rx) = mpsc::channel();
    thread::spawn(move || {
        let send = |event| {
            let sent = tx.send(event).is_ok();
            ctx.request_repaint();
            sent
        };
        let mut hid = match HidApi::new() {
            Ok(hid) => hid,
            Err(e) => {
                send(EngineEvent::Failed(format!(
                    "unable to initialize HID: {e}"
                )));
                return;
            }
        };
        let mut engine = Engine::new(Box::new(system), mode);
        engine.dicts = dicts;
        let mut backend = match output::new() {
            Ok(backend) => Some(backend),
            Err(e) => {
                send(EngineEvent::OutputFailed(format!("not typing: {e}")));
                None
            }
        };
        loop {
            engine.connect_loop(&mut hid);
            if !send(EngineEvent::Connected) {
                return;
            }
            'connected: loop {
                let enabled = engine.output_enabled();
                while let Ok(control) = control_rx.try_recv() {
                    match control {
                        Control::ChordMode(mode) => engine.set_chord_mode(mode),
                        Control::Repeat(repeat) => engine.set_repeat(repeat),
                        Control::Output(enabled) => engine.set_output(enabled),
                        Control::System(system, dicts) => engine.set_system(system, dicts),
                        Control::Format(options) => engine.set_format_options(options),
                        Control::Focus(field) => engine.focus_entry(field),
                        Control::Lookup(text) => {
                            send(EngineEvent::Suggestions(suggestions::find(
                                engine.dictionaries(),
                                &text,
                            )));
                        }
                        Control::DescribeEntry(outline, text) => {
                            let (outline_info, text_info) =
                                describe_entry(&engine, &outline, &text);
                            send(EngineEvent::EntryInfo(outline_info, text_info));
                        }
                        Control::AddEntry(outline, text) => {
                            send(
                                match add_entry(&mut engine, writable.as_ref(), &outline, &text) {
                                    Ok(message) => EngineEvent::Added(message),
                                    Err(reason) => EngineEvent::NotAdded(reason),
                                },
                            );
                        }
                        Control::Writable(path) => writable = path,
                        Control::DictionaryEnabled(index, enabled) => {
                            engine.set_dictionary_enabled(index, enabled);
                        }
                        Control::Dictionaries(dicts) => engine.set_dictionaries(dicts),
                        Control::Reconnect => {
                            engine.disconnect();
                            if !send(EngineEvent::Command(EngineCommand::Disconnected)) {
                                return;
                            }
                            break 'connected;
                        }
                    }
                }
                let commands = engine.poll();
                if commands.is_empty() {
                    thread::sleep(POLL_INTERVAL);
                }
                for command in commands {
                    if let EngineCommand::Translated { output, .. } = &command
                        && let Some(backend) = &mut backend
                        && let Err(e) = output::send(backend.as_mut(), output)
                    {
                        send(EngineEvent::OutputFailed(format!("failed to type: {e}")));
                    }
                    let disconnected = matches!(command, EngineCommand::Disconnected);
                    if !send(EngineEvent::Command(command)) {
                        return;
                    }
                    if disconnected {
                        break 'connected;
                    }
                }
                if engine.output_enabled() != enabled
                    && !send(EngineEvent::OutputEnabled(engine.output_enabled()))
                {
                    return;
                }
            }
        }
    });
    (rx, control_tx)
}

/// Line of the log.
enum Entry {
    /// A device connected.
    Connected,
    /// The device disconnected.
    Disconnected,
    /// A chord formed a stroke, in steno notation and as a line of Plover's paper tape, with the
    /// edits it makes to the text.
    Stroke(String, String, String),
    /// A chord did not form a stroke, with a message.
    NotTranslated(String),
    /// The user changed a setting.
    Setting(String),
    /// Something failed.
    Error(String),
}

/// Window that strokes and keys type into, as Plover's tools.
enum Window {
    /// Looks up the outlines of a text.
    Lookup {
        /// Text to look up.
        text: String,
    },
    /// Adds an entry to the first dictionary file.
    AddTranslation {
        /// Outline of the entry.
        outline: String,
        /// Text of the entry.
        text: String,
    },
}

/// State of the GUI frontend.
struct App {
    /// Receives the events of the engine thread.
    events: mpsc::Receiver<EngineEvent>,
    /// Sends changes to the engine thread.
    controls: mpsc::Sender<Control>,
    /// Chord mode that the engine uses.
    chord_mode: ChordMode,
    /// Whether the engine types translations.
    output_enabled: bool,
    /// Configuration that the chord mode is saved to.
    config: Config,
    /// Name of the profile in use.
    profile: String,
    /// Configuration directory in the text field.
    config_dir: String,
    /// Whether a device is connected.
    connected: bool,
    /// Why the engine thread stopped, if it did.
    failure: Option<String>,
    /// Log lines, oldest first.
    log: VecDeque<Entry>,
    /// Whether strokes show as Plover's paper tape instead of steno notation.
    paper_tape: bool,
    /// Keys of the system in steno order, above the paper tape.
    tape_header: String,
    /// Dictionaries of the profile, with whether each is enabled.
    dictionaries: Vec<DictionaryConfig>,
    /// Dictionary file that takes new entries, if the profile has one.
    writable: Option<PathBuf>,
    /// Open window, if any.
    window: Option<Window>,
    /// Whether the open window still has to take the keyboard focus.
    focus_window: bool,
    /// Outlines of the text of the lookup window.
    suggestions: Vec<Suggestion>,
    /// What the outline and the text of the add-translation window map to.
    entry_info: (String, String),
}

impl App {
    /// Creates an [`App`] and starts the engine thread.
    fn new(ctx: &egui::Context, setup: Setup) -> Self {
        let chord_mode = setup.profile.chord_mode;
        let tape_header = setup.system.keyboard().paper_tape_header();
        let dictionaries = setup.profile.dictionary_sources(&setup.system);
        let writable = Profile::writable_of(&dictionaries);
        let writable_path = writable.as_ref().map(|(_, path)| path.clone());
        let (events, controls) =
            spawn_engine(ctx.clone(), chord_mode, setup.system, setup.dicts, writable);
        let _ = controls.send(Control::Format(setup.profile.format_options()));
        let _ = controls.send(Control::Repeat(setup.profile.repeat()));
        Self {
            events,
            controls,
            chord_mode,
            output_enabled: true,
            config_dir: setup.config.dir().display().to_string(),
            config: setup.config,
            profile: setup.profile_name,
            connected: false,
            failure: None,
            log: VecDeque::new(),
            paper_tape: false,
            tape_header,
            dictionaries,
            writable: writable_path,
            window: None,
            focus_window: false,
            suggestions: Vec::new(),
            entry_info: (String::new(), String::new()),
        }
    }

    /// Opens a window, whose first field takes the focus.
    fn open(&mut self, window: Window) {
        self.window = Some(window);
        self.focus_window = true;
        self.suggestions.clear();
        self.entry_info = (String::new(), String::new());
    }

    /// Closes the window, giving the focus of the engine back to the text typed before.
    fn close(&mut self) {
        self.window = None;
        let _ = self.controls.send(Control::Focus(None));
    }

    /// Draws a text field of a window, which gives the engine the focus of a field while it has
    /// the keyboard focus, and returns its response.
    fn field(&mut self, ui: &mut egui::Ui, text: &mut String, field: EntryField) -> egui::Response {
        let response = ui.add(egui::TextEdit::singleline(text).desired_width(320.0));
        if response.gained_focus() {
            let _ = self.controls.send(Control::Focus(Some(field)));
        }
        if response.lost_focus() {
            let _ = self.controls.send(Control::Focus(None));
        }
        response
    }

    /// Draws the open window, as Plover's lookup and add-translation tools.
    fn window(&mut self, ctx: &egui::Context) {
        let Some(mut window) = self.window.take() else {
            return;
        };
        let title = match window {
            Window::Lookup { .. } => "lookup",
            Window::AddTranslation { .. } => "add translation",
        };
        let mut open = true;
        let mut close = false;
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| match &mut window {
                Window::Lookup { text } => {
                    let response = self.field(ui, text, EntryField::Text);
                    if std::mem::take(&mut self.focus_window) {
                        response.request_focus();
                    }
                    if response.changed() {
                        let _ = self.controls.send(Control::Lookup(text.clone()));
                    }
                    if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                    for s in &self.suggestions {
                        let outlines = s.outlines.iter().map(ToString::to_string);
                        let outlines = outlines.collect::<Vec<_>>().join(", ");
                        ui.label(RichText::new(format!("{}  {outlines}", s.text)).monospace());
                    }
                    if self.suggestions.is_empty() && !text.is_empty() {
                        ui.label(RichText::new("no outlines").weak());
                    }
                }
                Window::AddTranslation { outline, text } => {
                    let target = match &self.writable {
                        Some(path) => format!("to {}", path.display()),
                        None => "nowhere: the profile has no dictionary file".to_owned(),
                    };
                    ui.label(RichText::new(target).weak());
                    ui.label("outline:");
                    let outline_field = self.field(ui, outline, EntryField::Outline);
                    if std::mem::take(&mut self.focus_window) {
                        outline_field.request_focus();
                    }
                    ui.label(RichText::new(&self.entry_info.0).weak());
                    ui.label("text:");
                    let text_field = self.field(ui, text, EntryField::Text);
                    ui.label(RichText::new(&self.entry_info.1).weak());
                    if outline_field.changed() || text_field.changed() {
                        let _ = self
                            .controls
                            .send(Control::DescribeEntry(outline.clone(), text.clone()));
                    }
                    let entered = (outline_field.lost_focus() || text_field.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.horizontal(|ui| {
                        if ui.button("add").clicked() || entered {
                            let _ = self.controls.send(Control::Focus(None));
                            let _ = self
                                .controls
                                .send(Control::AddEntry(outline.clone(), text.clone()));
                            close = true;
                        }
                        if ui.button("cancel").clicked() {
                            close = true;
                        }
                    });
                }
            });
        if open && !close {
            self.window = Some(window);
        } else {
            self.close();
        }
    }

    /// Appends a log line, dropping the oldest past [`LOG_CAPACITY`].
    fn push(&mut self, entry: Entry) {
        if self.log.len() == LOG_CAPACITY {
            self.log.pop_front();
        }
        self.log.push_back(entry);
    }

    /// Switches the engine to a [`ChordMode`] and saves it to the profile.
    fn set_chord_mode(&mut self, mode: ChordMode) {
        self.chord_mode = mode;
        // The engine thread outlives the UI, so the send cannot fail.
        let _ = self.controls.send(Control::ChordMode(mode));
        let entry = match self.config.save_chord_mode(&self.profile, mode) {
            Ok(()) => Entry::Setting(format!("chord mode: {}", mode.name())),
            Err(e) => Entry::Error(format!("chord mode {} not saved: {e}", mode.name())),
        };
        self.push(entry);
    }

    /// Reads the configuration in the directory of the text field and switches to its default
    /// profile, keeping the current one if it fails.
    fn switch_config_dir(&mut self) {
        let dir = config::expand_home(self.config_dir.trim());
        let setup = Setup::load_dir(&dir);
        let entry = match setup {
            Ok(setup) => {
                let mode = setup.profile.chord_mode;
                self.tape_header = setup.system.keyboard().paper_tape_header();
                self.dictionaries = setup.profile.dictionary_sources(&setup.system);
                let writable = Profile::writable_of(&self.dictionaries);
                self.writable = writable.as_ref().map(|(_, path)| path.clone());
                self.window = None;
                let _ = self.controls.send(Control::Writable(writable));
                let _ = self
                    .controls
                    .send(Control::System(Box::new(setup.system), setup.dicts));
                let _ = self.controls.send(Control::ChordMode(mode));
                let _ = self.controls.send(Control::Repeat(setup.profile.repeat()));
                let _ = self
                    .controls
                    .send(Control::Format(setup.profile.format_options()));
                self.chord_mode = mode;
                self.config = setup.config;
                self.profile = setup.profile_name;
                self.config_dir = self.config.dir().display().to_string();
                Entry::Setting(format!(
                    "config: {} (profile: {})",
                    self.config.path().display(),
                    self.profile
                ))
            }
            Err(e) => Entry::Error(format!(
                "config dir not loaded: {:#}",
                anyhow::Error::from(e)
            )),
        };
        self.push(entry);
    }

    /// Draws the dictionaries with a checkbox each, which enables or disables one and saves it to
    /// the profile.
    fn dictionaries_list(&mut self, ui: &mut egui::Ui) {
        let mut toggled = None;
        egui::CollapsingHeader::new("dictionaries").show(ui, |ui| {
            for (i, d) in self.dictionaries.iter_mut().enumerate() {
                if ui.checkbox(&mut d.enabled, d.source.to_string()).changed() {
                    toggled = Some((i, d.enabled));
                }
            }
            if self.dictionaries.is_empty() {
                ui.label(RichText::new("no dictionaries").weak());
            }
        });
        let Some((index, enabled)) = toggled else {
            return;
        };
        let _ = self
            .controls
            .send(Control::DictionaryEnabled(index, enabled));
        let writable = Profile::writable_of(&self.dictionaries);
        self.writable = writable.as_ref().map(|(_, path)| path.clone());
        let _ = self.controls.send(Control::Writable(writable));
        let source = self.dictionaries[index].source.to_string();
        let state = if enabled { "enabled" } else { "disabled" };
        let entry = match self
            .config
            .save_dictionaries(&self.profile, &self.dictionaries)
        {
            Ok(()) => Entry::Setting(format!("{state} {source}")),
            Err(e) => Entry::Error(format!(
                "{state} {source} (not saved: {:#})",
                anyhow::Error::from(e)
            )),
        };
        self.push(entry);
    }

    /// Reads the dictionaries of the profile again, keeping the current ones if it fails.
    fn reload_dictionaries(&mut self) {
        let entry = match self.config.load_dictionaries(&self.profile) {
            Ok((dictionaries, dicts)) => {
                let _ = self.controls.send(Control::Dictionaries(dicts));
                self.set_dictionaries(dictionaries);
                Entry::Setting("dictionaries reloaded".to_owned())
            }
            Err(e) => Entry::Error(format!(
                "dictionaries not reloaded: {:#}",
                anyhow::Error::from(e)
            )),
        };
        self.push(entry);
    }

    /// Reads the configuration file again and applies the profile, keeping the current one if it
    /// fails. The translations survive unless the profile switched systems.
    fn reload_config(&mut self) {
        let setup = match Setup::reload(&self.config, &self.profile) {
            Ok(setup) => setup,
            Err(e) => {
                let e = anyhow::Error::from(e);
                self.push(Entry::Error(format!("configuration not reloaded: {e:#}")));
                return;
            }
        };
        let same_system = self
            .config
            .profile(&self.profile)
            .is_ok_and(|p| p.system == setup.profile.system);
        self.set_dictionaries(setup.profile.dictionary_sources(&setup.system));
        if same_system {
            let _ = self.controls.send(Control::Dictionaries(setup.dicts));
        } else {
            self.tape_header = setup.system.keyboard().paper_tape_header();
            self.window = None;
            let _ = self
                .controls
                .send(Control::System(Box::new(setup.system), setup.dicts));
        }
        self.chord_mode = setup.profile.chord_mode;
        let _ = self.controls.send(Control::ChordMode(self.chord_mode));
        let _ = self.controls.send(Control::Repeat(setup.profile.repeat()));
        let _ = self
            .controls
            .send(Control::Format(setup.profile.format_options()));
        self.config = setup.config;
        self.push(Entry::Setting("configuration reloaded".to_owned()));
    }

    /// Shows a new list of dictionaries, and points the engine at its first enabled file.
    fn set_dictionaries(&mut self, dictionaries: Vec<DictionaryConfig>) {
        let writable = Profile::writable_of(&dictionaries);
        self.writable = writable.as_ref().map(|(_, path)| path.clone());
        let _ = self.controls.send(Control::Writable(writable));
        self.dictionaries = dictionaries;
    }

    /// Draws the configuration directory field and its load button.
    fn config_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("config dir:");
            let field =
                ui.add(egui::TextEdit::singleline(&mut self.config_dir).desired_width(480.0));
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("load").clicked() || entered {
                self.switch_config_dir();
            }
        });
    }

    /// Draws the connection state, the profile, the chord mode selector and the output switch.
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let error = ui.visuals().error_fg_color;
        ui.horizontal(|ui| {
            if let Some(failure) = &self.failure {
                ui.colored_label(error, failure);
            } else if self.connected {
                ui.label(RichText::new("connected").strong());
            } else {
                ui.label("waiting for a Plover HID device");
            }
            ui.separator();
            ui.label(format!("profile: {}", self.profile));
            ui.separator();
            let mut mode = self.chord_mode;
            ui.label("chord mode:");
            egui::ComboBox::from_id_salt("chord mode")
                .selected_text(mode.name())
                .show_ui(ui, |ui| {
                    for m in ChordMode::ALL {
                        ui.selectable_value(&mut mode, m, m.name());
                    }
                });
            if mode != self.chord_mode {
                self.set_chord_mode(mode);
            }
            ui.separator();
            if ui.checkbox(&mut self.output_enabled, "output").changed() {
                let _ = self.controls.send(Control::Output(self.output_enabled));
            }
            ui.separator();
            ui.checkbox(&mut self.paper_tape, "paper tape");
        });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            let entry = match event {
                EngineEvent::Connected => {
                    self.connected = true;
                    Entry::Connected
                }
                EngineEvent::Command(EngineCommand::Translated {
                    stroke,
                    paper,
                    output,
                    ..
                }) => {
                    for request in output.iter().filter_map(EngineRequest::of) {
                        match request {
                            EngineRequest::Quit => {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            EngineRequest::Lookup => self.open(Window::Lookup {
                                text: String::new(),
                            }),
                            EngineRequest::AddTranslation => self.open(Window::AddTranslation {
                                outline: String::new(),
                                text: String::new(),
                            }),
                            EngineRequest::ReloadDictionaries => self.reload_dictionaries(),
                            EngineRequest::ReloadConfig => self.reload_config(),
                            EngineRequest::ReconnectMachine => {
                                self.reload_dictionaries();
                                let _ = self.controls.send(Control::Reconnect);
                            }
                        }
                    }
                    Entry::Stroke(stroke, paper, output::summary(&output))
                }
                EngineEvent::Suggestions(suggestions) => {
                    self.suggestions = suggestions;
                    continue;
                }
                EngineEvent::EntryInfo(outline_info, text_info) => {
                    self.entry_info = (outline_info, text_info);
                    continue;
                }
                EngineEvent::Added(message) => Entry::Setting(message),
                EngineEvent::NotAdded(reason) => Entry::Error(reason),
                EngineEvent::OutputFailed(reason) => Entry::Error(reason),
                EngineEvent::OutputEnabled(enabled) => {
                    self.output_enabled = enabled;
                    Entry::Setting(format!("output: {}", if enabled { "on" } else { "off" }))
                }
                EngineEvent::Command(EngineCommand::NotTranslated(message)) => {
                    Entry::NotTranslated(message)
                }
                EngineEvent::Command(EngineCommand::Disconnected) => {
                    self.connected = false;
                    Entry::Disconnected
                }
                EngineEvent::Failed(reason) => {
                    log::error!("{reason}");
                    self.failure = Some(reason);
                    continue;
                }
            };
            self.push(entry);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.window(&ui.ctx().clone());
        egui::CentralPanel::default().show(ui, |ui| {
            self.status_bar(ui);
            self.config_bar(ui);
            self.dictionaries_list(ui);
            ui.separator();
            // Colors come from the theme, so that they read on light and dark backgrounds alike.
            let error = ui.visuals().error_fg_color;
            if self.paper_tape {
                ui.label(RichText::new(&self.tape_header).monospace().weak());
            }
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for entry in &self.log {
                        let text = match entry {
                            Entry::Connected => RichText::new("connected"),
                            Entry::Disconnected => RichText::new("disconnected").color(error),
                            Entry::Stroke(stroke, paper, diff) => {
                                let stroke = if self.paper_tape { paper } else { stroke };
                                RichText::new(format!("{stroke}  {diff}")).strong()
                            }
                            Entry::NotTranslated(message) => RichText::new(message).weak(),
                            Entry::Setting(message) => RichText::new(message),
                            Entry::Error(message) => RichText::new(message).color(error),
                        };
                        ui.label(text.monospace());
                    }
                });
        });
    }
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args = Args::from_env_or_exit();
    if args.command == Some(Command::Doctor) {
        Report::new(&args).print_and_exit();
    }
    let setup = Setup::load(args.load_config()?, args.profile.as_deref())?;

    eframe::run_native(
        "qlover",
        eframe::NativeOptions::default(),
        Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, setup)))),
    )?;
    Ok(())
}
