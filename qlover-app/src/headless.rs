//! The frontend without a window, which prints strokes and messages.

#[cfg(test)]
mod test;

use std::{
    error::Error,
    process, thread,
    time::{Duration, Instant},
};

use qlover::{
    Engine, EngineCommand, EngineRequest,
    cli::Args,
    config::{ConfigError, Setting, Setup},
    hidapi::HidApi,
    input::{self, Health},
    output::{self, Output},
    permission::{Permission, PermissionWatch},
    remote::Remote,
    session::{Session, Update},
};

/// Time between checks for new strokes and commands.
const POLL_INTERVAL: Duration = Duration::from_millis(1);

/// Time between attempts to connect to a device.
const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);

/// Prints an error with its sources and exits.
fn exit_with(e: &dyn Error) -> ! {
    print_error(e);
    process::exit(1);
}

/// Prints an error with its sources.
fn print_error(e: &dyn Error) {
    eprintln!("error: {e}");
    let mut source = e.source();
    while let Some(e) = source {
        eprintln!("  caused by: {e}");
        source = e.source();
    }
}

/// Logs a [`Permission`] that lacks, with how to grant it.
fn warn_of(permission: &Permission) {
    log::warn!("{permission}: {}", permission.advice());
    if let Some(command) = permission.command() {
        eprintln!("{command}");
    }
    eprintln!("documentation: {}", permission.guide());
}

/// Applies an update that was read again to the engine, or logs why there is none.
fn reload(
    engine: &mut Engine,
    session: &mut Session,
    read: fn(&mut Session) -> Result<Update, ConfigError>,
    what: &str,
) {
    match read(session) {
        Ok(update) => {
            update.apply(engine);
            println!("{what} reloaded");
            for problem in session.take_problems() {
                print_error(&problem);
            }
        }
        Err(e) => log::error!("{what} not reloaded: {e}"),
    }
}

/// Changes the settings of a `{PLOVER:set_config:…}` command, or logs why it does not.
fn set_config(engine: &mut Engine, session: &mut Session, options: &str) {
    let settings = match Setting::from_command(options) {
        Ok(settings) => settings,
        Err(e) => return log::error!("settings not changed: {e}"),
    };
    for setting in settings {
        let message = format!("{}: {setting}", setting.label());
        match session.set(setting) {
            Ok(change) => {
                change.update.apply(engine);
                println!("{message}");
                if let Err(e) = change.saved {
                    log::error!("{message}, but not saved: {e}");
                }
                for problem in session.take_problems() {
                    print_error(&problem);
                }
            }
            Err(e) => log::error!("not changed, {message}: {e}"),
        }
    }
}

/// The engine, what it types with, and where its settings are.
struct Cli {
    /// Engine that reads the device.
    engine: Engine,
    /// Configuration, profile and dictionaries in use.
    session: Session,
    /// Backend that types into the focused application.
    output: Box<dyn Output>,
    /// Whether to drop the devices and connect to them again.
    reconnect: bool,
}

impl Cli {
    /// Does what a `{PLOVER:…}` command asks.
    fn request(&mut self, request: EngineRequest) {
        let Self {
            engine, session, ..
        } = self;
        match request {
            EngineRequest::Quit => process::exit(0),
            EngineRequest::Lookup
            | EngineRequest::AddTranslation
            | EngineRequest::Suggestions
            | EngineRequest::Configure
            | EngineRequest::Focus => println!("{request:?} needs the TUI or the GUI"),
            EngineRequest::ReloadDictionaries => {
                reload(
                    engine,
                    session,
                    Session::reload_dictionaries,
                    "dictionaries",
                );
            }
            EngineRequest::ReloadConfig => {
                reload(engine, session, Session::reload, "configuration")
            }
            EngineRequest::SetConfig(options) => set_config(engine, session, &options),
            EngineRequest::ReconnectMachine => {
                reload(
                    engine,
                    session,
                    Session::reload_dictionaries,
                    "dictionaries",
                );
                self.reconnect = true;
            }
        }
    }

    /// Takes in a command of the engine, typing its edits.
    fn command(&mut self, command: EngineCommand) {
        match command {
            EngineCommand::Translated { stroke, output, .. } => {
                println!("{stroke}  {}", output::summary(&output));
                match self.engine.send(self.output.as_mut(), &output) {
                    Ok(missing) => {
                        if let Some(message) = output::describe_missing(&missing) {
                            log::warn!("{message}");
                        }
                    }
                    Err(e) => log::error!("failed to type: {e}"),
                }
                for request in output.iter().filter_map(EngineRequest::of) {
                    self.request(request);
                }
            }
            EngineCommand::NotTranslated(s) => println!("{s}"),
            EngineCommand::Disconnected(device) => println!("disconnected {device}"),
        }
    }

    /// Connects to the devices that are there by now, and tells which, why others cannot be used,
    /// and once that none is there, given what it told of that last.
    fn connect(&mut self, hid: &mut HidApi, last: &mut String) {
        for new in self.engine.connect(hid) {
            match new {
                Ok(device) => println!("connected to {device}!"),
                Err(e) => match e.permission() {
                    Some(permission) => warn_of(permission),
                    None => log::error!("{e}"),
                },
            }
        }
        let (summary, health) = input::summary(self.engine.devices());
        if health == Health::Waiting && summary != *last {
            println!("{summary}");
        }
        *last = summary;
    }
}

/// Runs the engine with the configuration that [`Args`] pick until the user quits.
pub(crate) fn run(args: &Args) -> ! {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let config = args.start_config().unwrap_or_else(|e| exit_with(&e));
    let (setup, problems) =
        Setup::start(config, args.profile.as_deref()).unwrap_or_else(|e| exit_with(&e));
    for problem in problems {
        print_error(&problem);
    }

    let mut hid = HidApi::new().unwrap_or_else(|e| exit_with(&e));
    let remote = Remote::listen_or_log(setup.config.dir());
    let (session, start) = Session::new(setup);
    let mut permissions = PermissionWatch::default();
    permissions.poll();
    if let Some(permission) = permissions.missing() {
        warn_of(permission);
        permission.prompt();
    }
    let mut cli = Cli {
        engine: start.engine(),
        session,
        output: output::new().unwrap_or_else(|e| exit_with(&e)),
        reconnect: false,
    };

    let mut last_search = None::<Instant>;
    let mut last_summary = String::new();
    loop {
        if permissions.poll() {
            match permissions.missing() {
                Some(permission) => warn_of(permission),
                None => match output::new() {
                    Ok(output) => {
                        cli.output = output;
                        println!("typing is allowed now");
                    }
                    Err(e) => log::error!("not typing: {e}"),
                },
            }
        }
        for command in remote.iter().flat_map(Remote::commands) {
            if let Some(request) = cli.engine.run_command(&command) {
                cli.request(request);
            }
        }
        if std::mem::take(&mut cli.reconnect) {
            cli.engine.disconnect();
            // The threads of the devices need a moment to close them.
            last_search = Some(Instant::now());
        }
        for command in cli.engine.poll() {
            cli.command(command);
        }
        if last_search.is_none_or(|t| t.elapsed() >= RECONNECT_INTERVAL) {
            last_search = Some(Instant::now());
            cli.connect(&mut hid, &mut last_summary);
        }
        thread::sleep(POLL_INTERVAL);
    }
}
