//! The GUI frontend of qlover.

use std::{collections::VecDeque, sync::mpsc, thread, time::Duration};

use eframe::egui::{self, RichText};
use qlover::{
    Engine, EngineCommand,
    config::{Args, Command, Config, Report},
    hidapi::HidApi,
    input::chord::ChordMode,
    model::{
        dictionary::Dictionaries,
        systems::{StenoSystem, en::EnglishStenoSystem},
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
}

/// Change that the UI asks of the engine thread.
enum Control {
    /// Switch to a chord mode.
    ChordMode(ChordMode),
    /// Resume or suspend typing.
    Output(bool),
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
    dicts: Dictionaries,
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
        let mut engine = Engine::new(Box::new(EnglishStenoSystem::new()), mode);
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
                        Control::Output(enabled) => engine.set_output(enabled),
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
    /// A chord formed a stroke, with the edits it makes to the text.
    Stroke(String, String),
    /// A chord did not form a stroke, with a message.
    NotTranslated(String),
    /// The user changed a setting.
    Setting(String),
    /// Something failed.
    Error(String),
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
    /// Whether a device is connected.
    connected: bool,
    /// Why the engine thread stopped, if it did.
    failure: Option<String>,
    /// Log lines, oldest first.
    log: VecDeque<Entry>,
}

impl App {
    /// Creates an [`App`] and starts the engine thread.
    fn new(
        ctx: &egui::Context,
        config: Config,
        profile: String,
        chord_mode: ChordMode,
        dicts: Dictionaries,
    ) -> Self {
        let (events, controls) = spawn_engine(ctx.clone(), chord_mode, dicts);
        Self {
            events,
            controls,
            chord_mode,
            output_enabled: true,
            config,
            profile,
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
        });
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
                EngineEvent::Command(EngineCommand::Translated { stroke, output, .. }) => {
                    Entry::Stroke(stroke, output::summary(&output))
                }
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
        egui::CentralPanel::default().show(ui, |ui| {
            self.status_bar(ui);
            ui.separator();
            // Colors come from the theme, so that they read on light and dark backgrounds alike.
            let error = ui.visuals().error_fg_color;
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for entry in &self.log {
                        let text = match entry {
                            Entry::Connected => RichText::new("connected"),
                            Entry::Disconnected => RichText::new("disconnected").color(error),
                            Entry::Stroke(stroke, diff) => {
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
        Report::new(&args, EnglishStenoSystem::new().keyboard()).print_and_exit();
    }
    let config = Config::load(args.config.as_deref())?;
    let profile_name = config.profile_name(args.profile.as_deref()).to_owned();
    let profile = config.profile(&profile_name)?;
    let dicts = profile.load_dictionaries(EnglishStenoSystem::new().keyboard())?;

    eframe::run_native(
        "qlover",
        eframe::NativeOptions::default(),
        Box::new(move |cc| {
            Ok(Box::new(App::new(
                &cc.egui_ctx,
                config,
                profile_name,
                profile.chord_mode,
                dicts,
            )))
        }),
    )?;
    Ok(())
}
