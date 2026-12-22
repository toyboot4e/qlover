//! A stenography engine in Rust.

use std::{error::Error, process};

use qlover::{
    Engine, EngineCommand, EngineRequest,
    config::{Args, Command, Config, Report, Setup},
    output,
};

/// Prints an error with its sources and exits.
fn exit_with(e: &dyn Error) -> ! {
    eprintln!("error: {e}");
    let mut source = e.source();
    while let Some(e) = source {
        eprintln!("  caused by: {e}");
        source = e.source();
    }
    process::exit(1);
}

/// Reads the dictionaries of the profile again, keeping the current ones if it fails.
fn reload_dictionaries(engine: &mut Engine, config: &Config, profile: &str) {
    match config.load_dictionaries(profile) {
        Ok((_, dicts)) => {
            engine.set_dictionaries(dicts);
            println!("dictionaries reloaded");
        }
        Err(e) => log::error!("dictionaries not reloaded: {e}"),
    }
}

/// Reads the configuration file again and applies the profile, keeping the current one if it
/// fails. The translations survive unless the profile switched systems.
fn reload_config(engine: &mut Engine, config: &mut Config, profile: &str) {
    let setup = match Setup::reload(config, profile) {
        Ok(setup) => setup,
        Err(e) => {
            log::error!("configuration not reloaded: {e}");
            return;
        }
    };
    let same_system = config
        .profile(profile)
        .is_ok_and(|p| p.system == setup.profile.system);
    if same_system {
        engine.set_dictionaries(setup.dicts);
    } else {
        engine.set_system(Box::new(setup.system), setup.dicts);
    }
    engine.set_chord_mode(setup.profile.chord_mode);
    engine.set_format_options(setup.profile.format_options());
    engine.set_repeat(setup.profile.repeat());
    *config = setup.config;
    println!("configuration reloaded");
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args = Args::from_env_or_exit();
    if args.command == Some(Command::Doctor) {
        Report::new(&args).print_and_exit();
    }
    let config = args.load_config().unwrap_or_else(|e| exit_with(&e));
    let setup = Setup::load(config, args.profile.as_deref()).unwrap_or_else(|e| exit_with(&e));

    let mut hid = hidapi::HidApi::new().unwrap_or_else(|e| exit_with(&e));
    let mut engine = Engine::new(Box::new(setup.system), setup.profile.chord_mode);
    engine.dicts = setup.dicts;
    engine.set_format_options(setup.profile.format_options());
    engine.set_repeat(setup.profile.repeat());
    let (mut config, profile) = (setup.config, setup.profile_name);
    let mut out = output::new().unwrap_or_else(|e| exit_with(&e));

    loop {
        println!("connecting to a new device..");
        engine.connect_loop(&mut hid);
        println!("..connected!");

        'connected: loop {
            for cmd in engine.poll() {
                match cmd {
                    EngineCommand::Translated { stroke, output, .. } => {
                        println!("{stroke}  {}", output::summary(&output));
                        if let Err(e) = output::send(out.as_mut(), &output) {
                            log::error!("failed to type: {e}");
                        }
                        let mut reconnect = false;
                        for request in output.iter().filter_map(EngineRequest::of) {
                            match request {
                                EngineRequest::Quit => return,
                                EngineRequest::Lookup | EngineRequest::AddTranslation => {
                                    println!("{request:?} needs the TUI or the GUI");
                                }
                                EngineRequest::ReloadDictionaries => {
                                    reload_dictionaries(&mut engine, &config, &profile);
                                }
                                EngineRequest::ReloadConfig => {
                                    reload_config(&mut engine, &mut config, &profile);
                                }
                                EngineRequest::ReconnectMachine => {
                                    reload_dictionaries(&mut engine, &config, &profile);
                                    reconnect = true;
                                }
                            }
                        }
                        if reconnect {
                            engine.disconnect();
                            break 'connected;
                        }
                    }
                    EngineCommand::NotTranslated(s) => println!("{s}"),
                    EngineCommand::Disconnected => break 'connected,
                }
            }
        }
    }
}
