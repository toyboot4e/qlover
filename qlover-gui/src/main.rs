//! The GUI frontend of qlover.

use std::{collections::VecDeque, sync::mpsc, thread, time::Duration};

use eframe::egui::{self, RichText};
use qlover::{
    Engine, EngineCommand, hidapi::HidApi, input::chord::ChordMode,
    model::systems::en::EnglishStenoSystem,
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
    /// The engine thread stopped, with the reason.
    Failed(String),
}

/// Runs the engine on a thread of its own, waking the UI on each event.
///
/// On macOS, hidapi runs the run loop of the calling thread while it enumerates devices, which must
/// not happen on the main thread under winit.
fn spawn_engine(ctx: egui::Context) -> mpsc::Receiver<EngineEvent> {
    let (tx, rx) = mpsc::channel();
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
        let mut engine = Engine::new(Box::new(EnglishStenoSystem::new()), ChordMode::default());
        loop {
            engine.connect_loop(&mut hid);
            if !send(EngineEvent::Connected) {
                return;
            }
            'connected: loop {
                let commands = engine.poll();
                if commands.is_empty() {
                    thread::sleep(POLL_INTERVAL);
                }
                for command in commands {
                    let disconnected = matches!(command, EngineCommand::Disconnected);
                    if !send(EngineEvent::Command(command)) {
                        return;
                    }
                    if disconnected {
                        break 'connected;
                    }
                }
            }
        }
    });
    rx
}

/// Line of the log.
enum Entry {
    /// A device connected.
    Connected,
    /// The device disconnected.
    Disconnected,
    /// A chord formed a stroke.
    Stroke(String),
    /// A chord did not form a stroke, with a message.
    NotTranslated(String),
}

/// State of the GUI frontend.
struct App {
    /// Receives the events of the engine thread.
    events: mpsc::Receiver<EngineEvent>,
    /// Whether a device is connected.
    connected: bool,
    /// Why the engine thread stopped, if it did.
    failure: Option<String>,
    /// Log lines, oldest first.
    log: VecDeque<Entry>,
}

impl App {
    /// Creates an [`App`] and starts the engine thread.
    fn new(ctx: &egui::Context) -> Self {
        Self {
            events: spawn_engine(ctx.clone()),
            connected: false,
            failure: None,
            log: VecDeque::new(),
        }
    }

    /// Appends a log line, dropping the oldest past [`LOG_CAPACITY`].
    fn push(&mut self, entry: Entry) {
        if self.log.len() == LOG_CAPACITY {
            self.log.pop_front();
        }
        self.log.push_back(entry);
    }
}

impl eframe::App for App {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            let entry = match event {
                EngineEvent::Connected => {
                    self.connected = true;
                    Entry::Connected
                }
                EngineEvent::Command(EngineCommand::Translated { stroke, .. }) => {
                    Entry::Stroke(stroke)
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
        egui::CentralPanel::default().show(ui, |ui| {
            // Colors come from the theme, so that they read on light and dark backgrounds alike.
            let error = ui.visuals().error_fg_color;
            if let Some(failure) = &self.failure {
                ui.colored_label(error, failure);
            } else if self.connected {
                ui.label(RichText::new("connected").strong());
            } else {
                ui.label("waiting for a Plover HID device");
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for entry in &self.log {
                        let text = match entry {
                            Entry::Connected => RichText::new("connected"),
                            Entry::Disconnected => RichText::new("disconnected").color(error),
                            Entry::Stroke(stroke) => RichText::new(stroke).strong(),
                            Entry::NotTranslated(message) => RichText::new(message).weak(),
                        };
                        ui.label(text.monospace());
                    }
                });
        });
    }
}

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    eframe::run_native(
        "qlover",
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
