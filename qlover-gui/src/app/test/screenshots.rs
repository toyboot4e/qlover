//! Pictures of the window in each of its states, drawn without a screen.

use egui_system_font_provider::SystemFontProvider;
use qlover::config::app::{AppSetting, Appearance, Language, WindowLayout};

use super::*;
use crate::app::{
    Installed,
    feedback::{Diagnostics, SendError, Sending},
    update::{Release, Updates},
};

/// State of the window to take pictures of.
struct Screen {
    /// Name of the pictures.
    name: &'static str,
    /// What depends on the platform, if anything. One screen stands for the top bar of all.
    differs: Option<&'static str>,
    /// Starts the window, given the folder of the configuration.
    start: fn(&Path) -> Gui,
    /// Brings the window to the state.
    open: fn(&mut Gui),
}

const SCREENS: &[Screen] = &[
    Screen {
        name: "welcome",
        differs: None,
        start: start_empty,
        open: |gui| {
            // A new user has no file yet, which hides the choice of its place.
            fs::remove_file(gui.app().session.config().path()).unwrap();
            let app = gui.harness.state_mut();
            app.portable = Some(false);
            // The pictures do not depend on the folders of the computer.
            app.portable_folders = |portable| match portable {
                true => vec!["/opt/qlover/qlover-data".into()],
                false => vec!["~/.config/qlover".into(), "~/.local/share/qlover".into()],
            };
            gui.run();
        },
    },
    Screen {
        name: "welcome-end",
        differs: None,
        start: start_empty,
        open: |gui| {
            gui.harness.state_mut().installed = Some(Installed {
                name: "qlover-defaults".to_owned(),
                done: "installed",
                plugin: None,
                from_welcome: true,
                problem: None,
            });
            gui.click("Dismiss");
        },
    },
    Screen {
        name: "dictionaries-broken",
        differs: None,
        start: |dir| {
            fs::write(dir.join("user.json"), "{").unwrap();
            fs::remove_file(dir.join("main.json")).unwrap();
            start_with_problems(dir)
        },
        open: |gui| gui.click("Dictionaries"),
    },
    Screen {
        name: "dictionaries-skipped",
        differs: None,
        start: |dir| {
            fs::write(dir.join("user.json"), r#"{"KAT": "cat", "QX": "x"}"#).unwrap();
            fs::write(dir.join("main.json"), r#"{"Q": "x", "QX": "y"}"#).unwrap();
            Gui::new(dir)
        },
        open: |gui| gui.click("Dictionaries"),
    },
    Screen {
        name: "system-broken",
        differs: None,
        start: |dir| {
            let config = "[profiles.default]\nsystem = \"mine\"\ndictionaries = [\"main.json\"]\n";
            fs::write(dir.join("config.toml"), config).unwrap();
            start_with_problems(dir)
        },
        open: |gui| {
            gui.harness.state_mut().dismiss_welcome();
            gui.run();
            gui.click("Settings");
        },
    },
    Screen {
        name: "dictionaries-add",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Dictionaries");
            gui.click("Add");
        },
    },
    Screen {
        name: "dictionaries-insert",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Dictionaries");
            row(gui, "main.json").click_secondary();
            gui.run();
            gui.harness.get_by_label_contains("Insert below").click();
            gui.run();
        },
    },
    Screen {
        name: "lookup",
        differs: Some("room for the buttons of the window in the top bar"),
        start: Gui::new,
        open: |gui| {
            gui.stroke("KAT");
            gui.stroke("TKOG");
            gui.click("Lookup");
            gui.click_text_field();
            gui.type_text("cat");
            gui.click("Remove KAT/TKOG → cat dog");
        },
    },
    Screen {
        name: "dictionaries",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Dictionaries");
            for path in ["builtin:numbers", "system:words.json"] {
                assert!(gui.harness.state_mut().add_dictionary(path));
            }
            gui.run();
        },
    },
    Screen {
        name: "drop",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Dictionaries");
            gui.harness.input_mut().hovered_files = vec![Default::default()];
            gui.harness.run_steps(2);
        },
    },
    Screen {
        name: "plugins",
        differs: None,
        start: Gui::new,
        open: |gui| gui.open_plugins(),
    },
    Screen {
        name: "uninstall",
        differs: None,
        start: Gui::new,
        open: |gui| {
            let dir = gui.app().session.plugins()[0].dir().to_owned();
            gui.open_plugins();
            gui.harness.state_mut().uninstalled_plugin = Some(dir);
            gui.run();
        },
    },
    Screen {
        name: "strokes",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Strokes");
            gui.stroke("KAT");
            gui.stroke("TKOG");
        },
    },
    Screen {
        name: "messages",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.events.send(Event::OutputEnabled(false)).unwrap();
            gui.events.send(Event::OutputEnabled(true)).unwrap();
            let failure = Event::OutputFailed("failed to type: no access".to_owned());
            gui.events.send(failure).unwrap();
            gui.click("Messages");
        },
    },
    Screen {
        name: "settings",
        differs: None,
        start: Gui::new,
        open: |gui| gui.click("Settings"),
    },
    Screen {
        name: "strokes-settings",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Settings");
        },
    },
    Screen {
        name: "application",
        differs: None,
        start: Gui::new,
        open: |gui| {
            let entry = Place::DesktopEntry("none/entry".into());
            let startup = Startup::new(entry, Path::new("qlover"), &Args::default());
            gui.harness.state_mut().set_startup(Some(startup));
            gui.click("Settings");
            gui.click("Application");
        },
    },
    Screen {
        name: "columns",
        differs: None,
        start: Gui::new,
        open: |gui| {
            let columns = AppSetting::Layout(WindowLayout::Columns);
            gui.harness.state_mut().set_app(columns);
            // A real window widens to this by itself.
            let size = gui.harness.ctx.content_rect().size();
            gui.harness.set_size(size.max(vec2(628.0, 0.0)));
            gui.run();
            gui.click("Dictionaries");
        },
    },
    Screen {
        name: "keymap",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Settings");
            gui.click("Keymaps");
            gui.pick("Protocol", "Keyboard");
            gui.harness
                .get_by_label("space presses nothing")
                .scroll_to_me();
            gui.harness.run_steps(32);
            for (key, steno) in [("space presses nothing", "-Z"), ("w presses T-", "Nothing")] {
                gui.click(key);
                gui.click(steno);
            }
            gui.click("w presses nothing instead of T-");
        },
    },
    Screen {
        name: "keymap-protocols",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Settings");
            gui.click("Keymaps");
            gui.harness
                .get_by_role_and_label(Role::ComboBox, "Protocol")
                .click();
            gui.run();
        },
    },
    Screen {
        name: "add-translation",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.stroke("KAT");
            gui.stroke("TRA");
        },
    },
    Screen {
        name: "remove-profile",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Settings");
            gui.click("Remove…");
        },
    },
    Screen {
        name: "installed-plugin",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.harness.state_mut().install_plugin = |_, _, _, _| Ok(());
            install_defaults(gui);
        },
    },
    Screen {
        name: "replace-plugin",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.harness.state_mut().taken_dir = |_| Some("plugins/qlover-defaults".into());
            gui.open_plugins();
            gui.click("Fill in qlover-defaults");
            gui.click("Install");
        },
    },
    Screen {
        name: "install-without-git",
        differs: Some("advice to install git"),
        start: Gui::new,
        open: |gui| {
            gui.harness.state_mut().install_plugin = |_, _, _, _| Err(CommandError::NoGit);
            install_defaults(gui);
        },
    },
    Screen {
        name: "install-failure",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.harness.state_mut().install_plugin = |_, _, _, _| {
                Err(io::Error::other("fatal: could not resolve host: github.com").into())
            };
            install_defaults(gui);
        },
    },
    Screen {
        name: "devices",
        differs: None,
        start: Gui::new,
        open: |gui| {
            let port = |port, name: &str| DeviceInfo {
                name: name.to_owned(),
                ..DeviceInfo::serial_port(Machine::GeminiPr, port)
            };
            let devices = vec![
                status(hid("Javelin".to_owned()), DeviceState::Connected),
                status(DeviceInfo::keyboard(), DeviceState::Off),
                status(port("/dev/ttyACM0", "Arduino Uno"), DeviceState::Silent),
                status(port("/dev/ttyACM1", "Steno board"), DeviceState::Connected),
            ];
            gui.events.send(Event::Devices(devices)).unwrap();
            gui.harness
                .state_mut()
                .set(Setting::Machine(Machine::GeminiPr, true));
            gui.run();
            gui.click("Plover HID, Gemini PR");
        },
    },
    Screen {
        name: "keyboards",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.harness
                .get_by_role_and_label(Role::ComboBox, "Keyboard display")
                .click();
            gui.run();
            let place = gui.harness.get_by_label("Uni v4").rect().center();
            gui.harness.hover_at(place);
            gui.run();
        },
    },
    // Windows asks for none.
    #[cfg(not(windows))]
    Screen {
        name: "permission",
        differs: Some("advice to grant it, with arrows in a font of the system"),
        start: Gui::new,
        open: |gui| {
            let missing = if cfg!(target_os = "linux") {
                Permission::Uinput
            } else {
                Permission::Accessibility
            };
            gui.events
                .send(Event::OutputPermission(Some(missing)))
                .unwrap();
            gui.run();
        },
    },
    Screen {
        name: "update",
        differs: None,
        start: Gui::new,
        open: |gui| {
            offer_update(gui);
            gui.run();
        },
    },
    Screen {
        name: "update-settings",
        differs: None,
        start: Gui::new,
        open: |gui| {
            offer_update(gui);
            gui.click("Later");
            gui.click("Settings");
            gui.click_page(SettingsPage::Application);
        },
    },
    Screen {
        name: "feedback",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Settings");
            gui.click_page(SettingsPage::Feedback);
            let form = gui.harness.state_mut().feedback.as_mut().unwrap();
            form.diagnostics = Diagnostics::Read("- Version: qlover 0.1.0".to_owned());
            gui.run();
        },
    },
    Screen {
        name: "feedback-failed",
        differs: None,
        start: Gui::new,
        open: |gui| {
            gui.click("Settings");
            gui.click_page(SettingsPage::Feedback);
            let form = gui.harness.state_mut().feedback.as_mut().unwrap();
            form.diagnostics = Diagnostics::Read("- Version: qlover 0.1.0".to_owned());
            form.name = "Ada".to_owned();
            form.message = "The window stays empty after waking up.".to_owned();
            form.sending = Sending::Failed(SendError::Full);
            gui.run();
        },
    },
];

/// Shows a new version, as if it had been looked for.
fn offer_update(gui: &mut Gui) {
    let app = gui.harness.state_mut();
    app.set_app(AppSetting::CheckUpdates(false));
    let mut updates = Updates::new(Arc::new(|| Ok(None)), Arc::default());
    updates.release = Some(Release {
        version: "9.0.0".to_owned(),
        page: "https://example.com".to_owned(),
        install: Ok(Arc::new(|_| Ok(()))),
    });
    app.updates = Some(updates);
    gui.run();
}

/// Starts the window as for a new user, without the system of the profile.
fn start_empty(dir: &Path) -> Gui {
    // The default system may be in another plugin.
    let config = "[profiles.default]\nsystem = \"lapwing\"\n";
    fs::write(dir.join("config.toml"), config).unwrap();
    let setup = Setup::start(Config::load_dir(dir).unwrap(), None).unwrap();
    Gui::of(OperatingSystem::default(), setup.0)
}

/// Installs the default plugin from the settings.
fn install_defaults(gui: &mut Gui) {
    gui.open_plugins();
    gui.click("Fill in qlover-defaults");
    gui.click("Install");
    gui.wait_for_plugin();
}

/// Returns the language that `QLOVER_SCREENSHOTS_LANGUAGE` names, or the default one.
fn language() -> Language {
    let name = std::env::var("QLOVER_SCREENSHOTS_LANGUAGE").unwrap_or_default();
    let mut languages = Language::ALL.into_iter();
    languages.find(|l| l.name() == name).unwrap_or_default()
}

/// Saves pictures of a screen, in each size and appearance.
fn save(to: &Path, screen: &Screen) {
    for (size, width, height) in [("wide", 1000.0, 640.0), ("narrow", 420.0, 960.0)] {
        for (theme, appearance) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
            let dir = directory();
            let mut gui = (screen.start)(dir.path());
            gui.harness.set_size(vec2(width, height));
            // eframe adds it only to a real window.
            let fonts = SystemFontProvider::new().with_locale(Some(language().name()));
            let fonts = std::sync::Arc::new(fonts);
            gui.harness.ctx.add_font_provider(fonts);
            let app = gui.harness.state_mut();
            app.set_app(AppSetting::Appearance(appearance));
            app.messages.clear();
            gui.run();
            (screen.open)(&mut gui);
            if language() != Language::default() {
                // The screens open by their names in English.
                let app = gui.harness.state_mut();
                app.set_app(AppSetting::Language(language()));
                // Dragged files keep the window from settling.
                gui.harness.run_steps(4);
            }
            let file = to.join(format!("{}-{size}-{theme}.png", screen.name));
            gui.harness.render().unwrap().save(file).unwrap();
        }
    }
}

/// Saves pictures of screens into the folder that `QLOVER_SCREENSHOTS` names.
fn save_all<'a>(screens: impl IntoIterator<Item = &'a Screen>) {
    let to = PathBuf::from(std::env::var_os("QLOVER_SCREENSHOTS").expect("a folder to save to"));
    fs::create_dir_all(&to).unwrap();
    for screen in screens {
        save(&to, screen);
    }
}

#[test]
#[ignore = "`just screenshots` runs it"]
fn all() {
    save_all(SCREENS);
}

#[test]
#[ignore = "`just screenshots by_platform` runs it"]
fn by_platform() {
    save_all(SCREENS.iter().filter(|screen| screen.differs.is_some()));
}

/// Strokes of Lapwing for "Hello, world!", the first of which writes the next word with a capital.
const HELLO: [&str; 4] = ["H-L", "KW-BG", "WORLD", "TP-BG"];

/// Systems whose desktops the tours of the website draw.
const TOURS: [OperatingSystem; 3] = [
    OperatingSystem::Mac,
    OperatingSystem::Windows,
    OperatingSystem::Nix,
];

/// Saves a picture of the window under the name of a step.
type SaveStep<'a> = &'a mut dyn FnMut(&mut Gui, &str);

/// Saves pictures for the tour of the website, in each appearance.
fn save_tour(
    os: OperatingSystem,
    name: &str,
    start: fn(&Path) -> Gui,
    show: fn(&mut Gui, SaveStep),
) {
    let to = PathBuf::from(std::env::var_os("QLOVER_SCREENSHOTS").expect("a folder to save to"));
    let to = to.join(match os {
        OperatingSystem::Mac => "macos",
        OperatingSystem::Windows => "windows",
        OperatingSystem::Nix => "linux",
        _ => unreachable!("the website has no such tour"),
    });
    fs::create_dir_all(&to).unwrap();
    for (theme, appearance) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
        let dir = directory();
        let mut gui = start(dir.path());
        gui.harness.ctx.set_os(os);
        gui.harness.set_pixels_per_point(2.0);
        // The next frame scales the old size, over any new one.
        gui.run();
        gui.harness.set_size(vec2(720.0, 600.0));
        // The website draws its own.
        gui.harness.set_render_cursor(false);
        let fonts = std::sync::Arc::new(SystemFontProvider::new());
        gui.harness.ctx.add_font_provider(fonts);
        let app = gui.harness.state_mut();
        app.set_app(AppSetting::Appearance(appearance));
        app.messages.clear();
        gui.run();
        show(&mut gui, &mut |gui, step| {
            let file = to.join(format!("{name}{step}-{theme}.png"));
            // A scroll bar shows below the pointer.
            gui.harness.remove_cursor();
            gui.run();
            gui.harness.render().unwrap().save(file).unwrap();
        });
    }
}

/// Needs a folder of plugins without qlover-defaults.
#[test]
#[ignore = "`just tour` runs it"]
fn tour_welcome() {
    for os in TOURS {
        save_tour(os, "welcome", start_empty, |gui, save| {
            fs::remove_file(gui.app().session.config().path()).unwrap();
            let os = gui.harness.ctx.os();
            let app = gui.harness.state_mut();
            app.portable = Some(false);
            app.portable_folders = match os {
                OperatingSystem::Windows => |portable| match portable {
                    true => {
                        vec![r"C:\Users\me\AppData\Local\Programs\Qlover\qlover-data".into()]
                    }
                    false => vec![r"C:\Users\me\AppData\Roaming\qlover".into()],
                },
                OperatingSystem::Mac => |portable| match portable {
                    true => vec!["/Applications/qlover-data".into()],
                    false => vec!["~/.config/qlover".into(), "~/.local/share/qlover".into()],
                },
                _ => |portable| match portable {
                    true => vec!["~/.local/opt/qlover/qlover-data".into()],
                    false => vec!["~/.config/qlover".into(), "~/.local/share/qlover".into()],
                },
            };
            gui.run();
            save(gui, "");
        });
    }
}

/// Needs a folder of plugins with qlover-defaults.
#[test]
#[ignore = "`just tour` runs it"]
fn tour_hello() {
    for os in TOURS {
        save_hello(os);
    }
}

fn save_hello(os: OperatingSystem) {
    let start = |dir: &Path| {
        fs::write(dir.join("config.toml"), "").unwrap();
        fs::remove_dir_all(dir.join("systems")).unwrap();
        Gui::new(dir)
    };
    save_tour(os, "", start, |gui, save| {
        let keyboard = status(hid("Uni v4".to_owned()), DeviceState::Connected);
        gui.events.send(Event::Devices(vec![keyboard])).unwrap();
        gui.run();
        gui.harness.state_mut().installed = Some(Installed {
            name: "qlover-defaults".to_owned(),
            done: "installed",
            plugin: None,
            from_welcome: true,
            problem: None,
        });
        gui.run();
        save(gui, "installed");
        gui.click("Close");
        let typing = match gui.harness.ctx.os() {
            OperatingSystem::Mac => Some(Permission::Accessibility),
            OperatingSystem::Nix => Some(Permission::Uinput),
            // Windows asks for none.
            _ => None,
        };
        if typing.is_some() {
            gui.events.send(Event::OutputPermission(typing)).unwrap();
            gui.run();
            save(gui, "permission");
            gui.events.send(Event::OutputPermission(None)).unwrap();
            gui.run();
        }
        if gui.harness.ctx.os() == OperatingSystem::Nix {
            let missing = Permission::Hidraw {
                vendor: 0x1234,
                product: 0x5678,
            };
            let denied = DeviceState::Failed(ConnectError::Denied(missing));
            let keyboard = |state| Event::Devices(vec![status(hid("Uni v4".to_owned()), state)]);
            gui.events.send(keyboard(denied)).unwrap();
            gui.run();
            save(gui, "permission-hid");
            gui.events.send(keyboard(DeviceState::Connected)).unwrap();
            gui.run();
        }
        gui.harness.state_mut().unread_errors = 0;
        gui.click("Settings");
        save(gui, "system");
        gui.click("qlover-defaults/lapwing");
        save(gui, "lapwing");
        gui.click("Settings");
        gui.click("Strokes");
        gui.harness.remove_cursor();
        gui.run();
        save(gui, "hello-0");
        for (i, steno) in HELLO.iter().enumerate() {
            gui.stroke(steno);
            save(gui, &format!("hello-{}", i + 1));
        }
        assert!(gui.shows("4 strokes"));
    });
}
