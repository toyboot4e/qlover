//! The terminal frontend of qlover.

use std::{
    collections::VecDeque,
    io,
    time::{Duration, Instant},
};

use anyhow::Context as _;
use qlover::{
    Engine, EngineCommand,
    config::{Args, Command, Config, Report},
    hidapi::HidApi,
    input::chord::ChordMode,
    model::systems::{StenoSystem, en::EnglishStenoSystem},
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
    log: VecDeque<Line<'static>>,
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
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    return Ok(());
                }
                KeyCode::Char('m') => self.cycle_chord_mode(),
                KeyCode::Char('o') => self.engine.toggle_output(),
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
                EngineCommand::Translated { stroke, output, .. } => {
                    if let Some(backend) = &mut self.output
                        && let Err(e) = output::send(backend.as_mut(), &output)
                    {
                        self.push(Line::from(format!("failed to type: {e}")).red());
                    }
                    Line::from(vec![
                        stroke.bold(),
                        "  ".into(),
                        output::summary(&output).into(),
                    ])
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

    /// Appends a log line, dropping the oldest past [`LOG_CAPACITY`].
    fn push(&mut self, line: Line<'static>) {
        if self.log.len() == LOG_CAPACITY {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    /// Draws the status line above the newest log lines that fit.
    fn draw(&self, frame: &mut Frame) {
        let [status, log] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(frame.area());

        let state = if self.connected {
            "connected".bold()
        } else {
            "waiting for a Plover HID device".into()
        };
        let hints = format!(
            "  profile: {}  chord mode: {}  m: switch  output: {}  o: toggle  q: quit",
            self.profile,
            self.engine.chord_mode().name(),
            if self.engine.output_enabled() {
                "on"
            } else {
                "off"
            },
        );
        frame.render_widget(Line::from(vec![state, hints.dim()]), status);

        let skip = self.log.len().saturating_sub(usize::from(log.height));
        let lines: Vec<Line> = self.log.iter().skip(skip).cloned().collect();
        frame.render_widget(Paragraph::new(lines), log);
    }
}

fn main() -> anyhow::Result<()> {
    let args = Args::from_env_or_exit();
    if args.command == Some(Command::Doctor) {
        Report::new(&args, EnglishStenoSystem::new().keyboard()).print_and_exit();
    }
    let config = Config::load(args.config.as_deref())?;
    let profile_name = config.profile_name(args.profile.as_deref()).to_owned();
    let profile = config.profile(&profile_name)?;
    let mut engine = Engine::new(Box::new(EnglishStenoSystem::new()), profile.chord_mode);
    engine.dicts = profile.load_dictionaries(engine.system.keyboard())?;
    let hid = HidApi::new().context("unable to initialize HID")?;

    let mut app = App::new(engine, config, profile_name, hid);
    ratatui::run(|terminal| app.run(terminal))?;
    Ok(())
}
