//! The engine, which runs on a thread of its own.

use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use qlover::{
    Engine, EngineCommand, EngineRequest, EntryField,
    hidapi::HidApi,
    input::{ConnectError, DeviceInfo, DeviceStatus, Machine},
    model::{
        dictionary::Untypable,
        entries::{EntryFilter, FoundEntry},
        suggestions::Suggestion,
    },
    output::{self, Output},
    permission::{Permission, PermissionWatch},
    remote::Remote,
    session::{Start, Update},
};

/// Time the engine thread sleeps when the device has nothing new.
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Time between searches for devices to connect to.
const SEARCH_INTERVAL: Duration = Duration::from_secs(1);

/// Most entries that the lookup lists.
const ENTRIES_SHOWN: usize = 100;

/// Event that the engine thread sends to the UI.
#[derive(Debug, Clone)]
pub(crate) enum Event {
    /// A device connected.
    Connected(DeviceInfo),
    /// A device cannot be used, for another reason than before.
    NotConnected(ConnectError),
    /// Devices that are plugged in or to be read, as of now.
    Devices(Vec<DeviceStatus>),
    /// The engine reported a command.
    Command(EngineCommand),
    /// Keys of the last chord on a device, by their bits.
    Keys(Machine, u64),
    /// A command sent from outside asks something of the UI.
    Request(EngineRequest),
    /// Outlines of the last words.
    Suggestions(Vec<Suggestion>),
    /// Typing into the focused application failed, with the reason.
    OutputFailed(String),
    /// Writing the log of strokes and translations failed, with the reason.
    LogFailed(String),
    /// Entries of each dictionary that the keyboard layout lacks keys for.
    UntypableEntries(Vec<Option<Untypable>>),
    /// Typing lacks a permission, or none anymore.
    OutputPermission(Option<Permission>),
    /// Typing was resumed or suspended.
    OutputEnabled(bool),
    /// The engine thread stopped, with the reason.
    Failed(String),
    /// Entries that the lookup finds, up to [`ENTRIES_SHOWN`], and how many there are.
    FoundEntries(Vec<FoundEntry>, usize),
    /// Entries of the dictionary that the user views.
    ViewedEntries(Vec<FoundEntry>),
    /// What the add-translation window starts with.
    LastEntry(Option<(EntryField, String)>),
    /// What the dictionaries map the outline and the text of the add-translation window to.
    EntryInfo(String, String),
}

/// Change that the UI asks of the engine thread.
pub(crate) enum Control {
    /// Follow a change of the session.
    Update(Update),
    /// Resume or suspend typing.
    Output(bool),
    /// Give a field of a window the focus of the engine, or take it back.
    Focus(Option<EntryField>),
    /// Find entries of the dictionaries.
    FindEntries(EntryFilter),
    /// List the entries of one dictionary, by its index.
    ViewEntries(usize, EntryFilter),
    /// Tell what a new entry starts with.
    LastEntry,
    /// Describe what an outline and a text map to.
    DescribeEntry(String, String),
    /// Drop the devices and connect to them again.
    Reconnect,
}

/// Engine with the backend that it types with.
pub(crate) struct Worker {
    /// Engine that translates strokes.
    pub engine: Engine,
    /// Backend that types into the focused application, or `None` if there is none.
    pub output: Option<Box<dyn Output>>,
}

impl Worker {
    /// Does what the UI asks, and returns the answers.
    pub(crate) fn control(&mut self, control: Control) -> Option<Event> {
        let engine = &mut self.engine;
        match control {
            Control::Update(update) => update.apply(engine),
            Control::Output(enabled) => engine.set_output(enabled),
            Control::Focus(field) => engine.focus_entry(field),
            Control::FindEntries(filter) => {
                let layout = engine.system.keyboard();
                let (found, count) = filter.find(engine.dictionaries(), layout, ENTRIES_SHOWN);
                return Some(Event::FoundEntries(found, count));
            }
            Control::ViewEntries(index, filter) => {
                let layout = engine.system.keyboard();
                let found = filter.find_in(engine.dictionaries(), index, layout);
                return Some(Event::ViewedEntries(found));
            }
            Control::LastEntry => return Some(Event::LastEntry(engine.last_entry())),
            Control::DescribeEntry(outline, text) => {
                let (outline_info, text_info) = engine.describe_entry(&outline, &text);
                return Some(Event::EntryInfo(outline_info, text_info));
            }
            Control::Reconnect => engine.disconnect(),
        }
        None
    }

    /// Types the edits of a command of the engine, and returns the events that follow.
    pub(crate) fn command(&mut self, command: EngineCommand) -> Vec<Event> {
        let mut events = Vec::new();
        if let EngineCommand::Translated { output, .. } = &command {
            if let Some(backend) = &mut self.output {
                let failure = match self.engine.send(backend.as_mut(), output) {
                    Ok(missing) => output::describe_missing(&missing),
                    Err(e) => Some(format!("failed to type: {e}")),
                };
                events.extend(failure.map(Event::OutputFailed));
            }
            events.extend(self.engine.take_log_error().map(Event::LogFailed));
            events.push(Event::Suggestions(self.engine.suggest()));
        }
        if let Some((machine, bits)) = self.engine.last_keys() {
            events.push(Event::Keys(machine, bits));
        }
        events.push(Event::Command(command));
        events
    }
}

/// Error of an event that no UI is left to receive.
struct UiClosed;

/// Runs the engine on a thread of its own, waking the UI on each event.
///
/// Returns the receiver of its events and the sender of [`Control`]s.
///
/// On macOS, hidapi runs the run loop of the calling thread while it enumerates devices, which must
/// not happen on the main thread under winit.
pub(crate) fn spawn(
    ctx: egui::Context,
    start: Start,
    remotes: Vec<Remote>,
) -> (mpsc::Receiver<Event>, mpsc::Sender<Control>) {
    let (tx, events) = mpsc::channel();
    let (controls, rx) = mpsc::channel();
    let send = move |event| {
        let sent = tx.send(event);
        ctx.request_repaint();
        sent.map_err(|_| UiClosed)
    };
    // An error only tells that the UI is gone.
    thread::spawn(move || run(start.engine(), &rx, &remotes, send));
    (events, controls)
}

/// Runs an engine until the UI is gone, which the error tells.
fn run(
    engine: Engine,
    controls: &mpsc::Receiver<Control>,
    remotes: &[Remote],
    send: impl Fn(Event) -> Result<(), UiClosed>,
) -> Result<(), UiClosed> {
    let mut hid = match HidApi::new() {
        Ok(hid) => hid,
        Err(e) => return send(Event::Failed(format!("unable to initialize HID: {e}"))),
    };
    let mut worker = Worker {
        engine,
        output: None,
    };
    let mut permissions = PermissionWatch::default();
    let mut devices = Vec::new();
    let mut last_search = None::<Instant>;
    let mut started = false;
    loop {
        let changed = permissions.poll();
        let missing = permissions.missing();
        if changed {
            send(Event::OutputPermission(missing.cloned()))?;
        }
        if !started || (changed && missing.is_none()) {
            started = true;
            match output::new() {
                Ok(output) => worker.output = Some(output),
                // The missing permission is the reason, which the UI knows.
                Err(_) if missing.is_some() => {}
                Err(e) => send(Event::OutputFailed(format!("not typing: {e}")))?,
            }
        }
        let enabled = worker.engine.output_enabled();
        while let Ok(control) = controls.try_recv() {
            match control {
                Control::Update(_) => last_search = None,
                // The threads of the devices need a moment to close them.
                Control::Reconnect => last_search = Some(Instant::now()),
                _ => {}
            }
            if let Some(event) = worker.control(control) {
                send(event)?;
            }
        }
        for command in remotes.iter().flat_map(Remote::commands) {
            if let Some(request) = worker.engine.run_command(&command) {
                send(Event::Request(request))?;
            }
        }
        if let Some(backend) = &mut worker.output
            && let Some(counts) = worker.engine.count_untypable(backend.as_mut())
        {
            send(Event::UntypableEntries(counts))?;
        }
        let commands = worker.engine.poll();
        if commands.is_empty() {
            thread::sleep(POLL_INTERVAL);
        }
        for command in commands {
            for event in worker.command(command) {
                send(event)?;
            }
        }
        if last_search.is_none_or(|t| t.elapsed() >= SEARCH_INTERVAL) {
            last_search = Some(Instant::now());
            for new in worker.engine.connect(&mut hid) {
                send(new.map_or_else(Event::NotConnected, Event::Connected))?;
            }
        }
        if worker.engine.devices() != devices {
            devices = worker.engine.devices().to_vec();
            send(Event::Devices(devices.clone()))?;
        }
        if worker.engine.output_enabled() != enabled {
            send(Event::OutputEnabled(worker.engine.output_enabled()))?;
        }
    }
}
