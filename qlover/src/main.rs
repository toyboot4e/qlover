//! A stenography engine in Rust.

use std::{error::Error, process};

use qlover::{
    Engine, EngineCommand,
    config::{Args, Config},
    model::systems::en::EnglishStenoSystem,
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

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args = Args::from_env_or_exit();
    let config = Config::load(args.config.as_deref()).unwrap_or_else(|e| exit_with(&e));
    let profile = config
        .profile(config.profile_name(args.profile.as_deref()))
        .unwrap_or_else(|e| exit_with(&e));

    let mut hid = hidapi::HidApi::new().unwrap_or_else(|e| exit_with(&e));
    let mut engine = Engine::new(Box::new(EnglishStenoSystem::new()), profile.chord_mode);
    engine.dicts = profile
        .load_dictionaries()
        .unwrap_or_else(|e| exit_with(&e));
    let _output = output::new().unwrap();

    loop {
        println!("connecting to a new device..");
        engine.connect_loop(&mut hid);
        println!("..connected!");

        'connected: loop {
            for cmd in engine.poll() {
                match cmd {
                    EngineCommand::Translated { stroke, .. } => {
                        // output.send(output).unwrap();
                        println!("tr: {}", stroke);
                    }
                    EngineCommand::NotTranslated(s) => {
                        println!("{}", s);
                        // output.send_string(&s).unwrap();
                    }
                    EngineCommand::Disconnected => break 'connected,
                }
            }
        }
    }
}
