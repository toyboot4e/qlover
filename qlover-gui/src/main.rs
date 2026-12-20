//! The GUI frontend of qlover.

use std::{collections::VecDeque, sync::mpsc, thread, time::Duration};

use eframe::egui::{self, Color32, RichText};
use qlover::{Engine, EngineCommand, hidapi::HidApi, model::systems::en::EnglishStenoSystem};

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
        let mut engine = Engine::new(Box::new(EnglishStenoSystem::new()));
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

/// State of the GUI frontend.
struct App {
    /// Receives the events of the engine thread.
    events: mpsc::Receiver<EngineEvent>,
    /// Whether a device is connected.
    connected: bool,
    /// Why the engine thread stopped, if it did.
    failure: Option<String>,
    /// Log lines, oldest first.
    log: VecDeque<RichText>,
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
    fn push(&mut self, line: RichText) {
        if self.log.len() == LOG_CAPACITY {
            self.log.pop_front();
        }
        self.log.push_back(line.monospace());
    }
}

impl eframe::App for App {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            let line = match event {
                EngineEvent::Connected => {
                    self.connected = true;
                    RichText::new("connected").color(Color32::GREEN)
                }
                EngineEvent::Command(EngineCommand::Translated { stroke, .. }) => {
                    RichText::new(stroke).strong()
                }
                EngineEvent::Command(EngineCommand::NotTranslated(message)) => {
                    RichText::new(message).weak()
                }
                EngineEvent::Command(EngineCommand::Disconnected) => {
                    self.connected = false;
                    RichText::new("disconnected").color(Color32::RED)
                }
                EngineEvent::Failed(reason) => {
                    log::error!("{reason}");
                    self.failure = Some(reason);
                    continue;
                }
            };
            self.push(line);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(failure) = &self.failure {
                ui.colored_label(Color32::RED, failure);
            } else if self.connected {
                ui.colored_label(Color32::GREEN, "connected");
            } else {
                ui.colored_label(Color32::YELLOW, "waiting for a Plover HID device");
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &self.log {
                        ui.label(line.clone());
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
