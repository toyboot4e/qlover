//! A stenography engine in Rust.

use qlover::{
    Engine, EngineCommand, input::chord::ChordMode, model::systems::en::EnglishStenoSystem, output,
};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let mut hid = hidapi::HidApi::new().unwrap_or_else(|e| panic!("unable to initialize HID: {e}"));
    let sys = EnglishStenoSystem::new();
    let mut engine = Engine::new(Box::new(sys), ChordMode::default());
    let _output = output::new().unwrap();

    // Test
    let dict = serde_json::from_str(r#"{ "a": "abc"}"#).unwrap();
    engine.dicts.stack.push(dict);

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
