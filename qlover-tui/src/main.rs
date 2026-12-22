//! The terminal frontend of qlover.

use std::{
    collections::VecDeque,
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::Context as _;
use qlover::{
    Engine, EngineCommand, EngineRequest, EntryField,
    config::{self, Args, Command, Config, DictionaryConfig, Profile, Report, Setup},
    hidapi::HidApi,
    input::chord::ChordMode,
    model::{dictionary::Output as Translation, suggestions},
    output::{self, Output},
};
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    layout::{Constraint, Layout},
    style::Stylize,
    text::Line,
    widgets::Paragraph,
};

/// Time between attempts to connect to a device.
const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);

/// Longest wait for terminal input before the engine is polled again.
const FRAME_TIME: Duration = Duration::from_millis(16);

/// Number of log lines kept.
const LOG_CAPACITY: usize = 1000;

/// Line of the log.
enum Entry {
    /// Stroke with the edits it made.
    Stroke {
        /// Stroke in steno notation.
        stroke: String,
        /// Stroke as a line of Plover's paper tape.
        paper: String,
        /// Summary of the edits.
        output: String,
    },
    /// Message of the frontend.
    Message(Line<'static>),
}

impl Entry {
    /// Renders the entry, with strokes as raw notation or as the paper tape.
    fn line(&self, paper_tape: bool) -> Line<'static> {
        match self {
            Self::Stroke {
                stroke,
                paper,
                output,
            } => {
                let stroke = if paper_tape { paper } else { stroke };
                Line::from(vec![
                    stroke.clone().bold(),
                    "  ".into(),
                    output.clone().into(),
                ])
            }
            Self::Message(line) => line.clone(),
        }
    }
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
        /// Field that strokes and keys type into.
        field: EntryField,
    },
    /// Lists the dictionaries to enable or disable.
    Dictionaries {
        /// Index of the selected dictionary.
        selected: usize,
    },
}

/// State of the terminal frontend.
struct App {
    /// Engine that reads the device.
    engine: Engine,
    /// Configuration that the chord mode is saved to.
    config: Config,
    /// Name of the profile in use.
    profile: String,
    /// HID context that devices are found in.
    hid: HidApi,
    /// Backend that types into the focused application, or `None` if it failed to start.
    output: Option<Box<dyn Output>>,
    /// Whether a device is connected.
    connected: bool,
    /// Time of the last attempt to connect, or `None` before the first.
    last_attempt: Option<Instant>,
    /// Log lines, oldest first.
    log: VecDeque<Entry>,
    /// Whether strokes show as Plover's paper tape instead of steno notation.
    paper_tape: bool,
    /// Configuration directory being typed, or `None` when not prompting for one.
    prompt: Option<String>,
    /// Dictionaries of the profile, with whether each is enabled.
    dictionaries: Vec<DictionaryConfig>,
    /// Index and path of the dictionary file that takes new entries, if the profile has one.
    writable: Option<(usize, PathBuf)>,
    /// Open window, if any.
    window: Option<Window>,
    /// Whether `{PLOVER:quit}` was stroked.
    quit: bool,
}

impl App {
    /// Creates an [`App`] with no device connected.
    fn new(
        engine: Engine,
        config: Config,
        profile: String,
        hid: HidApi,
        dictionaries: Vec<DictionaryConfig>,
    ) -> Self {
        let mut app = Self {
            engine,
            config,
            profile,
            hid,
            output: None,
            connected: false,
            last_attempt: None,
            log: VecDeque::new(),
            paper_tape: false,
            prompt: None,
            writable: Profile::writable_of(&dictionaries),
            dictionaries,
            window: None,
            quit: false,
        };
        match output::new() {
            Ok(output) => app.output = Some(output),
            Err(e) => app.push(Line::from(format!("not typing: {e}")).red()),
        }
        app
    }

    /// Draws and updates until the user quits.
    fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        loop {
            self.update();
            if self.quit {
                return Ok(());
            }
            terminal.draw(|frame| self.draw(frame))?;
            if !event::poll(FRAME_TIME)? {
                continue;
            }
            let Event::Key(key) = event::read()? else {
                continue;
            };
            if key.kind != KeyEventKind::Press {
                continue;
            }
            if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                return Ok(());
            }
            if self.window.is_some() {
                self.window_key(key.code);
                continue;
            }
            if let Some(prompt) = &mut self.prompt {
                match key.code {
                    KeyCode::Char(c) => prompt.push(c),
                    KeyCode::Backspace => {
                        prompt.pop();
                    }
                    KeyCode::Enter => {
                        if let Some(input) = self.prompt.take() {
                            self.switch_config_dir(&input);
                        }
                    }
                    KeyCode::Esc => self.prompt = None,
                    _ => {}
                }
                continue;
            }
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Char('c') => {
                    self.prompt = Some(self.config.dir().display().to_string());
                }
                KeyCode::Char('d') => self.open(Window::Dictionaries { selected: 0 }),
                KeyCode::Char('m') => self.cycle_chord_mode(),
                KeyCode::Char('o') => self.engine.toggle_output(),
                KeyCode::Char('t') => self.paper_tape = !self.paper_tape,
                _ => {}
            }
        }
    }

    /// Opens a window, giving its first field the focus of the engine if it has one.
    fn open(&mut self, window: Window) {
        let field = match &window {
            Window::Lookup { .. } => Some(EntryField::Text),
            Window::AddTranslation { field, .. } => Some(*field),
            Window::Dictionaries { .. } => None,
        };
        self.engine.focus_entry(field);
        self.window = Some(window);
    }

    /// Closes the window, giving the focus back to the text typed before.
    fn close(&mut self) {
        self.engine.focus_entry(None);
        self.window = None;
    }

    /// Edits the open window by a key: typing, `tab` to switch fields, `enter` to save a new entry
    /// or close a lookup, and `esc` to close.
    fn window_key(&mut self, code: KeyCode) {
        let Some(window) = &mut self.window else {
            return;
        };
        if let Window::Dictionaries { selected } = window {
            match code {
                KeyCode::Up => *selected = selected.saturating_sub(1),
                KeyCode::Down => {
                    *selected = (*selected + 1).min(self.dictionaries.len().saturating_sub(1));
                }
                KeyCode::Char(' ') | KeyCode::Enter => {
                    let index = *selected;
                    self.toggle_dictionary(index);
                }
                KeyCode::Esc | KeyCode::Char('d' | 'q') => self.close(),
                _ => {}
            }
            return;
        }
        let input = match window {
            Window::Dictionaries { .. } => return,
            Window::Lookup { text } => text,
            Window::AddTranslation {
                outline,
                text,
                field,
            } => match field {
                EntryField::Outline => outline,
                EntryField::Text => text,
            },
        };
        match code {
            KeyCode::Char(c) => input.push(c),
            KeyCode::Backspace => {
                input.pop();
            }
            KeyCode::Tab => {
                if let Window::AddTranslation { field, .. } = window {
                    *field = match field {
                        EntryField::Outline => EntryField::Text,
                        EntryField::Text => EntryField::Outline,
                    };
                    let field = *field;
                    self.engine.focus_entry(Some(field));
                }
            }
            KeyCode::Enter => {
                if let Some(Window::AddTranslation { outline, text, .. }) = self.window.take() {
                    self.engine.focus_entry(None);
                    self.save_entry(&outline, &text);
                } else {
                    self.close();
                }
            }
            KeyCode::Esc => self.close(),
            _ => {}
        }
    }

    /// Enables or disables a dictionary, by index, and saves it to the profile.
    fn toggle_dictionary(&mut self, index: usize) {
        let Some(d) = self.dictionaries.get_mut(index) else {
            return;
        };
        d.enabled = !d.enabled;
        let (enabled, source) = (d.enabled, d.source.to_string());
        self.engine.set_dictionary_enabled(index, enabled);
        self.writable = Profile::writable_of(&self.dictionaries);
        let state = if enabled { "enabled" } else { "disabled" };
        let line = match self
            .config
            .save_dictionaries(&self.profile, &self.dictionaries)
        {
            Ok(()) => Line::from(format!("{state} {source}")),
            Err(e) => Line::from(format!(
                "{state} {source} (not saved: {:#})",
                anyhow::Error::from(e)
            ))
            .red(),
        };
        self.push(line);
    }

    /// Adds an entry to the first dictionary file, and to the engine so that it translates at once.
    fn save_entry(&mut self, outline: &str, text: &str) {
        let Some(parsed) = self.engine.parse_outline(outline) else {
            self.push(Line::from(format!("not added: invalid outline {outline:?}")).red());
            return;
        };
        let text = text.trim();
        if text.is_empty() {
            self.push(Line::from("not added: no text").red());
            return;
        }
        let Some((index, path)) = self.writable.clone() else {
            self.push(Line::from("not added: the profile has no dictionary file").red());
            return;
        };
        let output = Translation::String(text.to_owned());
        let line = match config::add_entry(&path, &parsed, &output, self.engine.system.keyboard()) {
            Ok(()) => {
                let line = format!("added {parsed} → {text} to {}", path.display());
                self.engine.add_entry(index, parsed, output);
                Line::from(line)
            }
            Err(e) => Line::from(format!("not added: {:#}", anyhow::Error::from(e))).red(),
        };
        self.push(line);
    }

    /// Returns the lines that describe the open window, as Plover's tools show them.
    fn window_lines(&self, window: &Window) -> Vec<Line<'static>> {
        let dicts = self.engine.dictionaries();
        let field_line = |label: &str, input: &str, focused: bool| {
            let cursor = if focused { "█" } else { "" };
            Line::from(vec![
                format!("{label}: ").into(),
                input.to_owned().bold(),
                cursor.into(),
            ])
        };
        match window {
            Window::Dictionaries { selected } => {
                let mut lines =
                    vec![Line::from("dictionaries  ↑↓: select  space: toggle  esc: close").dim()];
                for (i, d) in self.dictionaries.iter().enumerate() {
                    let check = if d.enabled { "[x]" } else { "[ ]" };
                    let line = Line::from(format!("{check} {}", d.source));
                    lines.push(if i == *selected { line.bold() } else { line });
                }
                if self.dictionaries.is_empty() {
                    lines.push(Line::from("  no dictionaries").dim());
                }
                lines
            }
            Window::Lookup { text } => {
                let mut lines = vec![field_line("lookup", text, true)];
                lines[0].push_span("  esc: close".dim());
                for s in suggestions::find(dicts, text) {
                    let outlines = s
                        .outlines
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>();
                    lines.push(Line::from(format!("  {}  {}", s.text, outlines.join(", "))));
                }
                if lines.len() == 1 && !text.is_empty() {
                    lines.push(Line::from("  no outlines").dim());
                }
                lines
            }
            Window::AddTranslation {
                outline,
                text,
                field,
            } => {
                let outline_info = match self.engine.parse_outline(outline) {
                    None => String::new(),
                    Some(parsed) => match dicts.get(&parsed) {
                        Some(Translation::String(t)) => format!("  {parsed} maps to {t}"),
                        None => format!("  {parsed} is not mapped in any dictionary"),
                    },
                };
                let trimmed = text.trim();
                let text_info = if trimmed.is_empty() {
                    String::new()
                } else {
                    let mut found = dicts
                        .reverse_lookup(&Translation::String(trimmed.to_owned()))
                        .into_iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>();
                    found.sort();
                    if found.is_empty() {
                        format!("  {trimmed} is not in the dictionary")
                    } else {
                        format!("  {trimmed} is mapped to: {}", found.join(", "))
                    }
                };
                let target = match &self.writable {
                    Some((_, path)) => format!("to {}", path.display()),
                    None => "nowhere: the profile has no dictionary file".to_owned(),
                };
                vec![
                    Line::from(
                        format!("add translation {target}  tab: switch  enter: add  esc: cancel")
                            .dim(),
                    ),
                    field_line("outline", outline, *field == EntryField::Outline),
                    Line::from(outline_info).dim(),
                    field_line("text", text, *field == EntryField::Text),
                    Line::from(text_info).dim(),
                ]
            }
        }
    }

    /// Switches to the next [`ChordMode`] and saves it to the profile.
    fn cycle_chord_mode(&mut self) {
        let modes = ChordMode::ALL;
        let i = modes.iter().position(|&m| m == self.engine.chord_mode());
        let mode = modes[i.map_or(0, |i| (i + 1) % modes.len())];
        self.engine.set_chord_mode(mode);
        let line = match self.config.save_chord_mode(&self.profile, mode) {
            Ok(()) => Line::from(format!("chord mode: {}", mode.name())),
            Err(e) => Line::from(format!("chord mode: {} (not saved: {e})", mode.name())).red(),
        };
        self.push(line);
    }

    /// Reads the configuration in a directory typed by the user and switches to its default
    /// profile, keeping the current one if it fails.
    fn switch_config_dir(&mut self, input: &str) {
        let dir = config::expand_home(input.trim());
        let setup = Setup::load_dir(&dir);
        let line = match setup {
            Ok(setup) => {
                self.window = None;
                self.dictionaries = setup.profile.dictionary_sources(&setup.system);
                self.writable = Profile::writable_of(&self.dictionaries);
                self.engine.set_system(Box::new(setup.system), setup.dicts);
                self.engine.set_chord_mode(setup.profile.chord_mode);
                self.engine.set_repeat(setup.profile.repeat());
                self.engine
                    .set_format_options(setup.profile.format_options());
                self.config = setup.config;
                self.profile = setup.profile_name;
                Line::from(format!(
                    "config: {} (profile: {})",
                    self.config.path().display(),
                    self.profile
                ))
            }
            Err(e) => Line::from(format!(
                "config dir not loaded: {:#}",
                anyhow::Error::from(e)
            ))
            .red(),
        };
        self.push(line);
    }

    /// Reads the dictionaries of the profile again, keeping the current ones if it fails.
    fn reload_dictionaries(&mut self) {
        let line = match self.config.load_dictionaries(&self.profile) {
            Ok((dictionaries, dicts)) => {
                self.engine.set_dictionaries(dicts);
                self.writable = Profile::writable_of(&dictionaries);
                self.dictionaries = dictionaries;
                Line::from("dictionaries reloaded")
            }
            Err(e) => Line::from(format!(
                "dictionaries not reloaded: {:#}",
                anyhow::Error::from(e)
            ))
            .red(),
        };
        self.push(line);
    }

    /// Reads the configuration file again and applies the profile, keeping the current one if it
    /// fails. The translations survive unless the profile switched systems.
    fn reload_config(&mut self) {
        let setup = match Setup::reload(&self.config, &self.profile) {
            Ok(setup) => setup,
            Err(e) => {
                let e = anyhow::Error::from(e);
                self.push(Line::from(format!("configuration not reloaded: {e:#}")).red());
                return;
            }
        };
        let same_system = self
            .config
            .profile(&self.profile)
            .is_ok_and(|p| p.system == setup.profile.system);
        self.dictionaries = setup.profile.dictionary_sources(&setup.system);
        self.writable = Profile::writable_of(&self.dictionaries);
        if same_system {
            self.engine.set_dictionaries(setup.dicts);
        } else {
            self.window = None;
            self.engine.set_system(Box::new(setup.system), setup.dicts);
        }
        self.engine.set_chord_mode(setup.profile.chord_mode);
        self.engine.set_repeat(setup.profile.repeat());
        self.engine
            .set_format_options(setup.profile.format_options());
        self.config = setup.config;
        self.push(Line::from("configuration reloaded"));
    }

    /// Connects to a device if it is time to retry, or drains the commands of the engine.
    fn update(&mut self) {
        if !self.connected {
            if self
                .last_attempt
                .is_none_or(|t| t.elapsed() >= RECONNECT_INTERVAL)
            {
                self.last_attempt = Some(Instant::now());
                // A failed refresh keeps the old device list, which the next attempt retries.
                let _ = self.hid.refresh_devices();
                if self.engine.connect(&self.hid) {
                    self.connected = true;
                    self.push(Line::from("connected"));
                }
            }
            return;
        }
        for command in self.engine.poll() {
            let line = match command {
                EngineCommand::Translated {
                    stroke,
                    paper,
                    output,
                    ..
                } => {
                    if let Some(backend) = &mut self.output
                        && let Err(e) = output::send(backend.as_mut(), &output)
                    {
                        self.push(Line::from(format!("failed to type: {e}")).red());
                    }
                    for request in output.iter().filter_map(EngineRequest::of) {
                        match request {
                            EngineRequest::Quit => self.quit = true,
                            EngineRequest::Lookup => self.open(Window::Lookup {
                                text: String::new(),
                            }),
                            EngineRequest::AddTranslation => self.open(Window::AddTranslation {
                                outline: String::new(),
                                text: String::new(),
                                field: EntryField::Outline,
                            }),
                            EngineRequest::ReloadDictionaries => self.reload_dictionaries(),
                            EngineRequest::ReloadConfig => self.reload_config(),
                            EngineRequest::ReconnectMachine => {
                                self.reload_dictionaries();
                                self.engine.disconnect();
                                self.connected = false;
                                self.last_attempt = None;
                                self.push(Line::from("reconnecting"));
                            }
                        }
                    }
                    self.push_entry(Entry::Stroke {
                        stroke,
                        paper,
                        output: output::summary(&output),
                    });
                    continue;
                }
                EngineCommand::NotTranslated(message) => Line::from(message).dim(),
                EngineCommand::Disconnected => {
                    self.connected = false;
                    Line::from("disconnected").red()
                }
            };
            self.push(line);
        }
    }

    /// Appends a message to the log.
    fn push(&mut self, line: Line<'static>) {
        self.push_entry(Entry::Message(line));
    }

    /// Appends a log entry, dropping the oldest past [`LOG_CAPACITY`].
    fn push_entry(&mut self, entry: Entry) {
        if self.log.len() == LOG_CAPACITY {
            self.log.pop_front();
        }
        self.log.push_back(entry);
    }

    /// Draws the status line and the configuration line above the newest log lines that fit.
    fn draw(&self, frame: &mut Frame) {
        let [status, config, log] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Fill(1),
        ])
        .areas(frame.area());

        let state = if self.connected {
            "connected".bold()
        } else {
            "waiting for a Plover HID device".into()
        };
        let hints = format!(
            "  profile: {}  chord mode: {}  m: switch  output: {}  o: toggle  t: tape  d: dictionaries  q: quit",
            self.profile,
            self.engine.chord_mode().name(),
            if self.engine.output_enabled() {
                "on"
            } else {
                "off"
            },
        );
        frame.render_widget(Line::from(vec![state, hints.dim()]), status);

        let config_line = match &self.prompt {
            Some(input) => Line::from(vec![
                "config dir: ".into(),
                input.clone().bold(),
                "█".into(),
                "  enter: load  esc: cancel".dim(),
            ]),
            None => Line::from(vec![
                format!("config: {}", self.config.path().display()).into(),
                "  c: change dir".dim(),
            ]),
        };
        frame.render_widget(config_line, config);

        let log = match &self.window {
            Some(window) => {
                let lines = self.window_lines(window);
                let height = u16::try_from(lines.len() + 1).unwrap_or(u16::MAX);
                let [area, log] =
                    Layout::vertical([Constraint::Length(height), Constraint::Fill(1)]).areas(log);
                frame.render_widget(Paragraph::new(lines), area);
                log
            }
            None => log,
        };
        let log = if self.paper_tape {
            let [header, log] =
                Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(log);
            let keys = self.engine.system.keyboard().paper_tape_header();
            frame.render_widget(Line::from(keys).dim(), header);
            log
        } else {
            log
        };
        let skip = self.log.len().saturating_sub(usize::from(log.height));
        let lines: Vec<Line> = self
            .log
            .iter()
            .skip(skip)
            .map(|e| e.line(self.paper_tape))
            .collect();
        frame.render_widget(Paragraph::new(lines), log);
    }
}

fn main() -> anyhow::Result<()> {
    let args = Args::from_env_or_exit();
    if args.command == Some(Command::Doctor) {
        Report::new(&args).print_and_exit();
    }
    let setup = Setup::load(args.load_config()?, args.profile.as_deref())?;
    let dictionaries = setup.profile.dictionary_sources(&setup.system);
    let mut engine = Engine::new(Box::new(setup.system), setup.profile.chord_mode);
    engine.dicts = setup.dicts;
    engine.set_format_options(setup.profile.format_options());
    engine.set_repeat(setup.profile.repeat());
    let hid = HidApi::new().context("unable to initialize HID")?;

    let mut app = App::new(engine, setup.config, setup.profile_name, hid, dictionaries);
    ratatui::run(|terminal| app.run(terminal))?;
    Ok(())
}
