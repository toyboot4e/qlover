//! The terminal frontend of qlover.

use std::{
    collections::VecDeque,
    io,
    time::{Duration, Instant},
};

use anyhow::Context as _;
use qlover::{
    Engine, EngineCommand,
    config::{self, Args, Command, Config, Report, Setup},
    hidapi::HidApi,
    input::chord::ChordMode,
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
}

impl App {
    /// Creates an [`App`] with no device connected.
    fn new(engine: Engine, config: Config, profile: String, hid: HidApi) -> Self {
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
                KeyCode::Char('m') => self.cycle_chord_mode(),
                KeyCode::Char('o') => self.engine.toggle_output(),
                KeyCode::Char('t') => self.paper_tape = !self.paper_tape,
                _ => {}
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
                self.engine.set_system(Box::new(setup.system), setup.dicts);
                self.engine.set_chord_mode(setup.profile.chord_mode);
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
            "  profile: {}  chord mode: {}  m: switch  output: {}  o: toggle  t: tape  q: quit",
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
    let mut engine = Engine::new(Box::new(setup.system), setup.profile.chord_mode);
    engine.dicts = setup.dicts;
    engine.set_format_options(setup.profile.format_options());
    let hid = HidApi::new().context("unable to initialize HID")?;

    let mut app = App::new(engine, setup.config, setup.profile_name, hid);
    ratatui::run(|terminal| app.run(terminal))?;
    Ok(())
}
