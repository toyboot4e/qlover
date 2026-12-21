//! A stenography engine in Rust.

use std::{error::Error, process};

use qlover::{
    Engine, EngineCommand, EngineRequest,
    config::{Args, Command, Report, Setup},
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
    if args.command == Some(Command::Doctor) {
        Report::new(&args).print_and_exit();
    }
    let config = args.load_config().unwrap_or_else(|e| exit_with(&e));
    let setup = Setup::load(config, args.profile.as_deref()).unwrap_or_else(|e| exit_with(&e));

    let mut hid = hidapi::HidApi::new().unwrap_or_else(|e| exit_with(&e));
    let mut engine = Engine::new(Box::new(setup.system), setup.profile.chord_mode);
    engine.dicts = setup.dicts;
    engine.set_format_options(setup.profile.format_options());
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
                        for request in output.iter().filter_map(EngineRequest::of) {
                            match request {
                                EngineRequest::Quit => return,
                                EngineRequest::Lookup | EngineRequest::AddTranslation => {
                                    println!("{request:?} needs the TUI or the GUI");
                                }
                            }
                        }
                    }
                    EngineCommand::NotTranslated(s) => println!("{s}"),
                    EngineCommand::Disconnected => break 'connected,
                }
            }
        }
    }
}
