//! The terminal frontend of qlover.

use std::{
    collections::VecDeque,
    io,
    time::{Duration, Instant},
};

use qlover::{
    Engine, EngineCommand, hidapi::HidApi, input::chord::ChordMode,
    model::systems::en::EnglishStenoSystem,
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
    /// HID context that devices are found in.
    hid: HidApi,
    /// Whether a device is connected.
    connected: bool,
    /// Time of the last attempt to connect, or `None` before the first.
    last_attempt: Option<Instant>,
    /// Log lines, oldest first.
    log: VecDeque<Line<'static>>,
}

impl App {
    /// Creates an [`App`] with no device connected.
    fn new(hid: HidApi) -> Self {
        Self {
            engine: Engine::new(Box::new(EnglishStenoSystem::new()), ChordMode::default()),
            hid,
            connected: false,
            last_attempt: None,
            log: VecDeque::new(),
        }
    }

    /// Draws and updates until the user quits.
    fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        loop {
            self.update();
            terminal.draw(|frame| self.draw(frame))?;
            if event::poll(FRAME_TIME)?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
                && (matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
                    || key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL))
            {
                return Ok(());
            }
        }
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
                EngineCommand::Translated { stroke, .. } => Line::from(stroke).bold(),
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
        frame.render_widget(Line::from(vec![state, "  q: quit".dim()]), status);

        let skip = self.log.len().saturating_sub(usize::from(log.height));
        let lines: Vec<Line> = self.log.iter().skip(skip).cloned().collect();
        frame.render_widget(Paragraph::new(lines), log);
    }
}

fn main() -> io::Result<()> {
    let hid = HidApi::new().map_err(io::Error::other)?;
    let mut app = App::new(hid);
    ratatui::run(|terminal| app.run(terminal))
}
