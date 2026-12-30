//! Pictures of the window in each of its states, drawn without a screen.

use egui_system_font_provider::SystemFontProvider;
use qlover::config::app::{AppSetting, Appearance};

use super::*;
use crate::app::Installed;

/// Brings the window to a state.
type Open = fn(&mut Gui);

/// States that look the same on every platform, by the names of their pictures.
const COMMON: [(&str, Open); 10] = [
    ("dictionaries", |gui| gui.click("Dictionaries")),
    ("plugins", |gui| gui.click("Plugins")),
    ("strokes", |gui| {
        gui.click("Strokes");
        gui.stroke("KAT");
        gui.stroke("TKOG");
    }),
    ("messages", |gui| {
        gui.events.send(Event::OutputEnabled(false)).unwrap();
        gui.events.send(Event::OutputEnabled(true)).unwrap();
        let failure = Event::OutputFailed("failed to type: no access".to_owned());
        gui.events.send(failure).unwrap();
        gui.click("Messages");
    }),
    ("installed-plugin", |gui| {
        gui.harness.state_mut().install_plugin = |_, _, _| Ok(());
        install_defaults(gui);
    }),
    ("settings", |gui| gui.click("Settings")),
    ("add-translation", |gui| {
        gui.stroke("KAT");
        gui.stroke("TRA");
    }),
    ("remove-profile", |gui| {
        gui.click("Settings");
        gui.click("Remove…");
    }),
    ("replace-plugin", |gui| {
        gui.harness.state_mut().taken_dir = |_| Some("plugins/qlover-defaults".into());
        gui.click("Plugins");
        gui.click("Fill in qlover-defaults");
        gui.click("Install");
    }),
    ("install-failure", |gui| {
        gui.harness.state_mut().install_plugin =
            |_, _, _| Err(io::Error::other("fatal: could not resolve host: github.com").into());
        install_defaults(gui);
    }),
];

/// States that depend on the platform, by the names of their pictures.
const BY_PLATFORM: [(&str, Open); 3] = [
    // The top bar leaves room for the buttons of the window on macOS.
    ("lookup", |gui| {
        gui.stroke("KAT");
        gui.stroke("TKOG");
        gui.click("Lookup");
        gui.type_text("cat");
    }),
    // The advice is how to install git there.
    ("install-without-git", |gui| {
        gui.harness.state_mut().install_plugin = |_, _, _| Err(GitMissing.into());
        install_defaults(gui);
    }),
    // The advice is how to grant it there, and its arrows are in a font of the system.
    ("permission", |gui| {
        let missing = if cfg!(target_os = "linux") {
            Permission::Uinput
        } else {
            Permission::Accessibility
        };
        gui.events
            .send(Event::OutputPermission(Some(missing)))
            .unwrap();
        gui.run();
    }),
];

/// Installs the default plugin from the tab.
fn install_defaults(gui: &mut Gui) {
    gui.click("Plugins");
    gui.click("Fill in qlover-defaults");
    gui.click("Install");
    gui.wait_for_plugin();
}

/// Saves pictures of the window in a state, in each size and appearance.
fn save(to: &Path, name: &str, start: impl Fn(&Path) -> Gui, open: Open) {
    for (size, width, height) in [("wide", 1000.0, 640.0), ("narrow", 420.0, 960.0)] {
        for (theme, appearance) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
            let dir = directory();
            let mut gui = start(dir.path());
            gui.harness.set_size(vec2(width, height));
            // eframe adds it only to a real window.
            let fonts = std::sync::Arc::new(SystemFontProvider::new());
            gui.harness.ctx.add_font_provider(fonts);
            let app = gui.harness.state_mut();
            app.set_app(AppSetting::Appearance(appearance));
            app.messages.clear();
            gui.run();
            open(&mut gui);
            let file = to.join(format!("{name}-{size}-{theme}.png"));
            gui.harness.render().unwrap().save(file).unwrap();
        }
    }
}

/// Returns the folder to save to, which `QLOVER_SCREENSHOTS` names.
fn folder() -> PathBuf {
    let to = PathBuf::from(std::env::var_os("QLOVER_SCREENSHOTS").expect("a folder to save to"));
    fs::create_dir_all(&to).unwrap();
    to
}

#[test]
#[ignore = "`just screenshots` runs it"]
fn by_platform() {
    let to = folder();
    for (name, open) in BY_PLATFORM {
        save(&to, name, Gui::new, open);
    }
}

#[test]
#[ignore = "`just screenshots` runs it"]
fn common() {
    let to = folder();
    let start_empty = |dir: &Path| {
        // The default system may be in another plugin.
        let config = "[profiles.default]\nsystem = \"lapwing\"\n";
        fs::write(dir.join("config.toml"), config).unwrap();
        let setup = Setup::start(Config::load_dir(dir).unwrap(), None).unwrap();
        Gui::of(OperatingSystem::default(), setup.0)
    };
    save(&to, "welcome", start_empty, |_| ());
    save(&to, "welcome-end", start_empty, |gui| {
        gui.harness.state_mut().installed = Some(Installed {
            name: "qlover-defaults".to_owned(),
            from_welcome: true,
            problem: None,
        });
        gui.click("Dismiss");
    });
    for (name, open) in COMMON {
        save(&to, name, Gui::new, open);
    }
}
