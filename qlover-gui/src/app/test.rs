#[cfg(feature = "screenshots")]
mod screenshots;

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
};

use eframe::egui::{
    Context, Key, Modifiers, MouseWheelSource, MouseWheelUnit, RawInput, Rect, Theme,
    ThemePreference, TouchPhase, ViewportCommand, ViewportEvent, ViewportId, WindowLevel,
    accesskit::{Role, Toggled},
    os::OperatingSystem,
    pos2, vec2,
};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use proptest::prelude::*;
use qlover::{
    Engine, EngineCommand, EngineRequest,
    cli::Args,
    config::{
        Config, PluginsDir, Setting, Setup, SystemSource,
        app::{AppSetting, AppSettings, Appearance, Language, WindowLayout},
        plugin::Plugin,
    },
    input::{
        ConnectError, DeviceInfo, DeviceState, DeviceStatus, Health, Machine, chord::ChordMode,
        plover_hid::Bitmask,
    },
    model::{
        board::BoardShape,
        dictionary::{Outline, Output},
        formatting::OutputCommand,
        keys::LetterWithSide,
        suggestions::Suggestion,
        translation::Diff,
    },
    permission::Permission,
    session::{Session, SystemKeymaps},
    state::AppState,
};

use test_strategy::proptest;

use super::{
    App, CommandError, DictionaryAction, Entry, InstallFailure, Installed, LOG_CAPACITY, LogTab,
    Reading, SettingsPage, SourceChange, TrayAction, Window,
    feedback::{Feedback, FeedbackForm},
};
use crate::{
    startup::{Place, Startup},
    theme,
    view::{
        self,
        plugins::{PluginList, PluginsAction},
    },
    worker::{Control, Event, Worker},
};

/// GUI with an engine on the same thread, with no device and nothing to type with.
pub(super) struct Gui {
    /// Runs the GUI without a screen.
    pub(super) harness: Harness<'static, App>,
    /// Engine that the GUI controls.
    worker: Worker,
    /// Sends events to the GUI.
    events: mpsc::Sender<Event>,
    /// Receives what the GUI asks.
    controls: mpsc::Receiver<Control>,
}

impl Gui {
    /// Starts the GUI with the configuration of a directory.
    pub(super) fn new(dir: &Path) -> Self {
        Self::on(OperatingSystem::default(), dir)
    }

    /// Starts the GUI as on a system, with the configuration of a directory.
    fn on(os: OperatingSystem, dir: &Path) -> Self {
        Self::of(
            os,
            Setup::load(Config::load_dir(dir).unwrap(), None).unwrap(),
        )
    }

    /// Starts the GUI as on a system, with a setup.
    fn of(os: OperatingSystem, setup: Setup) -> Self {
        Self::with_steps(os, setup, 0.25)
    }

    /// Returns the window with the seconds from one frame to the next.
    fn with_steps(os: OperatingSystem, setup: Setup, seconds: f32) -> Self {
        let (session, start) = Session::new(setup);
        let (events, rx) = mpsc::channel();
        let (tx, controls) = mpsc::channel();
        let worker = Worker {
            engine: start.engine(),
            output: None,
        };
        let mut harness = Harness::builder()
            .with_os(os)
            .with_size(vec2(1000.0, 1100.0))
            .with_max_steps(16)
            .with_step_dt(seconds)
            // The application finds other characters in the fonts of the system, which tests do not
            // depend on.
            .allow_missing_glyphs()
            .build_ui_state(
                |ui, app: &mut App| {
                    app.receive(&ui.ctx().clone());
                    view::draw(app, ui);
                },
                App::new(session, rx, tx),
            );
        harness.state_mut().pick_files = |_| Vec::new();
        harness.state_mut().pick_file = |_| None;
        harness.state_mut().pick_folder = |_| None;
        harness.state_mut().show_folder = |_| Ok(());
        harness.state_mut().taken_dir = |_| None;
        harness.state_mut().feedback = Some(FeedbackForm::new(Feedback {
            send: Arc::new(|_| Ok(())),
            diagnose: Arc::new(|_, _| Ok("- Version: 1".to_owned())),
        }));
        theme::apply(&harness.ctx);
        let mut gui = Self {
            harness,
            worker,
            events,
            controls,
        };
        gui.run();
        gui
    }

    /// Draws and passes messages until both sides are done.
    pub(super) fn run(&mut self) {
        loop {
            // Changes that wait for each other take more frames than a run may.
            while self.app().loading().is_some() {
                std::thread::sleep(std::time::Duration::from_millis(1));
                self.harness.step();
            }
            // The line that tells of loading is animated, so a run fails while something loads.
            let ran = self.harness.try_run();
            if self.app().loading().is_some() {
                continue;
            }
            ran.unwrap();
            let mut answered = false;
            while let Ok(control) = self.controls.try_recv() {
                if let Some(event) = self.worker.control(control) {
                    self.events.send(event).unwrap();
                    answered = true;
                }
            }
            if !answered {
                return;
            }
        }
    }

    /// Draws until no plugin is being installed.
    fn wait_for_plugin(&mut self) {
        while self.app().is_installing() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            self.harness.step();
        }
        self.run();
    }

    /// Clicks the field of the lookup for the start of a text.
    fn click_text_field(&mut self) {
        self.harness
            .get_by_role_and_label(Role::TextInput, "Text starts with")
            .click();
        self.run();
    }

    /// Strokes as the device would.
    fn stroke(&mut self, steno: &str) {
        let layout = self.worker.engine.system.keyboard();
        let stroke = layout.parse_stroke(steno).unwrap();
        let command = self.worker.engine.report_stroke(stroke);
        for event in self.worker.command(command) {
            self.events.send(event).unwrap();
        }
        self.run();
    }

    /// Clicks what has a label.
    pub(super) fn click(&mut self, label: &str) {
        self.harness.get_by_label(label).click();
        self.run();
    }

    /// Opens the settings in a window that shows them all.
    fn open_settings(&mut self) {
        self.harness.set_size(vec2(1000.0, 2400.0));
        self.run();
        self.click("Settings");
    }

    /// Opens a page of the settings in a window that shows it all.
    pub(super) fn open_page(&mut self, page: SettingsPage) {
        self.open_settings();
        self.click_page(page);
    }

    /// Clicks the tab of a page of the settings, which comes before a heading of the same name.
    fn click_page(&mut self, page: SettingsPage) {
        let label = page.label();
        let mut tabs = self.harness.query_all_by_label(&label);
        tabs.next().unwrap().click();
        drop(tabs);
        self.run();
    }

    /// Opens the page of the plugins in the settings.
    fn open_plugins(&mut self) {
        if !self.app().show_settings {
            self.click("Settings");
        }
        self.click_page(SettingsPage::Plugins);
    }

    /// Clicks at a place in the window.
    fn click_at(&mut self, at: eframe::egui::Pos2) {
        self.harness.hover_at(at);
        self.run();
        for pressed in [true, false] {
            self.harness.event(eframe::egui::Event::PointerButton {
                pos: at,
                button: eframe::egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        self.run();
    }

    /// Clicks an item of an open menu, which `behind` is not one of.
    fn click_item(&mut self, label: &str, behind: Option<Rect>) {
        let items = self.harness.get_all_by_label(label);
        let mut items = items.filter(|item| Some(item.rect()) != behind);
        items.next().unwrap().click();
        drop(items);
        self.run();
    }

    /// Picks a value of a list that drops down.
    fn pick(&mut self, list: &str, value: &str) {
        self.harness
            .get_by_role_and_label(Role::ComboBox, list)
            .click();
        self.run();
        self.click(value);
    }

    /// Types into the field with the keyboard focus.
    fn type_text(&mut self, text: &str) {
        self.harness
            .event(eframe::egui::Event::Text(text.to_owned()));
        self.run();
    }

    /// Scrolls what is at a place to the right, as a trackpad does.
    fn scroll_right(&mut self, at: eframe::egui::Pos2) {
        self.harness.hover_at(at);
        self.harness.event(eframe::egui::Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(-9999.0, 0.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        self.harness.run_steps(16);
        self.run();
    }

    /// Scrolls down what is on the right of the window.
    fn scroll(&mut self, by: f32) {
        let width = self.harness.ctx.content_rect().width();
        self.harness.hover_at(pos2(width * 0.75, 200.0));
        self.harness.event(eframe::egui::Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -by),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        // Scrolling is smooth, so it takes more frames than others.
        self.harness.run_steps(16);
        self.run();
    }

    /// Presses a key.
    fn press(&mut self, key: Key) {
        self.harness.key_press(key);
        self.run();
    }

    /// Returns whether a button is enabled.
    fn can_click(&self, label: &str) -> bool {
        let button = self.harness.get_by_role_and_label(Role::Button, label);
        !button.accesskit_node().is_disabled()
    }

    /// Returns whether a label shows that contains a text.
    pub(super) fn shows(&self, text: &str) -> bool {
        self.harness
            .query_all_by_label_contains(text)
            .next()
            .is_some()
    }

    pub(super) fn app(&self) -> &App {
        self.harness.state()
    }

    /// Returns the names of the dictionaries, with whether each is enabled.
    fn dictionaries(&self) -> Vec<(String, bool)> {
        let session = &self.app().session;
        let dictionaries = session.dictionaries().iter();
        dictionaries
            .map(|d| (session.config().source_name(&d.source), d.enabled))
            .collect()
    }
}

/// Copies the systems of the tests of qlover into a directory of a configuration.
fn write_systems(dir: &Path) {
    let systems = Path::new(env!("CARGO_MANIFEST_DIR")).join("../qlover/testdata/plugins/test");
    let entries = fs::read_dir(systems).unwrap().map(Result::unwrap);
    for system in entries.filter(|entry| entry.path().is_dir()) {
        let to = dir.join("systems").join(system.file_name());
        fs::create_dir_all(&to).unwrap();
        for file in fs::read_dir(system.path()).unwrap().map(Result::unwrap) {
            fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
    }
}

/// Creates a directory with a profile of two dictionaries.
pub(super) fn directory() -> tempfile::TempDir {
    // The recipe of the screenshots has a folder of plugins.
    if std::env::var_os("QLOVER_SCREENSHOTS").is_none() {
        Config::take_plugins_beside();
    }
    let dir = tempfile::tempdir().unwrap();
    let config = "[profiles.default]\ndictionaries = [\"user.json\", \"main.json\"]\n\n[profiles.quiet]\ndictionaries = [\"user.json\"]\n";
    let main = r##"{
        "KAT": "cat", "TKOG": "dog", "KAT/TKOG": "cat dog",
        "HRUP": "{PLOVER:lookup}", "TRA": "{PLOVER:add_translation}", "TPHOT": "{PLOVER:toggle}"
    }"##;
    fs::write(dir.path().join("config.toml"), config).unwrap();
    fs::write(dir.path().join("user.json"), "{}").unwrap();
    fs::write(dir.path().join("main.json"), main).unwrap();
    write_systems(dir.path());
    dir
}

/// Strokes that type nothing but edits, as text.
fn typed(engine: &mut Engine, steno: &str) -> String {
    let stroke = engine.system.keyboard().parse_stroke(steno).unwrap();
    qlover::output::summary(&engine.stroke(stroke).1)
}

#[test]
fn strokes_show_with_the_outlines_of_the_last_words() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Strokes");
    assert!(gui.shows("Plover HID"));
    gui.stroke("KAT");
    gui.stroke("TKOG");
    assert!(gui.shows("KAT/TKOG"));
    assert!(gui.shows("2 strokes"));
    assert!(gui.shows("\" dog\""));
}

/// Checks that a page of the settings shows only what belongs to it, whatever showed before.
#[proptest(cases = 12)]
fn a_page_of_the_settings_shows_alone(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(prop::collection::vec(0..5usize, 1..5))] pages: Vec<usize>,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_settings();
    gui.harness.set_size(vec2(width, 2400.0));
    gui.run();
    prop_assert!(gui.shows("New…"));
    for page in pages {
        gui.click_page(SettingsPage::ALL[page]);
        let shown = [
            "New…",
            "Reset keymap…",
            "Install a plugin",
            "Appearance",
            "Diagnostics",
        ];
        let shown = shown.map(|label| gui.shows(label));
        prop_assert_eq!(shown, [0, 1, 2, 3, 4].map(|i| i == page));
    }
}

#[test]
fn configuring_shows_the_settings_of_the_profile() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    for page in SettingsPage::ALL {
        gui.harness.state_mut().settings_page = page;
        gui.harness.state_mut().show_settings = false;
        let request = Event::Request(EngineRequest::Configure);
        gui.events.send(request).unwrap();
        gui.run();
        assert!(gui.shows("Devices"));
    }
}

#[test]
fn a_click_on_a_key_changes_what_it_presses() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Keymaps);
    gui.pick("Protocol", "Keyboard");
    let bit = Machine::Keyboard.key_bit("space").unwrap();
    let presses = |gui: &Gui| {
        let keys = gui.app().session.device_keys(Machine::Keyboard);
        keys.get(bit).map(|key| key.to_string())
    };
    gui.click("space presses nothing");
    gui.click("-Z");
    assert_eq!(presses(&gui).as_deref(), Some("-Z"));
    assert!(gui.shows("space presses -Z instead of nothing"));
    let saved = fs::read_to_string(dir.path().join("config.toml")).unwrap();
    assert!(saved.contains("[keymap.english.keyboard]"), "{saved}");
    gui.click("space presses -Z instead of nothing");
    gui.click("Nothing (default)");
    assert_eq!(presses(&gui), None);
    gui.click("q presses S-");
    gui.click("S- (default)");
    assert!(!gui.app().session.keymaps().is_changed(Machine::Keyboard));
    gui.click("q presses S-");
    gui.click("#");
    assert!(gui.app().session.keymaps().is_changed(Machine::Keyboard));
    for cancel in [
        |gui: &mut Gui| gui.click("Cancel"),
        |gui: &mut Gui| gui.press(Key::Escape),
    ] {
        gui.click("Reset keymap…");
        assert!(gui.shows("Reset the Keyboard keymap?"));
        assert!(gui.shows("Your changes are lost, in every profile with the system english."));
        cancel(&mut gui);
        assert!(!gui.shows("Reset the Keyboard keymap?"));
        assert!(gui.shows("q presses # instead of S-"));
    }
    gui.click("Reset keymap…");
    gui.click("Reset");
    assert!(!gui.shows("Reset the Keyboard keymap?"));
    assert!(gui.shows("q presses S-"));
    let messages = gui.app().messages.iter().map(|m| m.1.clone());
    assert_eq!(
        messages.collect::<Vec<_>>()[..2],
        [
            Entry::Message("Keyboard key space presses -Z".to_owned()),
            Entry::Message("Keyboard key space presses nothing".to_owned()),
        ]
    );
}

#[test]
fn the_keymap_follows_the_system() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Keymaps);
    let s = LetterWithSide::parse("S-");
    let bit = Machine::Keyboard.key_bit("space").unwrap();
    let app = gui.harness.state_mut();
    app.keymap_machine = Some(Machine::Keyboard);
    let system = app.session.system_name().clone();
    app.set_key(system, Machine::Keyboard, bit, s);
    for (system, changed) in [("other", false), ("english", true)] {
        let app = gui.harness.state_mut();
        app.set(Setting::System(SystemSource(system.into())));
        gui.run();
        assert_eq!(gui.app().session.system_name().to_string(), system);
        assert_eq!(gui.shows("space presses S- instead of nothing"), changed);
    }
}

#[test]
fn the_keymap_of_another_system_changes_without_using_it() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Keymaps);
    let in_use = gui.app().session.system_name().clone();
    let systems = gui.app().session.systems();
    let other = systems.iter().find(|s| s.to_string().contains("other"));
    let other = other.unwrap().clone();
    gui.harness
        .get_by_role_and_label(Role::ComboBox, "System")
        .click();
    gui.run();
    assert!(gui.shows(&format!("{in_use} (in use)")));
    gui.click_item(&other.to_string(), None);
    assert_eq!(*gui.app().shown_keymaps().system(), other);
    let bit = Machine::Keyboard.key_bit("space").unwrap();
    let key = Some(gui.app().shown_keymaps().layout().keys[0]);
    let set = |gui: &mut Gui| {
        let app = gui.harness.state_mut();
        app.set_key(other.clone(), Machine::Keyboard, bit, key);
        gui.run();
    };
    set(&mut gui);
    let presses = |keymaps: &SystemKeymaps| keymaps.device_keys(Machine::Keyboard).get(bit);
    assert_eq!(presses(gui.app().shown_keymaps()), key);
    assert_eq!(*gui.app().session.system_name(), in_use);
    assert!(!gui.app().session.keymaps().is_changed(Machine::Keyboard));

    // A change made for a system does not go to the one that shows by then.
    gui.harness.state_mut().show_keymaps_of(&in_use);
    set(&mut gui);
    assert!(!gui.app().session.keymaps().is_changed(Machine::Keyboard));
    gui.harness.state_mut().set(Setting::System(other.clone()));
    gui.run();
    assert_eq!(presses(gui.app().session.keymaps()), key);
}

#[test]
fn the_keymap_tells_the_keys_of_the_last_stroke() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let bits = 1 << Machine::PloverHid.key_bit("X5").unwrap();
    for held in [bits, 0] {
        let engine = &mut gui.worker.engine;
        let command = engine.update_keys(Bitmask(held), std::time::Duration::ZERO);
        for event in command.into_iter().flat_map(|c| gui.worker.command(c)) {
            gui.events.send(event).unwrap();
        }
    }
    gui.run();
    assert_eq!(gui.app().last_keys, Some((Machine::PloverHid, bits)));
}

#[test]
fn dictionaries_change_by_their_buttons() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    let named = |names: &[(&str, bool)]| {
        let names = names.iter().map(|&(n, on)| (n.to_owned(), on));
        names.collect::<Vec<_>>()
    };
    gui.harness
        .get_by_role_and_label(Role::CheckBox, "user.json")
        .click();
    gui.run();
    assert_eq!(
        gui.dictionaries(),
        named(&[("user.json", false), ("main.json", true)])
    );
    row(&gui, "user.json").focus();
    gui.run();
    gui.harness
        .key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    gui.run();
    assert_eq!(
        gui.dictionaries(),
        named(&[("main.json", true), ("user.json", false)])
    );
    gui.click("Remove user.json");
    assert_eq!(gui.dictionaries(), named(&[("main.json", true)]));

    assert!(gui.harness.state_mut().add_dictionary("builtin:numbers"));
    gui.run();
    let expected = named(&[("builtin:numbers", true), ("main.json", true)]);
    assert_eq!(gui.dictionaries(), expected);
    assert_eq!(gui.worker.engine.dictionaries().stack.len(), 2);
    assert_eq!(Gui::new(dir.path()).dictionaries(), expected);

    assert!(!gui.harness.state_mut().add_dictionary("none.json"));
    gui.run();
    assert!(matches!(
        gui.app().messages.back(),
        Some((_, Entry::Error(_)))
    ));
}

#[test]
fn an_entry_starts_from_the_last_stroke_and_translates_once_added() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.stroke("PWAT");
    gui.stroke("TRA");
    let Some(Window::AddTranslation { outline, .. }) = &gui.app().window else {
        panic!("{:?}", gui.app().window);
    };
    assert_eq!(outline, "PWAT");
    assert!(gui.shows("PWAT is not mapped in any dictionary"));
    // The outline is filled in, so that the text has the focus.
    assert_eq!(typed(&mut gui.worker.engine, "KAT"), "\"cat\"");
    gui.type_text("bat");
    // The engine writes strokes as outlines while the outline field has the focus.
    gui.press(Key::Tab);
    assert_eq!(typed(&mut gui.worker.engine, "KAT"), "\"KAT\"");
    gui.press(Key::Enter);
    assert_eq!(gui.app().window, None);
    assert_eq!(typed(&mut gui.worker.engine, "PWAT"), "\" bat\"");
    let user = fs::read_to_string(dir.path().join("user.json")).unwrap();
    assert!(user.contains("PWAT"), "{user}");
}

#[test]
fn going_back_a_field_keeps_the_focus_of_the_engine() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    gui.click("Add translation…");
    gui.press(Key::Tab);
    gui.harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    gui.run();
    assert_eq!(typed(&mut gui.worker.engine, "KAT"), "\"cat\"");
}

/// Returns the outlines and the texts that the lookup lists.
fn found(gui: &Gui) -> Vec<String> {
    let found = gui.app().found_entries.0.iter();
    found.map(|e| format!("{} {}", e.outline, e.text)).collect()
}

#[test]
fn a_lookup_finds_outlines_and_gives_the_focus_back() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.stroke("KAT");
    gui.stroke("HRUP");
    gui.type_text("dog");
    assert_eq!(gui.app().lookup.text, "dog");
    assert_eq!(found(&gui), ["TKOG dog"]);
    assert_eq!(typed(&mut gui.worker.engine, "TKOG"), "\"dog\"");
    gui.press(Key::Escape);
    assert_eq!(typed(&mut gui.worker.engine, "TKOG"), "\" dog\"");
    // Another lookup starts anew, even from the settings of a narrow window.
    gui.harness.set_size(vec2(500.0, 1100.0));
    gui.harness.state_mut().show_settings = true;
    gui.run();
    gui.stroke("HRUP");
    assert!(!gui.app().show_settings);
    assert!(gui.app().lookup.is_blank());
    assert!(found(&gui).is_empty());
    gui.type_text("cat");
    assert_eq!(found(&gui)[0], "KAT cat");
    gui.type_text("zebra");
    assert!(gui.shows("0 entries"));
}

#[test]
fn a_lookup_finds_the_text_of_an_outline() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.stroke("HRUP");
    gui.harness
        .get_by_role_and_label(Role::TextInput, "Outline starts with")
        .focus();
    gui.run();
    assert_eq!(typed(&mut gui.worker.engine, "TKOG"), "\"TKOG\"");
    gui.type_text("TKOG");
    assert_eq!(gui.app().lookup.outline, "TKOG");
    assert_eq!(found(&gui), ["TKOG dog"]);
    gui.type_text("/TKOG");
    assert!(gui.shows("0 entries"));
}

#[test]
fn the_output_switch_follows_the_engine() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Steno");
    assert!(!gui.worker.engine.output_enabled());
    gui.events.send(Event::OutputEnabled(false)).unwrap();
    gui.run();
    gui.click("Steno");
    assert!(gui.worker.engine.output_enabled());
}

/// Checks that the shortcut turns steno off and on again on every system.
#[proptest(cases = 6)]
fn a_shortcut_turns_steno_on_and_off(#[strategy(system())] os: OperatingSystem) {
    let dir = directory();
    let mut gui = Gui::on(os, dir.path());
    for on in [false, true] {
        gui.harness.key_press_modifiers(Modifiers::COMMAND, Key::E);
        gui.run();
        prop_assert_eq!(gui.worker.engine.output_enabled(), on);
        gui.events.send(Event::OutputEnabled(on)).unwrap();
        gui.run();
    }
}

#[test]
fn steno_stays_disabled_in_the_next_run() {
    let dir = directory();
    let path = dir.path().join("state.toml");
    let start = || {
        let mut gui = Gui::new(dir.path());
        gui.harness.state_mut().restore(AppState::load(&path));
        gui.run();
        gui
    };
    let mut gui = start();
    assert!(gui.worker.engine.output_enabled());
    // The engine thread reports each change, however it was made.
    gui.events.send(Event::OutputEnabled(false)).unwrap();
    gui.run();
    assert!(!start().worker.engine.output_enabled());
}

/// Checks that strokes show the same whether steno is enabled or not.
#[proptest(cases = 24)]
fn strokes_show_while_steno_is_disabled(
    #[strategy(prop::collection::vec(prop::sample::select(vec!["KAT", "TKOG", "*"]), 1..8))]
    strokes: Vec<&'static str>,
) {
    let dir = directory();
    let mut guis = [true, false].map(|enabled| {
        let mut gui = Gui::new(dir.path());
        gui.worker.engine.set_output(enabled);
        gui.events.send(Event::OutputEnabled(enabled)).unwrap();
        gui.run();
        gui
    });
    for steno in strokes {
        let [enabled, disabled] = guis.each_mut().map(|gui| {
            gui.stroke(steno);
            let app = gui.app();
            (
                app.strokes,
                app.chords.clone(),
                app.paper.clone(),
                app.last_stroke.clone(),
                app.suggestions.clone(),
            )
        });
        prop_assert_eq!(enabled, disabled);
    }
    prop_assert!(!guis[1].app().chords.is_empty());
}

#[test]
fn the_appearance_follows_the_system_until_one_is_picked() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    for system in [Theme::Light, Theme::Dark, Theme::Light] {
        gui.harness.input_mut().system_theme = Some(system);
        gui.run();
        assert_eq!(gui.harness.ctx.theme(), system);
    }
    gui.open_page(SettingsPage::Application);
    gui.click("Dark");
    assert_eq!(gui.harness.ctx.theme(), Theme::Dark);
    gui.click("System (default)");
    assert_eq!(gui.harness.ctx.theme(), Theme::Light);
}

#[test]
fn settings_change_by_their_controls_and_stay_changed() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    gui.click("Output");
    gui.click("After words");
    gui.click("Capitalize the first word");
    assert_eq!(typed(&mut gui.worker.engine, "KAT"), "\"Cat \"");

    gui.harness
        .get_by_role_and_label(Role::SpinButton, "Strokes to undo")
        .click();
    gui.run();
    gui.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    gui.type_text("42");
    gui.press(Key::Enter);
    assert!(
        gui.app()
            .session
            .settings()
            .contains(&Setting::UndoLevels(42.try_into().unwrap()))
    );
    let restarted = Gui::new(dir.path());
    assert_eq!(
        restarted.app().session.settings(),
        gui.app().session.settings()
    );
}

#[test]
fn profiles_switch_and_can_become_the_default() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    gui.click("quiet");
    assert_eq!(gui.dictionaries(), [("user.json".to_owned(), true)]);
    assert_eq!(gui.worker.engine.dictionaries().stack.len(), 1);
    assert_eq!(Gui::new(dir.path()).app().session.profile_name(), "default");
    gui.click("Make default");
    assert_eq!(Gui::new(dir.path()).app().session.profile_name(), "quiet");
}

#[test]
fn suggestions_stay_until_the_text_has_others() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let suggested = |gui: &Gui| {
        let suggestions = gui.app().suggestions.iter();
        suggestions.map(|s| s.text.clone()).collect::<Vec<_>>()
    };
    gui.stroke("KAT");
    assert_eq!(suggested(&gui), ["cat"]);
    // Nothing is left to suggest for.
    gui.stroke("*");
    assert_eq!(suggested(&gui), ["cat"]);
    gui.stroke("HRUP");
    gui.stroke("TKOG");
    assert_eq!(suggested(&gui), ["cat"]);
    gui.press(Key::Escape);
    gui.stroke("TKOG");
    assert_eq!(suggested(&gui), ["dog"]);
}

#[test]
fn dictionary_changes_reach_the_engine_and_the_log() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness
        .state_mut()
        .change_dictionaries(DictionaryAction::Remove(1));
    gui.run();
    assert_eq!(gui.worker.engine.dictionaries().stack.len(), 1);
    let removed = Entry::Message("removed main.json".to_owned());
    assert_eq!(gui.app().messages.back().map(|m| &m.1), Some(&removed));
}

#[test]
fn edited_files_are_read_again_by_strokes() {
    let dir = directory();
    let user = r#"{
        "TK-S": "{PLOVER:reload_dictionaries}", "KR-G": "{PLOVER:reload_config}"
    }"#;
    fs::write(dir.path().join("user.json"), user).unwrap();
    let mut gui = Gui::new(dir.path());
    let main = r#"{"KAT": "kitty"}"#;
    fs::write(dir.path().join("main.json"), main).unwrap();
    gui.stroke("TK-S");
    assert_eq!(typed(&mut gui.worker.engine, "KAT"), "\" kitty\"");

    let config = "[profiles.default]\ndictionaries = [\"user.json\"]\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    gui.stroke("KR-G");
    assert_eq!(gui.dictionaries(), [("user.json".to_owned(), true)]);
    assert_eq!(typed(&mut gui.worker.engine, "KAT"), "\" KAT\"");
}

#[test]
fn another_directory_replaces_the_profile_or_leaves_it() {
    let (dir, other) = (directory(), directory());
    let config = "[profiles.default]\ndictionaries = []\n";
    fs::write(other.path().join("config.toml"), config).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.stroke("KAT");
    gui.open_page(SettingsPage::Application);
    assert!(gui.shows(&dir.path().display().to_string()));
    for path in [other.path(), Path::new("/no/such/folder")] {
        gui.harness.state_mut().config_dir = path.display().to_string();
        gui.run();
        gui.click("Load");
        assert!(gui.shows(&other.path().display().to_string()));
        assert_eq!(gui.app().session.config().dir(), other.path());
        assert_eq!(gui.app().paper, "");
        assert_eq!(gui.app().suggestions, []);
        assert!(gui.worker.engine.dictionaries().stack.is_empty());
    }
    // The path that failed stays in the field, so that the user can correct it.
    assert_eq!(gui.app().config_dir, "/no/such/folder");
    assert!(matches!(
        gui.app().messages.back(),
        Some((_, Entry::Error(_)))
    ));
}

#[test]
fn a_picked_configuration_folder_is_used_at_once() {
    let dir = directory();
    let other = dir.path().join("other");
    fs::create_dir(&other).unwrap();
    let config = "[profiles.default]\ndictionaries = []\n";
    fs::write(other.join("config.toml"), config).unwrap();
    write_systems(&other);
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    gui.click("Choose…");
    assert_eq!(gui.app().session.config().dir(), dir.path());
    gui.harness.state_mut().pick_folder = |dir| Some(dir.join("other"));
    gui.click("Choose…");
    assert_eq!(gui.app().session.config().dir(), other);
    assert_eq!(gui.app().config_dir, "");
}

/// Checks that the button to choose a folder is at the right end of the field of its path.
#[proptest(cases = 16)]
fn a_folder_is_chosen_at_the_end_of_its_field(#[strategy(420.0..1400.0f32)] width: f32) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    gui.harness.set_size(vec2(width, 2400.0));
    gui.run();
    let button = |label| {
        gui.harness
            .get_by_role_and_label(Role::Button, label)
            .rect()
    };
    let (load, choose) = (button("Load"), button("Choose…"));
    let fields = gui.harness.get_all_by_role(Role::TextInput);
    let mut fields = fields.map(|f| f.rect());
    let field = fields.find(|r| r.y_range().contains(choose.center().y));
    let field = field.unwrap();
    prop_assert!(load.left() >= field.right());
    prop_assert!(field.width() > 100.0, "{field}");
    let gap = load.left() - field.right();
    prop_assert!((0.0..=12.0).contains(&gap), "{gap}");
    prop_assert!(load.right() <= choose.left() && choose.right() <= width);
}

/// Returns the right edge of what a card of the settings holds in a window of a width.
fn settings_right(width: f32) -> f32 {
    width - 28.0
}

/// Checks that the systems to pick from stay within the card, each in a row as high as a button.
#[proptest(cases = 12)]
fn each_system_has_a_row_in_the_settings(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(prop::collection::btree_set("[a-z]{1,20}", 0..8))] names: BTreeSet<String>,
) {
    let dir = directory();
    let from = dir.path().join("systems/english/system.toml");
    let toml = fs::read_to_string(from).unwrap();
    for name in &names {
        fs::write(dir.path().join(format!("systems/z{name}.toml")), &toml).unwrap();
    }
    let mut gui = Gui::new(dir.path());
    gui.open_settings();
    gui.harness.set_size(vec2(width, 2400.0));
    gui.run();
    let rect = |label: &str| gui.harness.get_by_label(label).rect();
    // The first one is the name of the section.
    let mut headings = gui.harness.get_all_by_label("System").map(|h| h.rect());
    let (label, first) = (headings.next_back().unwrap(), rect("affixes"));
    prop_assert!(label.bottom() <= first.top());
    let right = settings_right(width);
    let mut last = first;
    for name in &names {
        let button = rect(&format!("z{name}"));
        prop_assert!(button.left() == first.left() && button.right() <= right + 0.5);
        prop_assert!(button.top() >= last.bottom() && button.height() >= 27.5);
        last = button;
    }
    prop_assert!(rect("Chord mode").top() >= last.bottom());
}

/// Checks that the settings hang from their button at any width.
#[proptest(cases = 24)]
fn the_settings_hang_from_their_button(#[strategy(420.0..2400.0f32)] width: f32) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    gui.harness.set_size(vec2(width, 2400.0));
    gui.run();
    let left = gui.harness.get_by_label("Appearance").rect().left();
    let right = gui.harness.get_by_label("Choose…").rect().right();
    let button = gui.harness.get_by_label("Settings").rect();
    prop_assert!(
        (right + 14.0 - button.right()).abs() < 2.0,
        "{right} {button}"
    );
    prop_assert!(left < button.left());
}

/// Checks that the folder of the dictionaries of the user opens from their list at any width, which
/// creates it if it is missing.
#[proptest(cases = 8)]
fn the_folder_of_the_dictionaries_opens_from_their_list(
    #[strategy(420.0..1400.0f32)] width: f32,
    exists: bool,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    gui.harness.set_size(vec2(width, 900.0));
    gui.run();
    let open = gui.harness.get_by_label("Open dictionary folder").rect();
    prop_assert!(
        open.left() >= 14.0 && open.right() <= width - 14.0,
        "{open}"
    );
    let folder = dir.path().join("dict");
    if exists {
        fs::create_dir(&folder).unwrap();
    }
    gui.harness.state_mut().show_folder = |dir| fs::write(dir.join("shown"), "");
    gui.click("Open dictionary folder");
    prop_assert!(folder.join("shown").exists());
}

/// Checks that the buttons below the dictionaries are apart in every language at any width.
#[proptest(cases = 24)]
fn the_controls_below_the_dictionaries_are_apart(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(0..Language::ALL.len())] language: usize,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    let language = AppSetting::Language(Language::ALL[language]);
    gui.harness.state_mut().set_app(language);
    gui.harness.set_size(vec2(width, 900.0));
    gui.run();
    let labels = [
        crate::i18n::fl!("translation-add"),
        crate::i18n::fl!("edit-undo"),
        crate::i18n::fl!("edit-redo"),
        crate::i18n::fl!("dictionaries-folder"),
    ];
    let rects = labels.map(|label| gui.harness.get_by_label(&label).rect());
    for (i, rect) in rects.iter().enumerate() {
        prop_assert!(rect.left() >= 14.0 && rect.right() <= width - 14.0);
        for other in &rects[..i] {
            prop_assert!(!rect.intersects(*other), "{rects:?}");
        }
    }
}

/// Checks that the list of the devices stays in the window, however long their names are.
#[proptest(cases = 24)]
fn the_list_of_the_devices_stays_in_the_window(
    #[strategy(420.0..1000.0f32)] width: f32,
    #[strategy("[a-z]{1,120}")] name: String,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, 900.0));
    let port = DeviceInfo {
        name,
        ..DeviceInfo::serial_port(Machine::GeminiPr, "/dev/ttyACM0")
    };
    let devices = vec![status(port, DeviceState::Silent)];
    gui.events.send(Event::Devices(devices)).unwrap();
    gui.harness
        .state_mut()
        .set(Setting::Machine(Machine::GeminiPr, true));
    gui.run();
    gui.click("Plover HID, Gemini PR");
    let list = gui.harness.ctx.memory(|m| {
        let mut layers = m.areas().visible_layer_ids().into_iter();
        let list = layers.find(|layer| layer.order == eframe::egui::Order::Foreground);
        m.area_rect(list.unwrap().id).unwrap()
    });
    // egui rounds where the list is to its own steps, and then to a pixel.
    let rounding = 0.5 + eframe::egui::emath::GUI_ROUNDING;
    prop_assert!(
        list.left() >= 0.0 && list.right() <= width + rounding,
        "{list}"
    );
    let note = gui.harness.get_by_label("No strokes yet").rect();
    prop_assert!(list.contains_rect(note), "{note} {list}");
}

#[test]
fn a_list_with_its_name_opens_from_its_whole_row() {
    let dir = directory();
    let opens = |gui: &mut Gui, name: &str| {
        let row = gui.harness.get_by_role_and_label(Role::ComboBox, name);
        let row = row.rect();
        for x in [row.left() + 5.0, row.right() - 5.0] {
            gui.click_at(pos2(x, row.center().y));
            assert!(eframe::egui::Popup::is_any_open(&gui.harness.ctx), "{name}");
            gui.click_at(pos2(x, row.center().y));
            assert!(!eframe::egui::Popup::is_any_open(&gui.harness.ctx));
        }
        row
    };
    if qlover::output::layout::is_used() {
        let mut gui = Gui::new(dir.path());
        gui.open_settings();
        gui.click("Output");
        let layout = opens(&mut gui, "Keyboard layout");
        assert!(layout.width() > 400.0, "{layout}");
    }
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().ask_add_translation();
    gui.run();
    let target = opens(&mut gui, "Add to");
    assert!(target.width() > 300.0, "{target}");
}

#[test]
fn the_configuration_folder_in_use_opens() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    // It leaves a file in the folder that it is asked to show.
    gui.harness.state_mut().show_folder = |dir| fs::write(dir.join("shown"), "");
    let open = |gui: &mut Gui| {
        let button = gui.harness.get_all_by_label("Open folder").next();
        button.unwrap().click();
        gui.run();
    };
    open(&mut gui);
    assert!(dir.path().join("shown").exists());
    assert_eq!(gui.app().unread_errors, 0);
    gui.harness.state_mut().show_folder = |_| Err(io::Error::other("no file manager"));
    open(&mut gui);
    assert!(gui.app().unread_errors > 0);
}

#[test]
fn the_name_of_a_cloned_plugin_links_to_its_page() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("plugin.toml"), "").unwrap();
    let links = || {
        let plugin = Plugin::read("mine".to_owned(), dir.path().to_owned()).unwrap();
        let plugins = [Arc::new(plugin)];
        let harness = Harness::new_ui(|ui| {
            let basics = ["affixes, english, other".to_owned()];
            view::plugins::draw_plugins(
                ui,
                &PluginList {
                    plugins: &plugins,
                    errors: &[],
                    dirs: &[],
                    basics: &basics,
                    installing: false,
                    changing: None,
                    installed: None,
                    failure: None,
                },
            );
        });
        harness.query_all_by_role(Role::Link).count()
    };
    assert_eq!(links(), 0);
    fs::create_dir(dir.path().join(".git")).unwrap();
    let config = "[remote \"origin\"]\n\turl = git@example.com:me/mine.git\n";
    fs::write(dir.path().join(".git/config"), config).unwrap();
    assert_eq!(links(), 1);
}

#[test]
fn the_plugins_show_with_their_systems() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../qlover/testdata/plugins/test");
    let plugin = Arc::new(Plugin::read("test".to_owned(), dir).unwrap());
    for plugins in [vec![], vec![plugin]] {
        let harness = Harness::new_ui(|ui| {
            let basics = ["affixes, english, other".to_owned()];
            view::plugins::draw_plugins(
                ui,
                &PluginList {
                    plugins: &plugins,
                    errors: &[],
                    dirs: &[],
                    basics: &basics,
                    installing: false,
                    changing: None,
                    installed: None,
                    failure: None,
                },
            );
        });
        let shows = |label: &str| harness.query_by_label(label).is_some();
        assert_eq!(shows("No plugins"), plugins.is_empty());
        assert_eq!(shows("test"), !plugins.is_empty());
        assert_eq!(shows("affixes, english, other"), !plugins.is_empty());
    }
}

/// Checks that the folders show in their order, but those of the program only if they exist, and
/// that each opens if it exists or is that of the user.
#[proptest(cases = 24)]
fn the_plugin_folders_show_and_open(
    #[strategy(prop::collection::vec((0..3usize, any::<bool>()), 0..5))] dirs: Vec<(usize, bool)>,
) {
    let root = directory();
    let origins = [
        PluginsDir::Variable,
        PluginsDir::User,
        PluginsDir::Program as fn(_) -> _,
    ];
    let mut shown = Vec::new();
    let dirs = dirs.into_iter().enumerate().map(|(i, (origin, exists))| {
        let path = root.path().join(i.to_string());
        if exists {
            fs::create_dir(&path).unwrap();
        }
        if exists || origin != 2 {
            shown.push((path.clone(), exists || origin == 1));
        }
        origins[origin](path)
    });
    let dirs = dirs.collect::<Vec<_>>();
    let draw = |ui: &mut eframe::egui::Ui, opened: &mut Vec<PathBuf>| {
        if let Some(PluginsAction::Open(dir)) = view::plugins::draw_plugin_folders(ui, &dirs) {
            opened.push(dir.path().to_owned());
        }
    };
    let mut harness = Harness::new_ui_state(draw, Vec::new());
    harness.set_size(vec2(800.0, 800.0));
    harness.run();
    let paths = dirs.iter().map(|dir| dir.path().to_str().unwrap());
    let paths = paths.filter(|path| harness.query_by_label(path).is_some());
    prop_assert!(paths.eq(shown.iter().map(|(path, _)| path.to_str().unwrap())));
    let buttons = harness.query_all_by_label("Open folder").map(|b| b.rect());
    let buttons = buttons.collect::<Vec<_>>();
    prop_assert_eq!(buttons.len(), shown.len());
    for (button, (path, _)) in buttons.iter().zip(&shown) {
        let path = harness.get_by_label(path.to_str().unwrap()).rect();
        prop_assert!((path.center().y - button.center().y).abs() < 1.5);
        prop_assert_eq!(button.right(), buttons[0].right());
    }
    for pair in buttons.windows(2) {
        prop_assert!(pair[1].top() - pair[0].bottom() <= 8.5);
    }
    for i in 0..shown.len() {
        harness
            .get_all_by_label("Open folder")
            .nth(i)
            .unwrap()
            .click();
        harness.run();
    }
    let openable = shown.iter().filter(|(_, opens)| *opens);
    prop_assert!(harness.state().iter().eq(openable.map(|(path, _)| path)));
}

#[test]
fn the_plugins_reload_with_the_system_in_use() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_plugins();
    let system = dir.path().join("systems/english/system.toml");
    let toml = fs::read_to_string(&system).unwrap();
    fs::write(&system, "not a system").unwrap();
    gui.click("Reload");
    assert_eq!(gui.app().unread_errors, 1);
    fs::write(&system, toml).unwrap();
    gui.click("Reload");
    assert_eq!(gui.app().unread_errors, 1);
    let last = gui.app().messages.back().map(|m| m.1.clone());
    assert_eq!(last, Some(Entry::Message("plugins loaded".to_owned())));
}

/// Checks that a plugin installs by the button and by enter while the window goes on, and that a
/// failure keeps the URL.
#[test]
fn a_plugin_installs_from_its_url() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().install_plugin = |command, url, _, print| {
        assert_eq!(command, "install");
        std::thread::sleep(std::time::Duration::from_millis(200));
        match url {
            "https://example.com/good" => {
                print("fetching words".to_owned());
                Ok(())
            }
            _ => Err(io::Error::other(format!("nothing at {url}")).into()),
        }
    };
    gui.open_plugins();
    let finish = |gui: &mut Gui| {
        // A click or a key takes a few frames.
        for _ in 0..10 {
            if gui.app().is_installing() {
                break;
            }
            gui.harness.step();
        }
        assert!(gui.app().is_installing());
        assert!(gui.app().loading().is_none());
        gui.wait_for_plugin();
    };
    gui.click("Install");
    assert!(!gui.app().is_installing());

    gui.harness.state_mut().plugin_url = " bad ".to_owned();
    gui.run();
    gui.harness.get_by_label("Install").click();
    gui.harness.step();
    finish(&mut gui);
    let last = |gui: &Gui| gui.app().messages.back().map(|m| m.1.clone());
    let error = "plugin not installed: nothing at bad".to_owned();
    assert_eq!(last(&gui), Some(Entry::Error(error)));
    assert_eq!(gui.app().plugin_url, " bad ");

    gui.harness.state_mut().plugin_url.clear();
    gui.run();
    let install = gui.harness.get_by_label("Install").rect();
    let at = install.left_center() - vec2(60.0, 0.0);
    gui.harness.hover_at(at);
    gui.harness.drag_at(at);
    gui.harness.drop_at(at);
    gui.run();
    gui.type_text("https://example.com/good");
    gui.harness.key_press(Key::Enter);
    gui.harness.step();
    finish(&mut gui);
    let messages = gui.app().messages.iter().rev().map(|m| m.1.clone());
    let expected = [
        "plugins loaded",
        "fetching words",
        "qlover plugin install https://example.com/good",
    ];
    let expected = expected.map(|line| Entry::Message(line.to_owned()));
    assert_eq!(messages.take(3).collect::<Vec<_>>(), expected);
    assert_eq!(gui.app().plugin_url, "");
    assert_eq!(gui.app().unread_errors, 1);
}

/// Checks that a plugin that is there already is replaced only once the user confirms.
#[test]
fn an_installed_plugin_is_replaced_once_confirmed() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let app = gui.harness.state_mut();
    app.taken_dir = |_| Some(PathBuf::from("plugins/mine"));
    app.install_plugin = |command, url, _, _| {
        assert_eq!((command, url), ("reinstall", "https://example.com/mine"));
        Ok(())
    };
    app.plugin_url = "https://example.com/mine".to_owned();
    gui.open_plugins();
    for replace in [false, true] {
        gui.click("Install");
        assert!(gui.shows("Replace mine?"));
        assert!(!gui.app().is_installing());
        gui.harness
            .get_by_label(if replace { "Replace" } else { "Cancel" })
            .click();
        gui.harness.run_steps(3);
        gui.wait_for_plugin();
        assert!(!gui.shows("Replace mine?"));
        assert_eq!(gui.app().plugin_url.is_empty(), replace);
        assert_eq!(gui.shows("Installed mine"), replace);
    }
    assert_eq!(gui.app().unread_errors, 0);
}

/// Checks that only plugins in the folder of the user can be uninstalled, valid or not, and that of
/// them only git checkouts update. The buttons do nothing while others are installed.
#[proptest(cases = 24)]
fn the_plugins_of_the_user_update_and_uninstall(
    is_of_user: bool,
    is_checkout: bool,
    is_valid: bool,
    installing: bool,
) {
    let root = directory();
    let folder = root.path().join("plugins/mine");
    fs::create_dir_all(&folder).unwrap();
    let toml = if is_valid { "" } else { "format = 0\n" };
    fs::write(folder.join("plugin.toml"), toml).unwrap();
    if is_checkout {
        fs::create_dir(folder.join(".git")).unwrap();
    }
    let (plugins, errors) = match Plugin::read("mine".to_owned(), folder) {
        Ok(plugin) => (vec![Arc::new(plugin)], vec![]),
        Err(e) => (vec![], vec![Arc::new(e)]),
    };
    prop_assert_eq!(errors.is_empty(), is_valid);
    let plugins_dir = root.path().join("plugins");
    let dirs = [if is_of_user {
        PluginsDir::User(plugins_dir)
    } else {
        PluginsDir::Variable(plugins_dir)
    }];
    let draw =
        |ui: &mut eframe::egui::Ui, asked: &mut Vec<String>| match view::plugins::draw_plugins(
            ui,
            &PluginList {
                plugins: &plugins,
                errors: &errors,
                dirs: &dirs,
                basics: &[],
                installing,
                changing: None,
                installed: None,
                failure: None,
            },
        ) {
            Some(PluginsAction::Update(Some(dir))) => {
                asked.push(format!("update {}", dir.file_name().unwrap().display()));
            }
            Some(PluginsAction::Update(None)) => asked.push("update".to_owned()),
            Some(PluginsAction::Reinstall(dir)) => {
                asked.push(format!("reinstall {}", dir.file_name().unwrap().display()));
            }
            Some(PluginsAction::Uninstall(dir)) => {
                asked.push(format!("uninstall {}", dir.file_name().unwrap().display()));
            }
            _ => {}
        };
    let mut harness = Harness::new_ui_state(draw, Vec::new());
    harness.set_size(vec2(800.0, 800.0));
    harness.run();
    prop_assert!(harness.query_by_label("mine").is_some());
    let mut expected = Vec::new();
    for (label, shows, asks) in [
        ("Update", is_of_user && is_checkout, "update mine"),
        ("Reinstall…", is_of_user && is_checkout, "reinstall mine"),
        ("Uninstall mine", is_of_user, "uninstall mine"),
        ("Update all", true, "update"),
    ] {
        prop_assert_eq!(harness.query_by_label(label).is_some(), shows);
        if shows {
            harness.get_by_label(label).click();
            harness.run();
        }
        if shows && is_of_user && !installing {
            expected.push(asks.to_owned());
        }
    }
    prop_assert_eq!(harness.state(), &expected);
}

/// Checks that the optional sources of a plugin show with a checkbox, in a list to open anywhere in
/// its row if they are many, that each asks to fetch or remove its source anywhere in its row, and
/// that only those of the user do.
#[proptest(cases = 24)]
fn optional_sources_are_fetched_and_removed(
    #[strategy(prop::collection::vec(any::<bool>(), 1..12))] fetched: Vec<bool>,
    #[strategy(0..#fetched.len())] clicked: usize,
    #[strategy(0.0..1.0f32)] across: f32,
    is_of_user: bool,
    installing: bool,
) {
    let root = directory();
    let folder = root.path().join("plugins/mine");
    let mut toml = "".to_owned();
    for (i, fetched) in fetched.iter().enumerate() {
        let rev = "0".repeat(40);
        toml += &format!(
            "[sources.s{i}]\ngit = \"url\"\nrev = {rev:?}\noptional = true\n\
             description = \"about {i}\"\n"
        );
        if *fetched {
            fs::create_dir_all(folder.join(format!("sources/s{i}"))).unwrap();
        }
    }
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("plugin.toml"), toml).unwrap();
    let plugins = [Arc::new(Plugin::read("mine".to_owned(), folder).unwrap())];
    let plugins_dir = root.path().join("plugins");
    let dirs = [if is_of_user {
        PluginsDir::User(plugins_dir)
    } else {
        PluginsDir::Variable(plugins_dir)
    }];
    let draw = |ui: &mut eframe::egui::Ui, asked: &mut Vec<(String, bool)>| {
        let list = PluginList {
            plugins: &plugins,
            errors: &[],
            dirs: &dirs,
            basics: &[],
            installing,
            changing: None,
            installed: None,
            failure: None,
        };
        if let Some(PluginsAction::SetSource {
            source, fetched, ..
        }) = view::plugins::draw_plugins(ui, &list)
        {
            asked.push((source.to_owned(), fetched));
        }
    };
    let mut harness = Harness::new_ui_state(draw, Vec::new());
    harness.set_size(vec2(800.0, 800.0));
    harness.run();
    let name = format!("s{clicked}");
    prop_assert_eq!(harness.query_by_label(&name).is_some(), fetched.len() <= 8);
    if fetched.len() > 8 {
        let there = fetched.iter().filter(|&&f| f).count();
        let title = format!("{} optional, {there} downloaded", fetched.len());
        let row = harness.get_by_label(&title).rect();
        let end = pos2(780.0, row.center().y);
        harness.hover_at(end);
        harness.run();
        harness.drag_at(end);
        harness.drop_at(end);
        harness.run();
    }
    let description = format!("about {clicked}");
    prop_assert!(harness.query_by_label(&description).is_some());
    let check = harness.get_by_label(&name).rect();
    let at = pos2(
        check.left() + across * (780.0 - check.left()),
        check.center().y,
    );
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    let expected = (is_of_user && !installing).then(|| (name, !fetched[clicked]));
    prop_assert_eq!(harness.state(), &Vec::from_iter(expected));
}

/// Checks that an optional source is fetched and removed by the folder of its plugin, and that the
/// window tells only of a failure.
#[test]
fn an_optional_source_tells_how_its_download_ends() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().install_plugin = |command, plugin, source, _| {
        assert_eq!((plugin, source), ("plugins/mine", Some("words")));
        match command {
            "fetch" => Ok(()),
            _ => Err(io::Error::other(format!("no {command}")).into()),
        }
    };
    gui.open_plugins();
    let plugin = Path::new("plugins/mine");
    for fetched in [true, false] {
        let app = gui.harness.state_mut();
        app.set_source(plugin, "words".to_owned(), fetched);
        let changing = SourceChange {
            plugin: plugin.to_owned(),
            name: "words".to_owned(),
            fetched,
        };
        assert_eq!(gui.app().changing_source(), Some(&changing));
        gui.wait_for_plugin();
        assert_eq!(gui.app().changing_source(), None);
        assert_eq!(gui.app().installed, None);
        assert_eq!(gui.shows("words not removed: no unfetch"), !fetched);
    }
}

/// Checks that the checkbox of an optional source changes once by a click, and goes back once if
/// that fails.
#[proptest(cases = 12)]
fn the_checkbox_of_an_optional_source_does_not_flicker(fetched: bool, fails: bool) {
    let dir = directory();
    let folder = dir.path().join("plugins/mine");
    let name = if fails { "offline" } else { "words" };
    let files = folder.join("sources").join(name);
    fs::create_dir_all(if fetched { &files } else { &folder }).unwrap();
    let rev = "0".repeat(40);
    let toml = format!("[sources.{name}]\ngit = \"url\"\nrev = {rev:?}\noptional = true\n");
    fs::write(folder.join("plugin.toml"), toml).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().install_plugin = |command, plugin, source, _| {
        let source = source.unwrap();
        if source == "offline" {
            return Err(io::Error::other("offline").into());
        }
        let files = Path::new(plugin).join("sources").join(source);
        if command == "fetch" {
            fs::create_dir_all(files)?;
        } else {
            fs::remove_dir_all(files)?;
        }
        Ok(())
    };
    gui.open_plugins();
    let toggled = |gui: &Gui| {
        let check = gui.harness.get_by_role_and_label(Role::CheckBox, name);
        check.accesskit_node().toggled() == Some(Toggled::True)
    };
    prop_assert_eq!(toggled(&gui), fetched);
    gui.harness
        .get_by_role_and_label(Role::CheckBox, name)
        .click();
    let mut states = vec![fetched];
    while gui.app().is_installing() || states.len() == 1 {
        gui.harness.step();
        states.push(toggled(&gui));
    }
    gui.run();
    states.push(toggled(&gui));
    states.dedup();
    let expected = if fails {
        vec![fetched, !fetched, fetched]
    } else {
        vec![fetched, !fetched]
    };
    prop_assert_eq!(states, expected);
    prop_assert_eq!(&gui.app().installed, &None);
}

/// Checks that how a fetch or a removal ends shows below the sources of its plugin, above the next
/// plugin.
#[proptest(cases = 12)]
fn the_end_of_a_download_shows_below_its_plugin(
    #[strategy(1..12usize)] sources: usize,
    #[strategy(0..2usize)] changed: usize,
    fails: bool,
) {
    let root = directory();
    let plugins_dir = root.path().join("plugins");
    let plugins = ["one", "two"].map(|name| {
        let folder = plugins_dir.join(name);
        let mut toml = "".to_owned();
        for i in 0..sources {
            let rev = "0".repeat(40);
            toml += &format!("[sources.s{i}]\ngit = \"url\"\nrev = {rev:?}\noptional = true\n");
        }
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), toml).unwrap();
        Arc::new(Plugin::read(name.to_owned(), folder).unwrap())
    });
    let plugin = Some(plugins[changed].dir().to_owned());
    let failure = fails.then(|| InstallFailure {
        done: "downloaded",
        plugin: plugin.clone(),
        source: Some("s0".to_owned()),
        error: io::Error::other("offline").into(),
    });
    let installed = (!fails).then(|| Installed {
        name: "s0".to_owned(),
        done: "downloaded",
        plugin,
        from_welcome: false,
        problem: Some("no system".to_owned()),
    });
    let dirs = [PluginsDir::User(plugins_dir)];
    let mut harness = Harness::new_ui(|ui| {
        let list = PluginList {
            plugins: &plugins,
            errors: &[],
            dirs: &dirs,
            basics: &[],
            installing: false,
            changing: None,
            installed: installed.as_ref(),
            failure: failure.as_ref(),
        };
        view::plugins::draw_plugins(ui, &list);
    });
    harness.set_size(vec2(800.0, 1200.0));
    harness.run();
    let notice = if fails {
        "s0 not downloaded: offline"
    } else {
        "s0 downloaded, but the plugins do not load: no system"
    };
    let notice = harness.get_by_label(notice).rect();
    let [one, two] = ["one", "two"].map(|name| harness.get_by_label(name).rect());
    prop_assert!(notice.top() > [one, two][changed].bottom());
    prop_assert_eq!(notice.bottom() < two.top(), changed == 0);
}

/// Checks that updates and reinstallations run by name, tell how they end, and leave the URL that
/// the user is typing.
#[test]
fn installed_plugins_update_and_reinstall_by_name() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let app = gui.harness.state_mut();
    app.install_plugin = |command, name, _, _| match (command, name) {
        ("update", "" | "mine") | ("reinstall", "mine") => Ok(()),
        _ => Err(io::Error::other(format!("no {command} of {name}")).into()),
    };
    app.plugin_url = "https://example.com/mine".to_owned();
    gui.open_plugins();
    let last = |gui: &Gui| gui.app().messages.back().map(|m| m.1.clone());
    let loaded = Some(Entry::Message("plugins loaded".to_owned()));
    for (name, notice) in [
        (None, "Updated all plugins"),
        (Some("mine"), "Updated mine"),
    ] {
        gui.harness
            .state_mut()
            .update_plugins(name.map(str::to_owned));
        assert_eq!(gui.app().plugin_command(), Some("update"));
        gui.wait_for_plugin();
        assert!(gui.shows(notice));
        assert_eq!(last(&gui), loaded);
    }

    let folder = PathBuf::from("plugins/mine");
    gui.harness
        .state_mut()
        .reinstall_plugin("mine".to_owned(), folder);
    gui.run();
    assert!(!gui.app().is_installing());
    gui.harness.get_by_label("Replace").click();
    gui.harness.run_steps(3);
    gui.wait_for_plugin();
    assert!(gui.shows("Installed mine"));
    assert_eq!(gui.app().unread_errors, 0);

    // Some plugins may be updated nonetheless, so they are read again.
    let app = gui.harness.state_mut();
    app.update_plugins(Some("other".to_owned()));
    gui.wait_for_plugin();
    assert!(gui.shows("Not updated: no update of other"));
    assert_eq!(last(&gui), loaded);
    assert_eq!(gui.app().unread_errors, 1);
    assert_eq!(gui.app().plugin_url, "https://example.com/mine");
}

/// Checks that a plugin is uninstalled only once the user confirms, who is told if its system is in
/// use, and that a failure shows.
#[proptest(cases = 12)]
fn a_plugin_is_uninstalled_once_confirmed(is_in_use: bool, confirms: bool, fails: bool) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let app = gui.harness.state_mut();
    app.install_plugin = if fails {
        |_, _, _, _| Err(io::Error::other("busy").into())
    } else {
        |command, name, _, _| {
            assert_eq!((command, name), ("uninstall", "mine"));
            Ok(())
        }
    };
    app.plugin_url = "mine".to_owned();
    let folder = if is_in_use {
        dir.path().join("systems")
    } else {
        PathBuf::from("plugins/mine")
    };
    prop_assert_eq!(app.session.has_system_in(&folder), is_in_use);
    gui.open_plugins();
    gui.harness.state_mut().uninstalled_plugin = Some(folder);
    gui.run();
    prop_assert_eq!(gui.shows("The system in use"), is_in_use);
    prop_assert!(!gui.app().is_installing());
    if is_in_use {
        gui.harness.state_mut().uninstalled_plugin = Some(PathBuf::from("plugins/mine"));
        gui.run();
    }
    gui.click(if confirms { "Uninstall" } else { "Cancel" });
    gui.wait_for_plugin();
    prop_assert!(!gui.shows("Uninstall mine?"));
    prop_assert_eq!(gui.shows("Uninstalled mine"), confirms && !fails);
    prop_assert_eq!(gui.shows("Not uninstalled: busy"), confirms && fails);
    prop_assert_eq!(&gui.app().plugin_url, "mine");
}

/// Checks that a log that cannot be written is an error, once.
#[test]
fn strokes_that_cannot_be_logged_are_an_error() {
    let dir = directory();
    let config = "[profiles.default]\nlog_strokes = true\ndictionaries = [\"main.json\"]\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    let mut gui = Gui::new(dir.path());
    fs::create_dir(gui.app().session.log_path()).unwrap();
    gui.stroke("KAT");
    gui.stroke("KAT");
    assert_eq!(gui.app().unread_errors, 1);
}

/// Checks that each system has its way to get git, which shows until an installation finds it.
#[test]
fn an_installation_without_git_tells_how_to_get_it() {
    let systems = [
        (OperatingSystem::Mac, "xcode-select --install"),
        (
            OperatingSystem::Windows,
            "https://git-scm.com/downloads/win",
        ),
        (
            OperatingSystem::Nix,
            "Install the package git of your system, then try again.",
        ),
    ];
    for (os, advice) in systems {
        let dir = directory();
        let mut gui = Gui::on(os, dir.path());
        gui.open_plugins();
        for has_git in [false, true] {
            gui.harness.state_mut().install_plugin = if has_git {
                |_, _, _, _| Err(io::Error::other("offline").into())
            } else {
                |_, _, _, _| Err(CommandError::NoGit)
            };
            gui.harness.state_mut().plugin_url = "url".to_owned();
            gui.run();
            gui.click("Install");
            gui.wait_for_plugin();
            assert_eq!(gui.shows(advice), !has_git, "{os:?}");
            assert_eq!(gui.shows("Not installed: offline"), has_git);
        }
        assert_eq!(gui.app().unread_errors, 2);
    }
}

/// Checks that a dismissed welcome stays away in later runs, which tell of the missing system in
/// the messages instead. The computer may have the default plugin already.
#[test]
fn a_dismissed_welcome_stays_away() {
    let dir = directory();
    let config = "[profiles.default]\nsystem = \"none\"\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    let path = dir.path().join("state.toml");
    let start = || {
        let setup = Setup::start(Config::load_dir(dir.path()).unwrap(), None);
        let (setup, problems) = setup.unwrap();
        let mut gui = Gui::of(OperatingSystem::default(), setup);
        gui.harness.state_mut().restore(AppState::load(&path));
        gui.harness.state_mut().report(problems);
        gui.run();
        gui
    };
    let mut gui = start();
    if gui.app().session.has_default_plugin() {
        return;
    }
    gui.click("Dismiss");
    assert!(!gui.shows("Welcome to Qlover!"));
    assert_eq!(gui.app().unread_errors, 0);
    gui.open_plugins();
    assert!(gui.shows("Fill in qlover-defaults"));

    let gui = start();
    assert!(!gui.shows("Welcome to Qlover!"));
    let is_error = |m: &Entry| matches!(m, Entry::Error(e) if e.ends_with("no system none"));
    assert!(gui.app().messages.iter().any(|m| is_error(&m.1)));
}

/// Checks that a new user can install the default plugin at once, and that a failure offers it
/// again. The computer may have it already.
#[test]
fn a_start_without_a_system_offers_the_default_plugin() {
    let dir = directory();
    assert!(!Gui::new(dir.path()).shows("Welcome to Qlover!"));
    let config = "[profiles.default]\nsystem = \"none\"\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    let setup = Setup::start(Config::load_dir(dir.path()).unwrap(), None);
    let (setup, problems) = setup.unwrap();
    assert!(!problems.is_empty());
    let mut gui = Gui::of(OperatingSystem::default(), setup);
    gui.harness.state_mut().report(problems);
    gui.run();
    let installed = gui.app().session.has_default_plugin();
    assert_eq!(gui.shows("Welcome to Qlover!"), !installed);
    assert_eq!(gui.app().messages.is_empty(), !installed);
    if installed {
        return;
    }
    gui.harness.state_mut().install_plugin = |_, url, _, _| {
        assert_eq!(url, "https://github.com/toyboot4e/qlover-defaults");
        Err(io::Error::other("offline").into())
    };
    gui.click("Install");
    gui.wait_for_plugin();
    assert_eq!(gui.app().unread_errors, 1);
    assert!(gui.harness.query_by_label("Install").is_some());

    let system = dir.path().join("systems");
    fs::rename(system.join("english"), system.join("none")).unwrap();
    let app = gui.harness.state_mut();
    app.install_plugin = |command, _, _, _| {
        assert_eq!(command, "reinstall");
        Ok(())
    };
    // A broken plugin takes the folder, but does not count as installed.
    app.taken_dir = |_| Some(PathBuf::from("plugins/qlover-defaults"));
    gui.click("Install");
    assert!(gui.shows("Replace qlover-defaults?"));
    gui.click("Replace");
    gui.wait_for_plugin();
    assert!(!gui.shows("Welcome to Qlover!"));
    assert!(gui.shows("qlover-defaults is installed"));
    gui.click("Close");
    assert!(!gui.shows("qlover-defaults is installed"));
}

/// Checks that a new user can keep the settings next to the program and go back, but does not leave
/// a portable folder that has settings. The computer may have the default plugin already.
#[test]
fn the_welcome_lets_the_user_choose_where_the_settings_are() {
    const PORTABLE: &str = "Next to Qlover (portable)";
    let dir = directory();
    let path = dir.path().join("config.toml");
    fs::write(&path, "[profiles.default]\nsystem = \"none\"\n").unwrap();
    let setup = Setup::start(Config::load_dir(dir.path()).unwrap(), None);
    let mut gui = Gui::of(OperatingSystem::default(), setup.unwrap().0);
    if gui.app().session.has_default_plugin() {
        return;
    }
    fs::remove_file(&path).unwrap();
    gui.run();
    assert!(gui.shows("Qlover was started with another configuration"));
    gui.click(PORTABLE);
    assert_eq!(
        gui.app().session.config().dir(),
        dir.path(),
        "it is disabled"
    );
    let app = gui.harness.state_mut();
    app.portable = Some(false);
    app.portable_folders = |portable| match portable {
        true => vec!["/program/qlover-data".into()],
        false => vec!["/settings/qlover".into(), "/data/qlover".into()],
    };
    gui.run();
    assert!(!gui.shows("Qlover was started with another configuration"));
    assert!(gui.shows("/program/qlover-data"));
    assert!(gui.shows("/settings/qlover and /data/qlover"));

    gui.harness.state_mut().switch_portable = |_| Err(io::ErrorKind::PermissionDenied.into());
    gui.click(PORTABLE);
    assert_eq!(gui.app().unread_errors, 0, "the messages show");
    assert_eq!(gui.app().log_tab, LogTab::Messages);
    assert_eq!(gui.app().portable, Some(false));
    assert_eq!(gui.app().session.config().dir(), dir.path());

    // Neither folder exists, as for a new user.
    let place = |portable| std::env::temp_dir().join(format!("qlover-no-such-folder-{portable}"));
    gui.harness.state_mut().switch_portable =
        |portable| Ok(std::env::temp_dir().join(format!("qlover-no-such-folder-{portable}")));
    for (label, portable) in [(PORTABLE, true), ("In my user folder", false)] {
        gui.click(label);
        assert_eq!(gui.app().portable, Some(portable));
        assert_eq!(gui.app().session.config().dir(), place(portable));
        assert!(gui.shows("Welcome to Qlover!"));
    }

    let settings = "[profiles.default]\nsystem = \"none\"\n";
    fs::write(&path, settings).unwrap();
    gui.harness
        .state_mut()
        .session
        .start_in(dir.path())
        .unwrap();
    gui.run();
    assert!(gui.shows("Starts with new settings"));
    gui.click(PORTABLE);
    assert_eq!(gui.app().session.config().dir(), place(true));
    assert_eq!(fs::read_to_string(&path).unwrap(), settings);

    gui.harness
        .state_mut()
        .session
        .start_in(dir.path())
        .unwrap();
    gui.run();
    assert!(gui.shows("Your settings are in the portable folder"));
    gui.click("In my user folder");
    assert_eq!(gui.app().portable, Some(true));
}

/// Checks that the state of the application goes into the folder that the welcome creates and out
/// of it again, with the folders of a new user.
///
/// The test runs itself again with those, as setting variables of its own process would reach the
/// other tests. On Windows, no variable moves the folders of the user.
#[cfg(all(debug_assertions, not(windows)))]
#[test]
fn the_state_follows_the_choice_of_the_welcome() {
    use qlover::config::portable;

    const NAME: &str = "app::test::the_state_follows_the_choice_of_the_welcome";
    let Some(program) = std::env::var_os(portable::FAKE_PROGRAM_DIR) else {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("program");
        fs::create_dir(&program).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME])
            .env(portable::FAKE_PROGRAM_DIR, program)
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .env("XDG_DATA_HOME", dir.path().join("data"))
            .env("XDG_STATE_HOME", dir.path().join("state"))
            .env_remove(qlover::config::PLUGINS_VAR)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{text}");
        assert!(text.contains("1 passed"), "{text}");
        return;
    };
    let folder = Path::new(&program).join(portable::PORTABLE_DIR);
    let of_user = Config::default_state_path().unwrap();
    let (setup, _) = Setup::start(Config::load(None).unwrap(), None).unwrap();
    let mut gui = Gui::of(OperatingSystem::default(), setup);
    let app = gui.harness.state_mut();
    app.restore(AppState::load(&of_user));
    app.portable = portable::choice(app.session.config());
    gui.run();

    gui.click("Next to Qlover (portable)");
    assert_eq!(gui.app().session.config().dir(), folder);
    assert!(folder.join("state.toml").exists());
    assert!(!of_user.exists());

    let line = "Portable: settings are kept next to Qlover in qlover-data/";
    gui.open_page(SettingsPage::Application);
    assert!(gui.shows(line));
    gui.click("Settings");

    gui.click("In my user folder");
    assert!(!folder.exists());
    assert!(of_user.exists());
    gui.open_page(SettingsPage::Application);
    assert!(!gui.shows(line));
    gui.click("Settings");

    gui.click("Next to Qlover (portable)");
    gui.click("Dismiss");
    assert!(AppState::load(&folder.join("state.toml")).welcome_dismissed());
    assert!(!AppState::load(&of_user).welcome_dismissed());
}

#[test]
fn a_button_fills_in_the_url_of_the_default_plugin() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().install_plugin = |_, url, _, _| {
        assert_eq!(url, "https://github.com/toyboot4e/qlover-defaults");
        Ok(())
    };
    gui.open_plugins();
    let installed = gui.app().session.has_default_plugin();
    assert_eq!(gui.shows("Fill in qlover-defaults"), !installed);
    if installed {
        return;
    }
    gui.click("Fill in qlover-defaults");
    assert!(!gui.app().is_installing());
    gui.click("Install");
    gui.wait_for_plugin();
    assert_eq!(gui.app().unread_errors, 0);
    assert_eq!(gui.app().plugin_url, "");
}

#[test]
fn the_plugin_folder_of_the_user_is_created_to_open() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let app = gui.harness.state_mut();
    app.show_folder = |dir| fs::write(dir.join("shown"), "");
    let user = dir.path().join("data/plugins");
    app.show_plugins_dir(&PluginsDir::User(user.clone()));
    assert!(user.join("shown").exists());
    assert_eq!(app.unread_errors, 0);
    let missing = dir.path().join("missing");
    app.show_plugins_dir(&PluginsDir::Variable(missing.clone()));
    assert!(!missing.exists());
    assert_eq!(app.unread_errors, 1);
    app.show_plugins_dir(&PluginsDir::User(dir.path().join("config.toml")));
    assert_eq!(app.unread_errors, 2);
}

/// Checks that the names of the tabs stay on one line within the window, however many errors
/// there are, and leave no gap that a click would miss.
#[proptest(cases = 24)]
fn the_tabs_fit_on_one_line(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(prop::sample::select(vec![0, 1, 99, 100]))] errors: usize,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().unread_errors = errors;
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    let messages = match errors {
        0 => "Messages".to_owned(),
        1..100 => format!("Messages ({errors})"),
        _ => "Messages (99+)".to_owned(),
    };
    let tabs = ["Lookup", "Dictionaries", "Strokes", &messages];
    let tabs = tabs.map(|tab| gui.harness.get_by_label(tab).rect());
    for pair in tabs.windows(2) {
        prop_assert!((pair[0].right() - pair[1].left()).abs() < 1.0);
        prop_assert!((pair[0].center().y - pair[1].center().y).abs() < 1.0);
        prop_assert!(pair[0].height() >= 36.0, "{}", pair[0].height());
    }
    // The tabs widen into the space that is left until they are easy to click.
    let last = tabs[3].right();
    let left = width - tabs[0].left() - last;
    let is_wide = tabs[0].width() > 80.0;
    prop_assert!(is_wide || left < 30.0, "{left} {tabs:?}");
    // The tabs may reach the edge of the card, whose margin is the same on both sides.
    let margin = if width < 700.0 { tabs[0].left() } else { 23.0 };
    prop_assert!(
        tabs[3].right() <= width - margin + 0.5,
        "{}",
        tabs[3].right()
    );
}

#[test]
fn the_log_drops_its_oldest_lines() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let line = |i: usize| i.to_string();
    for i in 0..LOG_CAPACITY + 3 {
        let command = EngineCommand::NotTranslated(line(i));
        gui.events.send(Event::Command(command)).unwrap();
    }
    gui.run();
    let expected = (3..LOG_CAPACITY + 3).map(|i| Entry::NotTranslated(line(i)));
    assert!(gui.app().chords.iter().cloned().eq(expected));
}

#[test]
fn a_board_is_picked_without_the_settings() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let before = gui.app().board.clone();
    gui.pick("Keyboard display", "Uni v4");
    let uni = gui.app().board.clone();
    assert_ne!(uni, before);
    gui.click("Settings");
    gui.click("other");
    assert_ne!(gui.app().board, uni);
    assert_eq!(gui.worker.engine.system.name(), "Other Steno");
    assert_eq!(
        Gui::new(dir.path()).app().session.settings(),
        gui.app().session.settings()
    );
}

/// Checks that the list of the available dictionaries stays open in its place while each is
/// added and removed by its checkbox, which tells whether the profile has it.
#[proptest(cases = 16)]
fn the_available_dictionaries_are_checked_in_one_list(
    #[strategy(prop::collection::vec(any::<prop::sample::Index>(), 1..8))] clicks: Vec<
        prop::sample::Index,
    >,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    gui.click("Add");
    // The list of the profile has checkboxes with the same names, further to the left.
    let checkbox = |gui: &Gui, label: &str| {
        let boxes = gui
            .harness
            .get_all_by_role_and_label(Role::CheckBox, label)
            .map(|b| {
                (
                    b.rect(),
                    b.accesskit_node().toggled() == Some(Toggled::True),
                )
            });
        boxes
            .max_by(|a, b| a.0.left().total_cmp(&b.0.left()))
            .unwrap()
    };
    for click in clicks {
        let before = gui.app().session.available_dictionaries();
        let (name, at) = click.get(&before).clone();
        let label = gui.app().short_name(&name);
        let (place, _) = checkbox(&gui, &label);
        gui.harness.hover_at(place.center());
        gui.harness.drag_at(place.center());
        gui.harness.drop_at(place.center());
        gui.run();
        let after = gui.app().session.available_dictionaries();
        for ((other, was), (_, is)) in before.iter().zip(&after) {
            prop_assert_eq!(was.is_some() != is.is_some(), *other == name);
        }
        prop_assert_eq!(checkbox(&gui, &label), (place, at.is_none()));
        let stack = gui.worker.engine.dictionaries().stack.len();
        prop_assert_eq!(stack, gui.app().session.dictionaries().len());
    }
}

#[test]
fn a_missing_permission_shows_once_until_it_is_granted() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().open_settings = |p| Err(std::io::Error::other(p.to_string()));
    let missing = Permission::Accessibility;
    let send = |gui: &mut Gui, event| {
        gui.events.send(event).unwrap();
        gui.run();
    };
    send(&mut gui, Event::OutputPermission(Some(missing.clone())));
    let denied = DeviceState::Failed(ConnectError::Denied(missing.clone()));
    let keyboard = |state| Event::Devices(vec![status(DeviceInfo::keyboard(), state)]);
    send(&mut gui, keyboard(denied));
    assert_eq!(
        gui.app().missing_permissions(),
        std::slice::from_ref(&missing)
    );
    assert!(gui.shows("System Settings →"));
    gui.click("Open System Settings");
    let opened = Entry::Error(format!("settings not opened: {missing}"));
    assert_eq!(gui.app().messages.back().map(|m| &m.1), Some(&opened));

    send(&mut gui, Event::OutputPermission(None));
    assert!(gui.shows("System Settings →"), "the device still lacks it");
    send(&mut gui, keyboard(DeviceState::Connected));
    assert!(!gui.shows("System Settings →"));
}

#[test]
fn a_hidden_permission_leaves_a_button_until_it_is_granted() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let send = |gui: &mut Gui, missing| {
        gui.events.send(Event::OutputPermission(missing)).unwrap();
        gui.run();
    };
    send(&mut gui, Some(Permission::Accessibility));
    assert!(!gui.shows("Permission missing"));
    gui.click("Hide");
    assert!(!gui.shows("System Settings →"));
    gui.click("Permission missing");
    assert!(gui.shows("System Settings →"));
    gui.click("Hide");
    send(&mut gui, None);
    assert!(!gui.shows("Permission missing"));
    send(&mut gui, Some(Permission::Accessibility));
    assert!(gui.shows("System Settings →"), "it lacks anew");
}

#[test]
fn the_command_that_grants_a_permission_is_copied() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let missing = Permission::Uinput;
    let command = missing.command().unwrap();
    gui.events
        .send(Event::OutputPermission(Some(missing)))
        .unwrap();
    gui.run();
    assert!(gui.shows(&command));
    assert!(gui.shows("Documentation"));
    assert!(!gui.shows("Open System Settings"));
    gui.harness.get_by_label("Copy command").click();
    gui.harness.step();
    let copied = gui
        .harness
        .output()
        .platform_output
        .commands
        .iter()
        .any(|c| matches!(c, eframe::egui::OutputCommand::CopyText(text) if *text == command));
    assert!(copied);
}

#[test]
fn a_failure_to_connect_shows_with_its_reason() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let send = |gui: &mut Gui, event| {
        gui.events.send(event).unwrap();
        gui.run();
    };
    let error = ConnectError::Failed("no permission".to_owned());
    let devices = |state| Event::Devices(vec![status(hid("Uni v4".to_owned()), state)]);
    send(&mut gui, Event::NotConnected(error.clone()));
    send(&mut gui, devices(DeviceState::Failed(error)));
    assert_eq!(gui.app().connection().1, Health::Failed);
    gui.click("Messages (1)");
    let (time, _) = gui.app().messages.back().unwrap();
    assert!(gui.shows(&time.strftime("%H:%M:%S").to_string()));
    assert!(gui.shows("no permission"));
    send(&mut gui, devices(DeviceState::Connected));
    assert_eq!(gui.app().connection().1, Health::Connected);
}

#[test]
fn devices_turn_on_and_off_in_their_list() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Plover HID");
    assert!(gui.shows("Looking for devices"));
    let port = DeviceInfo {
        name: "Arduino Uno".to_owned(),
        ..DeviceInfo::serial_port(Machine::GeminiPr, "/dev/ttyACM0")
    };
    let send = |gui: &mut Gui, hid: Option<DeviceInfo>, state| {
        let hid = hid.map(|hid| status(hid, DeviceState::Connected));
        let others = [
            status(DeviceInfo::keyboard(), DeviceState::Off),
            status(port.clone(), state),
        ];
        let devices = hid.into_iter().chain(others).collect();
        gui.events.send(Event::Devices(devices)).unwrap();
        gui.run();
    };
    send(&mut gui, None, DeviceState::Off);
    assert!(!gui.shows("Arduino Uno (/dev/ttyACM0)"));
    gui.click("Gemini PR");
    assert!(gui.worker.engine.inputs().has_machine(Machine::GeminiPr));
    assert!(gui.shows("Arduino Uno (/dev/ttyACM0)"));
    // The list stays open.
    gui.click("Keyboard");
    assert!(gui.worker.engine.inputs().keyboard);
    gui.click("Keyboard");
    assert!(!gui.worker.engine.inputs().keyboard);
    gui.click("Gemini PR");
    assert!(!gui.shows("Arduino Uno (/dev/ttyACM0)"));
    gui.click("Gemini PR");
    gui.click("Plover HID");
    assert!(!gui.worker.engine.inputs().plover_hid);
    gui.click("Plover HID");
    send(&mut gui, None, DeviceState::Silent);
    assert!(gui.shows("No strokes yet"));
    send(
        &mut gui,
        Some(hid("Javelin".to_owned())),
        DeviceState::Missing,
    );
    assert!(gui.shows("Not plugged in"));
    assert!(gui.shows("Javelin"), "in the list");
    assert!(gui.shows("Connected"));
}

#[test]
fn the_settings_show_a_section_at_a_time() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_settings();
    let sections = [
        ("Output", "Capitalize the first word"),
        ("System", "Chord mode"),
        ("Log files", "Log strokes to a file"),
    ];
    for (section, _) in sections {
        gui.click(section);
        for (other, label) in sections {
            assert_eq!(gui.shows(label), other == section, "{label} in {section}");
        }
    }
}

#[test]
fn settings_tell_which_devices_they_are_for() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_settings();
    let settings = gui.app().session.settings();
    for section in ["System", "Output", "Log files"] {
        // The first one is open, with a heading of the same name.
        if section != "System" {
            gui.click(section);
        }
        let notes = gui
            .harness
            .query_all_by_label("Plover HID and ordinary keyboards only");
        let notes = notes.map(|h| h.rect()).collect::<Vec<_>>();
        let shown = settings.iter().filter(|s| s.section() == section);
        for setting in shown {
            let mut label = gui.harness.query_all_by_label(setting.label());
            let label = label.next().unwrap().rect();
            // The name of a setting with choices is the heading, with the note beside it.
            let is_below = notes.iter().any(|note| note.top() < label.bottom());
            assert_eq!(is_below, setting.note().is_some(), "{setting:?}");
        }
    }
}

#[test]
fn a_shortcut_opens_and_closes_the_settings() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    for open in [true, false] {
        gui.harness
            .key_press_modifiers(Modifiers::COMMAND, Key::Comma);
        gui.run();
        assert_eq!(gui.app().show_settings, open);
        assert_eq!(gui.shows("Devices"), open);
    }
}

/// Checks that the hints show the keys as the keyboard does.
#[test]
fn hints_show_the_symbols_of_shortcuts() {
    let dir = directory();
    let mut gui = Gui::on(OperatingSystem::Windows, dir.path());
    for (button, hint) in [
        ("Settings", "(Ctrl+,)"),
        ("Layout", "Ctrl+/ switches"),
        ("Steno", "Ctrl+E turns"),
    ] {
        let at = gui.harness.get_by_label(button).rect().center();
        gui.harness.hover_at(at);
        gui.harness.run_steps(60);
        assert!(gui.shows(hint), "{button}");
    }
}

#[test]
fn a_profile_is_copied_then_removed_once_confirmed() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    for name in ["default copy", "default copy copy"] {
        gui.click("Clone");
        assert_eq!(gui.app().session.profile_name(), name);
    }
    gui.click("default (default)");
    gui.click("Clone");
    assert_eq!(gui.app().session.profile_name(), "default copy 2");
    for (name, new) in [
        ("default copy copy", None),
        ("default copy", None),
        ("default copy 2", Some("work")),
    ] {
        let app = gui.harness.state_mut();
        if let Some(new) = new {
            app.rename_profile(name, new).unwrap();
        } else {
            let _ = app.session.remove_profile(name).unwrap();
        }
    }
    gui.run();
    assert_eq!(gui.app().session.profile_name(), "work");
    assert_eq!(gui.app().named_profile, None);
    assert_eq!(gui.dictionaries().len(), 2);
    let names = |gui: &Gui| {
        let names = gui.app().session.config().profile_names();
        names.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    for cancel in [
        |gui: &mut Gui| gui.click("Cancel"),
        |gui: &mut Gui| gui.press(Key::Escape),
    ] {
        gui.click("Remove…");
        assert!(gui.shows("Remove work?"));
        assert!(gui.shows("This cannot be undone."));
        cancel(&mut gui);
        assert!(!gui.shows("Remove work?"));
        assert_eq!(names(&gui), ["default", "quiet", "work"]);
    }
    gui.click("Remove…");
    gui.click("Remove");
    assert_eq!(gui.app().session.profile_name(), "default");
    assert!(!gui.shows("This cannot be undone."));
    assert_eq!(names(&Gui::new(dir.path())), ["default", "quiet"]);
    gui.click("Settings");
    gui.pick("Profile", "quiet");
    assert_eq!(gui.worker.engine.dictionaries().stack.len(), 1);
}

#[test]
fn the_messages_start_with_the_version() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().greet();
    gui.click("Messages");
    assert!(gui.shows(concat!("Qlover ", env!("CARGO_PKG_VERSION"), " started")));
}

#[test]
fn a_long_message_scrolls_sideways() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let message = "long ".repeat(100);
    gui.events
        .send(Event::OutputFailed(message.clone()))
        .unwrap();
    gui.run();
    gui.click("Messages (1)");
    let shown = gui.app().messages.back().unwrap().1.clone();
    let Entry::Error(shown) = shown else {
        panic!("{shown:?} is not an error");
    };
    let left = |gui: &Gui| gui.harness.get_by_label(&shown).rect().left();
    let right = |gui: &Gui| gui.harness.get_by_label(&shown).rect().right();
    let window = gui.harness.ctx.content_rect().right();
    assert!(right(&gui) > window);
    let (before, at) = (
        left(&gui),
        gui.harness.get_by_label(&shown).rect().left_center(),
    );
    gui.scroll_right(at + vec2(20.0, 0.0));
    assert!(left(&gui) < before);
    assert!(right(&gui) <= window);
}

/// Checks that a text that does not fit its place scrolls to its end.
#[test]
fn long_texts_scroll_sideways() {
    let dir = directory();
    let long = |word: &str| format!("{word} ").repeat(30).trim_end().to_owned();
    let (text, outline) = (long("word"), vec!["KAT"; 40].join("/"));
    let name = format!("{}.json", "name-".repeat(20));
    let entry = format!(r#"{{"{outline}": "{text}"}}"#);
    fs::write(dir.path().join(&name), entry).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().add_dictionary(&name);
    let suggestion = Suggestion {
        text: long("last"),
        outlines: vec![Outline(vec!["TKOG".to_owned(); 40])],
    };
    gui.events
        .send(Event::Suggestions(vec![suggestion.clone()]))
        .unwrap();
    gui.click("Lookup");
    gui.click_text_field();
    gui.type_text("word");
    let suggested = suggestion.outlines[0].to_string();
    let mut check = |labels: &[&str]| {
        for label in labels {
            let rect = |gui: &Gui| {
                let nodes = gui.harness.get_all_by_label(label);
                nodes
                    .map(|node| node.rect())
                    .max_by(|a, b| a.width().total_cmp(&b.width()))
            };
            let before = rect(&gui).unwrap();
            gui.scroll_right(before.left_center() + vec2(20.0, 0.0));
            let after = rect(&gui).unwrap();
            assert!(
                after.left() < before.left() - 50.0,
                "{label} {before} {after}"
            );
        }
    };
    check(&[&text, &outline, &suggestion.text, &suggested]);
    gui.click("Dictionaries");
    let before = row(&gui, &name).rect();
    gui.scroll_right(before.left_center() + vec2(60.0, 0.0));
    assert_eq!(row(&gui, &name).rect(), before);
}

/// Checks that the names of the dictionaries scroll together, each up to its own end, wherever the
/// pointer is among them.
#[proptest(cases = 24)]
fn the_names_of_dictionaries_scroll_together(
    #[strategy([1..30usize, 1..30usize, 1..30usize])] lengths: [usize; 3],
    #[strategy(0..3usize)] at: usize,
) {
    let dir = directory();
    let names = [0, 1, 2].map(|i| format!("{}{i}.json", "name-".repeat(lengths[i])));
    let mut gui = Gui::new(dir.path());
    for name in &names {
        fs::write(dir.path().join(name), "{}").unwrap();
        gui.harness.state_mut().add_dictionary(name);
    }
    gui.harness.set_size(vec2(420.0, 1100.0));
    gui.run();
    gui.click("Dictionaries");
    let labels = |gui: &Gui| {
        names.each_ref().map(|name| {
            // The name in full under the pointer comes after.
            let mut labels = gui.harness.get_all_by_role_and_label(Role::Label, name);
            labels.next().unwrap().rect()
        })
    };
    let before = labels(&gui);
    let end = gui.harness.get_all_by_label("View");
    let end = end.map(|b| b.rect().left()).next().unwrap();
    gui.scroll_right(before[at].left_center() + vec2(10.0, 0.0));
    for (before, after) in before.iter().zip(labels(&gui)) {
        if before.right() > end {
            prop_assert!(after.left() < before.left(), "{before} {after}");
            prop_assert!(
                after.right() <= end && after.right() > end - 20.0,
                "{after} {end}"
            );
        } else {
            prop_assert_eq!(after, *before);
        }
    }
}

/// Checks that a text field scrolls by the wheel, and back to its cursor as the user types.
#[test]
fn a_long_text_in_a_field_scrolls_sideways() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Lookup");
    gui.click_text_field();
    gui.type_text(&"word ".repeat(40));
    let inner = |gui: &Gui| {
        let field = gui
            .harness
            .get_by_role_and_label(Role::TextInput, "Text starts with");
        field.rect()
    };
    let at_end = inner(&gui);
    let at = pos2(at_end.right() - 40.0, at_end.center().y);
    gui.press(Key::Home);
    let at_start = inner(&gui);
    assert!(at_start.left() > at_end.left() + 100.0);
    gui.scroll_right(at);
    assert!((inner(&gui).left() - at_end.left()).abs() < 2.0);
    gui.type_text("a");
    assert!(inner(&gui).left() >= at_start.left() - 20.0);
    assert!(gui.app().lookup.text.starts_with("aword"));
}

#[test]
fn the_settings_tell_where_the_log_is() {
    let dir = directory();
    fs::create_dir(dir.path().join("logs")).unwrap();
    let config = "[profiles.default]\nlog_file = \"logs/mine.log\"\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().show_folder = |dir| fs::write(dir.join("shown"), "");
    gui.open_settings();
    gui.click("Log files");
    let log = dir.path().join("logs/mine.log");
    assert!(gui.shows(log.to_str().unwrap()));
    gui.click("Open folder");
    assert!(dir.path().join("logs/shown").exists());
}

#[test]
fn the_profile_in_use_is_renamed() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    for (typed, name) in [("quiet", "default"), (" work ", "work")] {
        let button = gui
            .harness
            .get_by_role_and_label(Role::RadioButton, "default (default)");
        button.focus();
        gui.run();
        gui.press(Key::F2);
        gui.type_text(typed);
        gui.press(Key::Tab);
        assert_eq!(gui.app().session.profile_name(), name);
    }
    assert_eq!(gui.app().named_profile, None);
    assert_eq!(gui.app().unread_errors, 0);
    let gui = Gui::new(dir.path());
    assert_eq!(gui.app().session.profile_name(), "work");
    assert_eq!(
        gui.app().session.config().profile_names(),
        ["work", "quiet"]
    );
}

/// Checks that what the user asks for while files are read happens after that, in order.
#[proptest(cases = 24)]
fn changes_wait_for_the_files_under_way(
    #[strategy(prop::collection::vec((any::<bool>(), 1..500u64), 1..6))] changes: Vec<(bool, u64)>,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let default = Config::load_dir(dir.path()).unwrap();
    let default = default.profile("quiet").unwrap().key_delay_ms;
    let mut expected = [("default", default), ("quiet", default)];
    for &(quiet, delay) in &changes {
        let app = gui.harness.state_mut();
        let used = &mut expected[usize::from(quiet)];
        app.switch_profile(used.0);
        prop_assert!(app.loading().is_some());
        app.set(Setting::KeyDelayMs(delay));
        used.1 = delay;
    }
    gui.run();
    let last = usize::from(changes.last().unwrap().0);
    prop_assert_eq!(gui.app().session.profile_name(), expected[last].0);
    prop_assert_eq!(gui.app().unread_errors, 0);
    let config = Config::load_dir(dir.path()).unwrap();
    for (name, delay) in expected {
        prop_assert_eq!(config.profile(name).unwrap().key_delay_ms, delay);
    }
}

/// Checks that strokes show while files are read, and that clicks still do what they do.
#[test]
fn the_window_goes_on_while_files_are_read() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let (go, wait) = mpsc::channel::<()>();
    let read = move |_: &mut Session| wait.recv().unwrap();
    let app = gui.harness.state_mut();
    app.load(Reading::Other("slow files".to_owned()), read, |_, ()| ());
    gui.harness.run_steps(8);
    assert!(gui.shows("Loading slow files"));
    gui.harness.get_by_label("Dictionaries").click();
    gui.harness.run_steps(8);
    assert_eq!(gui.app().log_tab, LogTab::Dictionaries);
    // Its row may be that of another dictionary once the files are read.
    let dictionaries = gui.dictionaries();
    gui.harness.get_by_label("Remove user.json").click();
    gui.harness.run_steps(8);
    assert_eq!(gui.dictionaries(), dictionaries);
    let strokes = gui.app().strokes;
    let stroke = gui.worker.engine.system.keyboard().parse_stroke("KAT");
    let command = gui.worker.engine.report_stroke(stroke.unwrap());
    for event in gui.worker.command(command) {
        gui.events.send(event).unwrap();
    }
    gui.harness.run_steps(8);
    assert_eq!(gui.app().strokes, strokes + 1);
    go.send(()).unwrap();
    gui.run();
    assert_eq!(gui.app().log_tab, LogTab::Dictionaries);
}

/// What the user does while a profile is read.
#[derive(Debug, Clone, Copy, test_strategy::Arbitrary)]
enum Meanwhile {
    /// Switches to a profile.
    Switch(bool),
    /// Changes a setting of the profile that shows.
    Delay(#[strategy(1..500u64)] u64),
    /// Changes the look of the application.
    Theme(bool),
    /// Adds a dictionary.
    Add,
    /// Tries to undo a change.
    Undo,
    /// Looks for an entry.
    Look,
}

/// Checks that what the user does while a profile is read reaches the profile that showed then,
/// that the list of the old one is left alone, and that late answers of the lookup are not shown.
#[proptest(cases = 48)]
fn the_window_can_be_used_while_a_profile_is_read(
    #[strategy(prop::collection::vec(any::<Meanwhile>(), 1..8))] acts: Vec<Meanwhile>,
) {
    let dir = directory();
    fs::write(dir.path().join("more.json"), "{}").unwrap();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    let config = Config::load_dir(dir.path()).unwrap();
    let names = ["default", "quiet"];
    let mut delays = names.map(|name| config.profile(name).unwrap().key_delay_ms);
    let mut adds = [false; 2];
    let old = names.map(|name| {
        config
            .profile(name)
            .unwrap()
            .dictionaries
            .map_or(0, |d| d.len())
    });
    let mut used = 1;
    let mut theme = None;
    gui.harness.state_mut().switch_profile(names[used]);
    for act in acts {
        match act {
            Meanwhile::Switch(quiet) => {
                used = usize::from(quiet);
                gui.harness.state_mut().switch_profile(names[used]);
            }
            Meanwhile::Delay(delay) => {
                delays[used] = delay;
                let setting = Setting::KeyDelayMs(delay);
                gui.harness.state_mut().set(setting.clone());
                prop_assert_eq!(gui.app().shown_setting(Setting::KeyDelayMs(0)), setting);
            }
            Meanwhile::Theme(dark) => {
                let look = if dark {
                    Appearance::Dark
                } else {
                    Appearance::Light
                };
                theme = Some(look);
                gui.harness
                    .state_mut()
                    .set_app(AppSetting::Appearance(look));
                prop_assert_eq!(gui.app().session.config().app().appearance, look);
            }
            Meanwhile::Add => {
                if !adds[used] {
                    prop_assert!(gui.harness.state_mut().add_dictionary("more.json"));
                }
                adds[used] = true;
            }
            Meanwhile::Undo => {
                if gui.app().loading().is_some() {
                    prop_assert_eq!(gui.app().next_edit(false), None);
                }
            }
            Meanwhile::Look => {
                gui.harness.state_mut().lookup.text = "d".to_owned();
                gui.app().find_entries();
            }
        }
        prop_assert_eq!(gui.app().shown_profile(), names[used]);
    }
    gui.run();
    prop_assert_eq!(gui.app().unread_errors, 0);
    prop_assert_eq!(gui.app().session.profile_name(), names[used]);
    if let Some(theme) = theme {
        prop_assert_eq!(gui.app().session.config().app().appearance, theme);
    }
    let count = gui.app().session.dictionaries().len();
    prop_assert!(
        gui.app()
            .found_entries
            .0
            .iter()
            .all(|e| e.dictionary < count)
    );
    let config = Config::load_dir(dir.path()).unwrap();
    for (i, name) in names.into_iter().enumerate() {
        let profile = config.profile(name).unwrap();
        prop_assert_eq!(profile.key_delay_ms, delays[i], "{}", name);
        let expected = old[i] + usize::from(adds[i]);
        prop_assert_eq!(
            profile.dictionaries.map_or(0, |d| d.len()),
            expected,
            "{}",
            name
        );
    }
}

/// Checks that an answer to a search in the dictionaries of the old profile is not taken for one in
/// those of the new one.
#[test]
fn late_answers_of_the_lookup_are_dropped() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().lookup.text = "cat".to_owned();
    gui.app().find_entries();
    let Control::FindEntries(filter) = gui.controls.try_recv().unwrap() else {
        panic!("the lookup asks for entries");
    };
    let late = gui.worker.control(Control::FindEntries(filter)).unwrap();
    gui.harness.state_mut().switch_profile("quiet");
    while gui.app().loading().is_some() {
        gui.harness.step();
    }
    gui.events.send(late).unwrap();
    gui.harness.step();
    assert!(gui.app().found_entries.0.is_empty());
    gui.run();
    assert_eq!(gui.app().old_searches, 0);
}

/// Checks that the settings show the chord mode of the profile switched to.
#[test]
fn the_chord_mode_shown_is_that_of_the_profile() {
    let dir = directory();
    let path = dir.path().join("config.toml");
    let config = fs::read_to_string(&path).unwrap();
    // The line goes into the last table of the file, which is that of the quiet profile.
    fs::write(&path, format!("{config}chord_mode = \"all-keys-up\"\n")).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.open_settings();
    let picked = |gui: &Gui| {
        ChordMode::ALL.map(|mode| {
            let label = crate::i18n::names::value(&Setting::ChordMode(mode));
            let label = view::widgets::choice_name(label, mode == ChordMode::default());
            let button = gui.harness.get_by_role_and_label(Role::RadioButton, &label);
            button.accesskit_node().toggled() == Some(Toggled::True)
        })
    };
    let expected = |mode| ChordMode::ALL.map(|m| m == mode);
    assert_eq!(picked(&gui), expected(ChordMode::default()));
    gui.click("quiet");
    assert_eq!(picked(&gui), expected(ChordMode::AllKeysUp));
}

/// Checks that a system or a profile looks picked while its files are read, and no longer does if
/// that fails.
#[proptest(cases = 8)]
fn what_is_read_looks_picked_at_once(profile: bool, fails: bool) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_settings();
    let app = gui.app();
    let (old, new, what) = if profile {
        let what = Reading::Profile("quiet".to_owned());
        ("default".to_owned(), "quiet".to_owned(), what)
    } else {
        let settings = app.session.settings();
        let is_system = |s: &Setting| matches!(s, Setting::System(_));
        let old = settings.into_iter().find(is_system).unwrap();
        let systems = app.session.systems().into_iter().map(Setting::System);
        let new = systems.into_iter().find(|s| *s != old).unwrap();
        (old.to_string(), new.to_string(), Reading::Setting(new))
    };
    let picked = |gui: &Gui, label: &str| {
        let default = format!("{label} (default)");
        [label, &default].into_iter().any(|label| {
            let mut buttons = gui
                .harness
                .query_all_by_role_and_label(Role::RadioButton, label);
            buttons.any(|b| b.accesskit_node().toggled() == Some(Toggled::True))
        })
    };
    prop_assert!(picked(&gui, &old) && !picked(&gui, &new));
    let (go, wait) = mpsc::channel::<()>();
    let target = what.clone();
    let read = move |session: &mut Session| {
        wait.recv().unwrap();
        match target {
            _ if fails => {}
            Reading::Setting(setting) => drop(session.set(setting).unwrap()),
            Reading::Profile(name) => drop(session.switch_profile(&name).unwrap()),
            Reading::Other(_) => unreachable!(),
        }
    };
    gui.harness.state_mut().load(what, read, |_, ()| ());
    gui.harness.run_steps(8);
    prop_assert!(picked(&gui, &new) && !picked(&gui, &old));
    prop_assert_eq!(gui.can_click("Make default"), profile);
    go.send(()).unwrap();
    gui.run();
    prop_assert_eq!(gui.can_click("Make default"), profile && !fails);
    prop_assert_eq!(picked(&gui, &new), !fails);
    prop_assert_eq!(picked(&gui, &old), fails);
}

/// Returns the label of a profile in the settings of [`directory`].
fn profile_choice(name: &str) -> String {
    view::widgets::choice_name(name.to_owned(), name == "default")
}

/// Checks that a name that could not be saved stays with the reason, and that enter does nothing
/// until the user types another.
#[proptest(cases = 8)]
fn a_profile_name_that_is_not_saved_tells_why(is_new: bool, corrects: bool) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    gui.click(if is_new { "New…" } else { "Rename…" });
    gui.type_text("fresh");
    let path = dir.path().join("config.toml");
    let config = fs::read_to_string(&path).unwrap();
    fs::write(&path, "not a configuration").unwrap();
    gui.press(Key::Enter);
    let why = gui.app().named_profile.clone().unwrap().failure.unwrap().1;
    prop_assert!(gui.shows(why.lines().next().unwrap()));
    fs::write(&path, config).unwrap();
    gui.press(Key::Enter);
    prop_assert!(gui.app().named_profile.is_some());
    prop_assert_eq!(gui.app().unread_errors, 1);
    if corrects {
        gui.type_text("fresh2");
        gui.press(Key::Enter);
    } else {
        gui.press(Key::Escape);
    }
    prop_assert!(gui.app().named_profile.is_none());
    let expected = match (corrects, is_new) {
        (false, _) => vec!["default", "quiet"],
        (true, true) => vec!["default", "quiet", "fresh2"],
        (true, false) => vec!["fresh2", "quiet"],
    };
    let config = Config::load_dir(dir.path()).unwrap();
    prop_assert_eq!(config.profile_names(), expected);
}

/// Checks that a double or a right click renames a profile in its place, whichever is in use.
#[proptest(cases = 24)]
fn a_profile_is_renamed_in_its_place(
    #[strategy(0..2usize)] index: usize,
    right: bool,
    #[strategy("[a-z]{1,30}")] new: String,
    #[strategy(prop::sample::select(vec![Key::Enter, Key::Tab, Key::Escape]))] end: Key,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    let mut names = ["default", "quiet"].map(str::to_owned);
    if right {
        gui.harness
            .get_by_role_and_label(Role::RadioButton, &profile_choice(&names[index]))
            .click_secondary();
    } else {
        // The steps of the harness are otherwise too long for a double click.
        let options = |o: &mut eframe::egui::Options| o.input_options.max_double_click_delay = 0.9;
        gui.harness.ctx.options_mut(options);
        for _ in 0..2 {
            gui.harness
                .get_by_role_and_label(Role::RadioButton, &profile_choice(&names[index]))
                .click();
        }
    }
    gui.run();
    let used = usize::from(!right && index == 1);
    prop_assert_eq!(gui.app().session.profile_name(), &names[used]);
    // A taken name can be corrected.
    let other = names[1 - index].clone();
    gui.type_text(&other);
    prop_assert!(gui.shows("There is a profile named"));
    gui.press(Key::Enter);
    prop_assert!(gui.app().named_profile.is_some());
    prop_assert!(gui.shows("There is a profile named"));
    gui.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    gui.type_text(&new);
    gui.press(end);
    prop_assert!(gui.app().named_profile.is_none());
    if end != Key::Escape && new != other {
        names[index] = new;
    }
    let config = Config::load_dir(dir.path()).unwrap();
    prop_assert_eq!(config.profile_names(), names.each_ref());
    prop_assert_eq!(gui.app().session.profile_name(), &names[used]);
}

/// Checks that a dropped profile takes the place of the nearest one, wherever it is dropped.
#[test]
fn a_profile_is_dropped_beside_the_others() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    let place = |gui: &Gui, name: &str| {
        gui.harness
            .get_by_role_and_label(Role::RadioButton, name)
            .rect()
    };
    let from = place(&gui, "default (default)").center();
    let to = place(&gui, "quiet").right_center() + vec2(60.0, 12.0);
    gui.harness.drag_at(from);
    gui.run();
    gui.harness.hover_at(to);
    gui.run();
    gui.harness.drop_at(to);
    gui.run();
    let config = Config::load_dir(dir.path()).unwrap();
    assert_eq!(config.profile_names(), ["quiet", "default"]);
}

#[test]
fn profiles_are_moved_by_dragging_and_by_keys() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    let names = || {
        let config = Config::load_dir(dir.path()).unwrap();
        let names = config.profile_names().into_iter().map(str::to_owned);
        names.collect::<Vec<_>>()
    };
    let place = |gui: &Gui, name: &str| {
        let button = gui.harness.get_by_role_and_label(Role::RadioButton, name);
        button.rect().center()
    };
    let (from, to) = (place(&gui, "default (default)"), place(&gui, "quiet"));
    gui.harness.drag_at(from);
    gui.run();
    gui.harness.hover_at(to);
    gui.run();
    assert_eq!(names(), ["default", "quiet"]);
    gui.harness.drop_at(to);
    gui.run();
    assert_eq!(names(), ["quiet", "default"]);
    assert_eq!(gui.app().session.profile_name(), "default");

    // The moved profile keeps the focus, so that the keys go on with it.
    for (key, expected) in [
        (Key::ArrowDown, ["quiet", "default"]),
        (Key::ArrowUp, ["default", "quiet"]),
        (Key::ArrowUp, ["default", "quiet"]),
        (Key::ArrowDown, ["quiet", "default"]),
    ] {
        gui.harness.key_press_modifiers(Modifiers::ALT, key);
        gui.run();
        assert_eq!(names(), expected);
    }
}

#[test]
fn a_narrow_window_shows_the_setup_and_the_dictionaries() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(420.0, 320.0));
    gui.harness.state_mut().log_tab = LogTab::Dictionaries;
    gui.run();
    for label in ["Profile", "Keyboard display", "main.json", "Lookup"] {
        assert!(gui.shows(label), "{label}");
    }
}

#[test]
fn the_messages_tell_why_the_engine_stopped() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(420.0, 1100.0));
    gui.events.send(Event::Failed("no HID".to_owned())).unwrap();
    gui.run();
    gui.click("Messages (1)");
    assert!(gui.shows("engine stopped: no HID"));
}

/// Checks that the bar stays on one line however narrow the window is, with the button of the
/// settings in its place, and that their pages either move nothing or replace the rest.
#[proptest(cases = 48)]
fn the_bar_stays_on_one_line(
    #[strategy(system())] os: OperatingSystem,
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy("[a-z]{1,40}")] name: String,
    hides_permission: bool,
) {
    let dir = directory();
    let mut config = Config::load_dir(dir.path()).unwrap();
    config
        .rename_profile("default", &format!("z{name}"))
        .unwrap();
    let mut gui = Gui::on(os, dir.path());
    gui.harness.set_size(vec2(width, 1100.0));
    if hides_permission {
        let missing = Event::OutputPermission(Some(Permission::Uinput));
        gui.events.send(missing).unwrap();
        gui.run();
        gui.harness.state_mut().toggle_permissions();
    }
    gui.run();
    let rects = |gui: &Gui, labels: &[&str]| {
        // The bar comes first, and a page can have a heading of the same name.
        let rect = |label: &&str| Some(gui.harness.query_all_by_label(label).next()?.rect());
        labels.iter().filter_map(rect).collect::<Vec<_>>()
    };
    let check = |parts: &[Rect]| {
        for pair in parts.windows(2) {
            prop_assert!(pair[0].right() <= pair[1].left() + 0.5, "{parts:?}");
            prop_assert!((pair[0].center().y - pair[1].center().y).abs() < 2.0);
        }
        prop_assert!(parts[0].left() >= 14.0 && parts[parts.len() - 1].right() <= width - 13.5);
        Ok(())
    };
    let parts = [
        "Profile",
        "Steno",
        "Permission missing",
        "Plover HID",
        "Layout",
        "Settings",
    ];
    let closed = rects(&gui, &parts);
    check(&closed)?;
    prop_assert!(closed[0].width() >= 59.0);
    if let Some(devices) = gui.harness.query_by_label("Plover HID") {
        prop_assert!(devices.rect().width() >= 44.0 && devices.rect().height() >= 28.0);
    }
    let problem = gui.harness.query_by_label("Permission missing");
    prop_assert_eq!(problem.is_some(), hides_permission);
    prop_assert_eq!(
        closed.len(),
        4 + usize::from(hides_permission && gui.shows("Plover HID"))
            + usize::from(gui.shows("Layout"))
    );
    gui.click("Settings");
    prop_assert_eq!(rects(&gui, &parts), closed);
}

#[test]
fn the_settings_tell_the_version() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    assert!(gui.shows(concat!("Qlover ", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn the_strokes_save_to_a_file() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Strokes");
    gui.stroke("KAT");
    gui.click("Save");
    let notes = fs::read_dir(dir.path().join("paper-tapes"))
        .unwrap()
        .map(|entry| entry.unwrap())
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("steno-notes")
        })
        .unwrap();
    assert_eq!(fs::read_to_string(notes.path()).unwrap(), "KAT\n");
    assert!(gui.shows("saved the strokes"));
}

#[test]
fn a_stroke_changes_settings() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    for (options, undo) in [("'undo_levels':7", 7usize), ("'none':1", 7)] {
        gui.worker.engine.add_entry(
            0,
            Outline(vec!["SET".to_owned()]),
            Output::String(format!("{{PLOVER:set_config:{options}}}")),
        );
        gui.stroke("SET");
        let undo = Setting::UndoLevels(undo.try_into().unwrap());
        assert!(gui.harness.state().session.settings().contains(&undo));
    }
    gui.click("Messages (1)");
    assert!(gui.shows("settings not changed"));
}

/// Checks that a new profile is added once it has a name that is free, and that nothing is left of
/// it otherwise.
#[proptest(cases = 24)]
fn a_new_profile_needs_a_name(
    #[strategy(prop::sample::select(vec!["", "  ", "quiet", "fresh", " fresh "]))]
    typed: &'static str,
    #[strategy(prop::sample::select(vec![Key::Enter, Key::Tab, Key::Escape]))] end: Key,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    gui.click("New…");
    gui.type_text(typed);
    gui.press(end);
    let taken = typed == "quiet" && end != Key::Escape;
    prop_assert_eq!(gui.app().unread_errors, 0);
    // A taken name can be corrected after enter.
    let stays = taken && end == Key::Enter;
    prop_assert_eq!(gui.app().named_profile.is_some(), stays);
    if stays {
        gui.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        gui.type_text("fresh");
        gui.press(Key::Enter);
        prop_assert!(gui.app().named_profile.is_none());
    }
    let added = stays || (typed.trim() == "fresh" && end != Key::Escape);
    let mut names = vec!["default", "quiet"];
    names.extend(added.then_some("fresh"));
    let config = Config::load_dir(dir.path()).unwrap();
    prop_assert_eq!(config.profile_names(), names);
    prop_assert_eq!(gui.app().session.profile_name(), "default");
}

/// Checks that a click on another profile, which ends the naming, keeps the new name.
#[proptest(cases = 8)]
fn a_click_on_another_profile_keeps_the_name(is_new: bool) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    if is_new {
        gui.click("New…");
    } else {
        let button = gui
            .harness
            .get_by_role_and_label(Role::RadioButton, "default (default)");
        button.click_secondary();
        gui.run();
    }
    gui.type_text("fresh");
    let other = gui
        .harness
        .get_by_role_and_label(Role::RadioButton, "quiet");
    other.click();
    gui.run();
    let config = Config::load_dir(dir.path()).unwrap();
    let names = if is_new {
        vec!["default", "quiet", "fresh"]
    } else {
        vec!["fresh", "quiet"]
    };
    prop_assert_eq!(config.profile_names(), names);
    prop_assert_eq!(gui.app().session.profile_name(), "quiet");
}

#[test]
fn a_new_profile_starts_from_the_defaults() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.pick("Profile", "Edit profile");
    assert!(gui.app().show_settings);
    assert_eq!(gui.app().settings_page, SettingsPage::Profiles);
    gui.click("New…");
    gui.type_text("fresh");
    gui.press(Key::Enter);
    assert_eq!(gui.app().session.profile_name(), "default");
    gui.click("fresh");
    assert_eq!(gui.app().session.profile_name(), "fresh");
    let defaults = [
        ("system:commands.json", true),
        ("system:words.json", true),
        ("builtin:numbers", true),
    ];
    assert_eq!(
        gui.dictionaries(),
        defaults.map(|(name, on)| (name.to_owned(), on))
    );
}

/// Checks that a translation without a dictionary to take it gets one from its window, which keeps
/// what the user typed.
#[test]
fn a_translation_without_a_dictionary_creates_one() {
    let dir = directory();
    let config = "[profiles.default]\ndictionaries = [\"builtin:numbers\"]\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().open(Window::AddTranslation {
        outline: "KAT".to_owned(),
        text: "cat".to_owned(),
        target: None,
    });
    gui.run();
    gui.click("New user dictionary");
    gui.run();
    let Some(Window::AddTranslation { target, text, .. }) = &gui.app().window else {
        panic!("the window closed");
    };
    assert_eq!((*target, text.as_str()), (Some(0), "cat"));
    assert_eq!(gui.dictionaries()[0].0, "dict/user.json");
}

/// Checks that each new dictionary is an empty file that comes first, and that the files there keep
/// their names and contents.
#[proptest(cases = 12)]
fn a_new_dictionary_is_created_before_the_others(
    #[strategy(prop::collection::btree_set(2..6usize, 0..4))] taken: BTreeSet<usize>,
    #[strategy(1..4usize)] count: usize,
) {
    let dir = directory();
    let old = r#"{"KAT": "old"}"#;
    let folder = dir.path().join("dict");
    let path = |n: usize| folder.join(format!("user-{n}.json"));
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("user.json"), old).unwrap();
    for &n in &taken {
        fs::write(path(n), old).unwrap();
    }
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    let before = gui.dictionaries().len();
    for (i, n) in (2..).filter(|n| !taken.contains(n)).take(count).enumerate() {
        gui.click("New user dictionary");
        let dictionaries = gui.dictionaries();
        prop_assert_eq!(&dictionaries[0].0, &format!("dict/user-{n}.json"));
        prop_assert_eq!(dictionaries.len(), before + i + 1);
        prop_assert_eq!(gui.app().session.writable()[0].0, 0);
        prop_assert_eq!(fs::read_to_string(path(n)).unwrap(), "{}\n");
    }
    prop_assert_eq!(gui.app().unread_errors, 0);
    let kept = taken.iter().map(|&n| path(n));
    for path in kept.chain([folder.join("user.json")]) {
        prop_assert_eq!(fs::read_to_string(path).unwrap(), old);
    }
}

/// Returns the entries of the second dictionary, as the engine has them and as its file does.
fn main_entries(gui: &Gui) -> [Vec<(String, Output)>; 2] {
    let config = Config::load_dir(gui.app().session.config().dir()).unwrap();
    let (_, start) = Session::new(Setup::load(config, None).unwrap());
    [&gui.worker.engine, &start.engine()].map(|engine| {
        let entries = engine.dictionaries().stack[1].iter();
        let entries = entries.map(|(outline, text)| (outline.to_string(), text.clone()));
        let mut entries = entries.collect::<Vec<_>>();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    })
}

#[test]
fn an_entry_is_found_changed_and_removed() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let [before, _] = main_entries(&gui);
    gui.click("Lookup");
    assert!(gui.shows("Type how a text or an outline starts"));
    gui.click_text_field();
    gui.type_text("dog");
    assert!(gui.shows("1 entry"));
    assert_eq!(typed(&mut gui.worker.engine, "KAT"), "\"cat\"");

    gui.click("Edit…");
    assert!(gui.shows("TKOG maps to dog"));
    // The text is selected, so that typing replaces it.
    gui.type_text("doggy");
    gui.press(Key::Enter);
    let doggy = ("TKOG".to_owned(), Output::String("doggy".to_owned()));
    let [engine, file] = main_entries(&gui);
    assert_eq!(engine, file);
    assert!(engine.contains(&doggy), "{engine:?}");

    gui.click("Remove TKOG → doggy");
    assert!(gui.shows("Last edit: removed TKOG → doggy") && gui.shows("0 entries"));
    let [engine, file] = main_entries(&gui);
    assert_eq!(engine, file);
    assert_eq!(engine.len(), before.len() - 1);
}

#[test]
fn an_entry_that_cannot_be_saved_stays_open() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Lookup");
    gui.click_text_field();
    gui.type_text("dog");
    gui.click("Edit…");
    gui.press(Key::Tab);
    gui.type_text("?");
    gui.press(Key::Enter);
    assert!(gui.app().entry_error.is_some());
    assert!(gui.app().edited.is_some());
    gui.press(Key::Escape);
    assert_eq!(gui.app().edited, None);
    assert!(gui.shows("1 entry"));
}

/// Checks that a window over an entry being changed leaves it as it was.
#[test]
fn a_new_translation_does_not_disturb_the_entry_being_changed() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Lookup");
    gui.click_text_field();
    gui.type_text("dog");
    gui.click("Edit…");
    gui.type_text("doggy");
    let edited = gui.app().edited.clone();
    let info = gui.app().entry_info.clone();
    gui.harness.state_mut().ask_add_translation();
    gui.run();
    gui.type_text("zebra");
    assert_ne!(gui.app().entry_info, info);
    gui.press(Key::Escape);
    assert_eq!(gui.app().window, None);
    assert_eq!(gui.app().edited, edited);
    assert_eq!(gui.app().entry_info, info);
}

/// Checks that the lookup lists a new entry at once.
#[test]
fn a_new_translation_shows_in_the_lookup() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Lookup");
    gui.click_text_field();
    gui.type_text("zebra");
    assert!(gui.shows("0 entries"));
    gui.harness
        .state_mut()
        .save_entry(Some(0), "STKPW", "zebra");
    gui.run();
    assert_eq!(found(&gui), ["STKPW zebra"]);
}

#[test]
fn moving_a_dictionary_keeps_the_entries_in_theirs() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Lookup");
    gui.click_text_field();
    gui.type_text("dog");
    assert_eq!(gui.app().found_entries.0[0].dictionary, 1);
    let action = DictionaryAction::Move(1, 0);
    gui.harness.state_mut().change_dictionaries(action);
    gui.run();
    assert_eq!(gui.app().found_entries.0[0].dictionary, 0);
}

/// Checks that a dictionary lists all of its entries and only them, and offers no change.
#[test]
fn a_dictionary_shows_its_own_entries_to_read() {
    let dir = directory();
    let big = (0..3000).map(|i| {
        format!(
            "\"KAT/{}\": \"w{i}\"",
            "S/".repeat(i % 7) + &"T/".repeat(i / 7) + "S"
        )
    });
    let big = format!("{{{}}}", big.collect::<Vec<_>>().join(","));
    fs::write(dir.path().join("user.json"), big).unwrap();
    let mut gui = Gui::new(dir.path());
    let before = main_entries(&gui);
    let main = DictionaryAction::View(1);
    gui.harness.state_mut().change_dictionaries(main);
    gui.run();
    assert!(gui.shows("Entries of main.json") && gui.shows("6 entries"));
    assert!(gui.harness.query_by_label("Edit…").is_none());
    gui.type_text("dog");
    assert!(gui.shows("1 entry") && gui.shows("TKOG"));
    // The entry stays listed wherever its dictionary moves.
    for action in [DictionaryAction::Move(1, 0), DictionaryAction::Move(0, 1)] {
        gui.harness.state_mut().change_dictionaries(action);
        gui.run();
        assert!(gui.shows("1 entry"));
    }
    assert_eq!(main_entries(&gui), before);
    let remove = DictionaryAction::Remove(1);
    gui.harness.state_mut().change_dictionaries(remove);
    gui.run();
    assert_eq!(gui.app().window, None);

    gui.click("Dictionaries");
    gui.click("View");
    assert!(gui.shows("3000 entries"));
    gui.type_text("zebra");
    assert!(gui.shows("0 entries"));

    fs::write(dir.path().join("none.json"), "{}").unwrap();
    assert!(gui.harness.state_mut().add_dictionary("none.json"));
    let none = DictionaryAction::View(0);
    gui.harness.state_mut().change_dictionaries(none);
    gui.run();
    assert!(gui.shows("No entries to list"));
}

/// Returns the place of the title in the window of the entries of a dictionary, whose name the
/// window itself has too.
fn title_of_entries(gui: &Gui, dictionary: &str) -> Rect {
    assert!(gui.shows(&format!("Entries of {dictionary}")));
    gui.harness
        .get_by_role_and_label(Role::Label, "Entries of")
        .rect()
}

/// Checks that the window of entries has its size before they are listed, however many there are.
#[proptest(cases = 12)]
fn a_window_of_entries_keeps_its_size(#[strategy(0..60usize)] count: usize) {
    let dir = directory();
    let entries = (0..count).map(|i| format!("\"{}S\": \"w{i}\"", "KAT/".repeat(i)));
    let entries = format!("{{{}}}", entries.collect::<Vec<_>>().join(","));
    fs::write(dir.path().join("user.json"), entries).unwrap();
    let mut gui = Gui::new(dir.path());
    let view = DictionaryAction::View(0);
    gui.harness.state_mut().change_dictionaries(view);
    gui.harness.run();
    let title = |gui: &Gui| title_of_entries(gui, "user.json");
    let (before, reading) = (title(&gui), gui.harness.get_by_label("Reading…").rect());
    gui.run();
    prop_assert_eq!(title(&gui), before);
    let below = match count {
        0 => "No entries to list".to_owned(),
        1 => "1 entry".to_owned(),
        _ => format!("{count} entries"),
    };
    let below = gui.harness.get_by_label(&below).rect();
    prop_assert_eq!(below.top(), reading.top());
}

/// Checks that dragging the title of the window of entries leaves it in the middle, and that its
/// button closes it.
#[proptest(cases = 12)]
fn a_window_of_entries_stays_in_the_middle(
    #[strategy(620.0..1400.0f32)] width: f32,
    #[strategy(-200.0..200.0f32)] x: f32,
    #[strategy(-200.0..200.0f32)] y: f32,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, 800.0));
    let view = DictionaryAction::View(0);
    gui.harness.state_mut().change_dictionaries(view);
    gui.run();
    let rect = |gui: &Gui, label| gui.harness.get_by_label(label).rect();
    let title = title_of_entries(&gui, "user.json");
    let close = rect(&gui, "Close window");
    prop_assert!((title.left() - (width - close.right())).abs() < 2.0);
    gui.harness.drag_at(title.center());
    gui.run();
    gui.harness.hover_at(title.center() + vec2(x, y));
    gui.run();
    gui.harness.drop_at(title.center() + vec2(x, y));
    gui.run();
    prop_assert_eq!(title_of_entries(&gui, "user.json"), title);
    gui.click("Close window");
    prop_assert!(gui.app().window.is_none());
}

/// Checks that a click beside a window closes it, unless it is for an open list or would lose what
/// the user typed, and that one inside does not.
#[test]
fn a_click_beside_a_window_closes_it() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let click_at = |gui: &mut Gui, at| {
        gui.harness.hover_at(at);
        gui.run();
        gui.harness.drag_at(at);
        gui.harness.drop_at(at);
        gui.run();
    };
    let beside = pos2(4.0, 300.0);
    let view = DictionaryAction::View(0);
    gui.harness.state_mut().change_dictionaries(view);
    gui.run();
    let close = gui.harness.get_by_label("Close window").rect();
    click_at(&mut gui, close.left_center() - vec2(20.0, 0.0));
    assert!(gui.app().window.is_some());
    gui.harness
        .get_by_role_and_label(Role::ComboBox, "Entries of user.json")
        .click();
    gui.run();
    click_at(&mut gui, beside);
    assert!(gui.app().window.is_some());
    click_at(&mut gui, beside);
    assert!(gui.app().window.is_none());

    for typed in ["", "cat"] {
        gui.harness.state_mut().ask_add_translation();
        gui.run();
        if let Some(Window::AddTranslation { text, .. }) = &mut gui.harness.state_mut().window {
            *text = typed.to_owned();
        }
        gui.run();
        click_at(&mut gui, beside);
        assert_eq!(gui.app().window.is_some(), !typed.is_empty());
    }
}

/// Checks that the window of entries fits the screen, also when that changes under it.
#[proptest(cases = 24)]
fn a_window_of_entries_fits_the_screen(
    #[strategy(prop::collection::vec(260.0..1100.0_f32, 1..4))] heights: Vec<f32>,
) {
    check_window_of_entries(&heights)?;
}

/// Checks that the window goes back onto the screen even from less than a point outside.
#[test]
fn a_window_of_entries_leaves_no_edge_outside() {
    check_window_of_entries(&[560.30804, 1088.299, 560.4892]).unwrap();
}

/// Checks that the window of entries fits screens of some heights, one after another.
fn check_window_of_entries(heights: &[f32]) -> Result<(), TestCaseError> {
    let dir = directory();
    let entries = (0..300).map(|i| format!("\"{}S\": \"w{i}\"", "KAT/".repeat(i)));
    let entries = format!("{{{}}}", entries.collect::<Vec<_>>().join(","));
    fs::write(dir.path().join("user.json"), entries).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(1000.0, heights[0]));
    gui.run();
    let view = DictionaryAction::View(0);
    gui.harness.state_mut().change_dictionaries(view);
    gui.run();
    let title = "Entries of user.json";
    for &height in heights {
        gui.harness.set_size(vec2(1000.0, height));
        gui.run();
        let titles = gui.harness.get_all_by_label(title);
        let top = titles.map(|t| t.rect().top()).next_back().unwrap();
        let count = gui.harness.get_all_by_label_contains(" entries");
        let bottom = count.map(|c| c.rect().bottom()).next_back().unwrap();
        prop_assert!(top >= 0.0 && bottom <= height, "{top} {bottom} {height}");
    }
    Ok(())
}

/// Step of a user or the engine that concerns the log.
#[derive(Debug, Clone, Copy)]
enum LogStep {
    /// The engine reports a chord.
    Chord,
    /// The engine reports a change.
    Message,
    /// The device disconnects.
    Disconnection,
    /// The engine reports an error.
    Error,
    /// The user opens a tab.
    Open(LogTab),
}

/// Checks that the lines go to their tab in order, and that errors count until they show.
#[proptest(cases = 24)]
fn each_line_of_the_log_goes_to_its_tab(
    #[strategy(prop::collection::vec(prop::sample::select(vec![
        LogStep::Chord,
        LogStep::Message,
        LogStep::Disconnection,
        LogStep::Error,
        LogStep::Open(LogTab::Lookup),
        LogStep::Open(LogTab::Dictionaries),
        LogStep::Open(LogTab::Strokes),
        LogStep::Open(LogTab::Messages),
    ]), 0..12))]
    steps: Vec<LogStep>,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let (mut chords, mut messages, mut unread) = (Vec::new(), Vec::new(), 0);
    for (i, step) in steps.into_iter().enumerate() {
        let event = match step {
            LogStep::Chord => {
                chords.push(Entry::NotTranslated(i.to_string()));
                Event::Command(EngineCommand::NotTranslated(i.to_string()))
            }
            LogStep::Message => {
                messages.push(Entry::Message("steno enabled".to_owned()));
                Event::OutputEnabled(true)
            }
            LogStep::Disconnection => {
                let device = DeviceInfo::keyboard();
                messages.push(Entry::Message(format!("disconnected {device}")));
                Event::Command(EngineCommand::Disconnected(device))
            }
            LogStep::Error => {
                messages.push(Entry::Error(i.to_string()));
                unread += 1;
                Event::OutputFailed(i.to_string())
            }
            LogStep::Open(tab @ (LogTab::Lookup | LogTab::Dictionaries | LogTab::Strokes)) => {
                gui.click(&format!("{tab:?}"));
                continue;
            }
            LogStep::Open(LogTab::Messages) => {
                let count = format!("Messages ({unread})");
                gui.click(if unread == 0 { "Messages" } else { &count });
                unread = 0;
                continue;
            }
        };
        gui.events.send(event).unwrap();
        gui.run();
        if gui.app().log_tab == LogTab::Messages {
            unread = 0;
        }
        prop_assert_eq!(gui.app().unread_errors, unread);
        prop_assert!(gui.app().chords.iter().eq(&chords));
        prop_assert!(gui.app().messages.iter().map(|m| &m.1).eq(&messages));
    }
}

/// Runs a frame of an application, and returns what it asks of its window.
fn frame(app: &mut App, ctx: &Context) -> Vec<ViewportCommand> {
    frame_of(RawInput::default(), ctx, |ctx| app.receive(ctx))
}

/// Runs a frame in which the user closes the window, and returns what the application asks of it.
fn closing_frame(app: &mut App, ctx: &Context) -> Vec<ViewportCommand> {
    let mut input = RawInput::default();
    let root = input.viewports.entry(ViewportId::ROOT).or_default();
    root.events.push(ViewportEvent::Close);
    frame_of(input, ctx, |ctx| app.receive(ctx))
}

/// Runs a frame, and returns what it asks of the window.
fn frame_of(
    input: RawInput,
    ctx: &Context,
    mut logic: impl FnMut(&Context),
) -> Vec<ViewportCommand> {
    let mut output = ctx.run_ui(input, |ui| logic(ui.ctx()));
    // Nothing draws the fonts.
    output.textures_delta.clear();
    let root = output.viewport_output.remove(&ViewportId::ROOT);
    root.unwrap().commands
}

/// Checks that the window starts as the settings are and follows them, but only starts minimized.
#[proptest]
fn the_window_follows_the_settings_of_the_application(
    #[strategy(prop::sample::select(&Appearance::ALL))] appearance: Appearance,
    on_top: bool,
    minimized: bool,
    at_start: bool,
) {
    let dir = directory();
    let settings = [
        AppSetting::Appearance(appearance),
        AppSetting::AlwaysOnTop(on_top),
        AppSetting::StartMinimized(minimized),
    ];
    let mut config = Config::load_dir(dir.path()).unwrap();
    if at_start {
        for setting in settings {
            config.save_app_setting(setting).unwrap();
        }
    }
    let (session, _) = Session::new(Setup::load(config, None).unwrap());
    // The application keeps going without an engine.
    let mut app = App::new(session, mpsc::channel().1, mpsc::channel().0);
    let ctx = Context::default();
    let level = |on_top| {
        ViewportCommand::WindowLevel(if on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        })
    };
    let first = frame(&mut app, &ctx);
    prop_assert!(first.contains(&level(at_start && on_top)));
    prop_assert_eq!(
        first.contains(&ViewportCommand::Minimized(true)),
        at_start && minimized
    );
    if !at_start {
        settings.into_iter().for_each(|s| app.set_app(s));
        let changed = frame(&mut app, &ctx);
        let is_default = app.session.config().app() == AppSettings::default();
        prop_assert_eq!(changed.contains(&level(on_top)), !is_default);
        prop_assert!(!changed.contains(&ViewportCommand::Minimized(true)));
    }
    let theme = match appearance {
        Appearance::System => ThemePreference::System,
        Appearance::Light => ThemePreference::Light,
        Appearance::Dark => ThemePreference::Dark,
    };
    prop_assert_eq!(ctx.options(|o| o.theme_preference), theme);
    prop_assert_eq!(frame(&mut app, &ctx), []);
    let saved = Config::load_dir(dir.path()).unwrap();
    prop_assert_eq!(saved.app(), app.session.config().app());
}

/// Returns an application without an engine, whose settings are those given.
fn app_with(dir: &Path, has_tray: bool, settings: &[AppSetting]) -> App {
    let mut config = Config::load_dir(dir).unwrap();
    for &setting in settings {
        config.save_app_setting(setting).unwrap();
    }
    let (session, _) = Session::new(Setup::load(config, None).unwrap());
    let mut app = App::new(session, mpsc::channel().1, mpsc::channel().0);
    app.has_tray = has_tray;
    app
}

/// Checks that closing hides the window only if a tray icon can show it again and the setting is
/// on, that it then shows again, and that quitting always closes it.
#[proptest]
fn closing_the_window_hides_it_if_the_application_keeps_running(
    has_tray: bool,
    keep_running: bool,
    closed_before: bool,
) {
    let dir = directory();
    let mut app = app_with(
        dir.path(),
        has_tray,
        &[AppSetting::KeepRunning(keep_running)],
    );
    let ctx = Context::default();
    frame(&mut app, &ctx);
    let hides = has_tray && keep_running;
    if closed_before {
        let commands = closing_frame(&mut app, &ctx);
        prop_assert_eq!(commands.contains(&ViewportCommand::CancelClose), hides);
        prop_assert_eq!(commands.contains(&ViewportCommand::Visible(false)), hides);
        prop_assert_eq!(app.hidden, hides);
        prop_assert_eq!(frame(&mut app, &ctx), []);

        let shown = frame_of(RawInput::default(), &ctx, |ctx| {
            app.tray_action(TrayAction::Show, ctx);
        });
        prop_assert_eq!(shown.contains(&ViewportCommand::Visible(true)), hides);
        prop_assert_eq!(shown.last(), Some(&ViewportCommand::Focus));
        prop_assert!(!app.hidden);
    }
    let quit = frame_of(RawInput::default(), &ctx, |ctx| {
        app.tray_action(TrayAction::Quit, ctx);
    });
    prop_assert_eq!(quit, [ViewportCommand::Close]);
    prop_assert_eq!(closing_frame(&mut app, &ctx), []);
}

/// Checks that the window starts hidden or minimized if asked, unless it has problems to show.
#[proptest]
fn the_window_starts_hidden_or_minimized_if_asked(
    has_tray: bool,
    keep_running: bool,
    has_problems: bool,
) {
    let dir = directory();
    let settings = [
        AppSetting::KeepRunning(keep_running),
        AppSetting::StartMinimized(true),
    ];
    let mut app = app_with(dir.path(), has_tray, &settings);
    if has_problems {
        fs::remove_file(dir.path().join("main.json")).unwrap();
    }
    let config = Config::load_dir(dir.path()).unwrap();
    app.report(Setup::start(config, None).unwrap().1);
    prop_assert_eq!(app.log_tab == LogTab::Messages, has_problems);
    prop_assert_eq!(app.messages.len(), usize::from(has_problems));
    let commands = frame(&mut app, &Context::default());
    let hides = !has_problems && has_tray && keep_running;
    let minimizes = !has_problems && !hides;
    prop_assert_eq!(app.hidden, hides);
    prop_assert_eq!(commands.contains(&ViewportCommand::Visible(false)), hides);
    prop_assert_eq!(
        commands.contains(&ViewportCommand::Minimized(true)),
        minimizes
    );
}

/// Checks that a window hidden behind a tray icon shows once the icon goes away.
#[proptest]
fn a_hidden_window_shows_without_a_tray(hidden: bool, stays: bool) {
    let dir = directory();
    let mut app = app_with(dir.path(), true, &[AppSetting::KeepRunning(true)]);
    let ctx = Context::default();
    frame(&mut app, &ctx);
    if hidden {
        closing_frame(&mut app, &ctx);
    }
    let commands = frame_of(RawInput::default(), &ctx, |ctx| {
        app.tray_shows_window(stays, ctx);
    });
    let shows = hidden && !stays;
    prop_assert_eq!(commands.contains(&ViewportCommand::Visible(true)), shows);
    prop_assert_eq!(app.hidden, hidden && stays);
    let closing = closing_frame(&mut app, &ctx);
    prop_assert_eq!(closing.contains(&ViewportCommand::CancelClose), stays);
}

#[test]
fn the_tray_suspends_and_resumes_typing() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    for enabled in [false, true] {
        let ctx = gui.harness.ctx.clone();
        let app = gui.harness.state_mut();
        app.tray_action(TrayAction::ToggleOutput, &ctx);
        assert!(matches!(gui.controls.try_recv(), Ok(Control::Output(on)) if on == enabled));
        gui.events.send(Event::OutputEnabled(enabled)).unwrap();
        gui.run();
        assert_eq!(gui.app().output_enabled, enabled);
    }
}

#[test]
fn the_settings_offer_to_keep_running_only_with_a_tray() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    let label = "Keep running when the window closes";
    assert!(gui.harness.query_by_label(label).is_none());
    gui.harness.state_mut().has_tray = true;
    gui.run();
    gui.click(label);
    assert!(gui.app().session.config().app().keep_running);
}

#[test]
fn the_settings_of_the_application_change_by_their_controls() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    for label in [
        "Dark",
        "Rows (default)",
        "Keep above other windows",
        "Start minimized",
    ] {
        gui.click(label);
    }
    let expected = AppSettings {
        appearance: Appearance::Dark,
        layout: WindowLayout::Rows,
        always_on_top: true,
        start_minimized: true,
        ..AppSettings::default()
    };
    assert_eq!(gui.app().session.config().app(), expected);
    assert_eq!(Gui::new(dir.path()).app().session.config().app(), expected);
}

#[test]
fn another_language_shows_at_once_and_in_the_next_run() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    assert!(gui.shows("English (default)"));
    gui.click("日本語");
    assert!(gui.shows("最小化して起動する"));
    assert!(!gui.shows("Start minimized"));
    let app = |gui: &Gui| gui.app().session.config().app().language;
    assert_eq!(app(&gui), Language::Japanese);
    let mut next = Gui::new(dir.path());
    assert_eq!(app(&next), Language::Japanese);
    next.click("設定");
    next.click("アプリ");
    next.click("English (既定)");
    assert!(next.shows("Start minimized"));
}

/// Checks that the list tells which profile qlover starts with, whichever is in use.
#[proptest(cases = 16)]
fn the_default_profile_is_told_from_the_others(
    #[strategy(prop::sample::select(vec!["default", "quiet"]))] default: &'static str,
    #[strategy(prop::sample::select(vec!["default", "quiet"]))] current: &'static str,
) {
    let dir = directory();
    let mut config = Config::load_dir(dir.path()).unwrap();
    config.save_default_profile(default).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    gui.harness.state_mut().switch_profile(current);
    gui.run();
    prop_assert_eq!(gui.shows("quiet (default)"), default == "quiet");
    prop_assert_eq!(gui.shows("default (default)"), default == "default");
    prop_assert_eq!(gui.can_click("Make default"), default != current);
}

/// Checks that Command-W closes the window as its button does on macOS, and that Command-Q ends the
/// application even if closing the window does not.
#[proptest]
fn command_w_closes_and_command_q_quits(has_tray: bool, keep_running: bool, quit: bool) {
    let dir = directory();
    let mut app = app_with(
        dir.path(),
        has_tray,
        &[AppSetting::KeepRunning(keep_running)],
    );
    let ctx = Context::default();
    ctx.set_os(OperatingSystem::Mac);
    theme::apply(&ctx);
    frame(&mut app, &ctx);
    let input = RawInput {
        events: vec![eframe::egui::Event::Key {
            key: if quit { Key::Q } else { Key::W },
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND | Modifiers::MAC_CMD,
        }],
        ..RawInput::default()
    };
    ctx.set_missing_glyph_policy(eframe::epaint::text::MissingGlyphPolicy::Tofu);
    let mut output = ctx.run_ui(input, |ui| view::draw(&mut app, ui));
    output.textures_delta.clear();
    let root = output.viewport_output.remove(&ViewportId::ROOT).unwrap();
    prop_assert!(root.commands.contains(&ViewportCommand::Close));
    closing_frame(&mut app, &ctx);
    prop_assert_eq!(app.hidden, !quit && has_tray && keep_running);
}

/// System whose look the window has.
fn system() -> impl Strategy<Value = OperatingSystem> {
    prop::sample::select(vec![
        OperatingSystem::Mac,
        OperatingSystem::Windows,
        OperatingSystem::Nix,
    ])
}

/// Returns a Plover HID device by its name.
fn hid(name: String) -> DeviceInfo {
    DeviceInfo {
        machine: Machine::PloverHid,
        path: name.clone(),
        name,
    }
}

/// Returns a device with its state.
fn status(device: DeviceInfo, state: DeviceState) -> DeviceStatus {
    DeviceStatus { device, state }
}

/// Something that happens while the user does not touch the GUI.
fn happening() -> impl Strategy<Value = Event> {
    let devices = |states: Vec<(String, DeviceState)>| {
        let status = |(name, state)| status(hid(name), state);
        Event::Devices(states.into_iter().map(status).collect())
    };
    let failed = DeviceState::Failed(ConnectError::Failed("why".to_owned()));
    let state = prop::sample::select(vec![DeviceState::Connected, DeviceState::Silent, failed]);
    prop_oneof![
        "[a-z][a-z ]{0,119}".prop_map(|name| Event::Connected(hid(name))),
        prop::collection::vec(("[a-z][a-z ]{0,119}", state), 0..4).prop_map(devices),
        "[a-z][a-z ]{0,119}".prop_map(|why| Event::NotConnected(ConnectError::Failed(why))),
        Just(Event::Command(EngineCommand::Disconnected(
            DeviceInfo::keyboard()
        ))),
        "[a-z][a-z ]{0,119}".prop_map(Event::Failed),
        "[a-z][a-z ]{0,119}".prop_map(Event::OutputFailed),
        any::<bool>().prop_map(Event::OutputEnabled),
        Just(Event::OutputPermission(Some(Permission::Accessibility))),
        Just(Event::OutputPermission(None)),
        prop::collection::vec("[a-z][a-z ]{0,119}", 0..20).prop_map(|texts| {
            let suggestion = |text| Suggestion {
                text,
                outlines: Vec::new(),
            };
            Event::Suggestions(texts.into_iter().map(suggestion).collect())
        }),
        ("[A-Z]{1,20}", "[a-z][a-z ]{0,119}").prop_map(|(stroke, text)| {
            Event::Command(EngineCommand::Translated {
                stroke,
                paper: String::new(),
                diff: Diff::default(),
                output: vec![OutputCommand::Text(text.clone())],
                translation: vec![OutputCommand::Text(text)],
            })
        }),
    ]
}

/// Checks that dragging the bar moves the window on macOS alone, where it is the title bar, and
/// that its buttons still take clicks.
#[proptest(cases = 6)]
fn the_bar_acts_as_the_title_bar_on_macos(#[strategy(system())] os: OperatingSystem) {
    let dir = directory();
    let mut gui = Gui::on(os, dir.path());
    let commands = |gui: &Gui| {
        let output = gui.harness.output();
        output.viewport_output[&ViewportId::ROOT].commands.clone()
    };
    let at = pos2(40.0, 20.0);
    gui.harness.drag_at(at);
    gui.harness.step();
    gui.harness.hover_at(at + vec2(20.0, 0.0));
    gui.harness.step();
    let moves = commands(&gui).contains(&ViewportCommand::StartDrag);
    prop_assert_eq!(moves, os == OperatingSystem::Mac);
    gui.harness.drop_at(at + vec2(20.0, 0.0));
    gui.run();
    gui.click("Settings");
    assert!(gui.app().show_settings);
}

/// Checks that nothing which the user aims at moves by itself, and that the status covers nothing.
#[proptest(cases = 48)]
fn controls_stay_where_they_are(
    #[strategy(prop::collection::vec(happening(), 1..6))] events: Vec<Event>,
    #[strategy(prop::sample::select(vec![420.0, 760.0, 1000.0, 1400.0]))] width: f32,
    #[strategy(system())] os: OperatingSystem,
) {
    let dir = directory();
    let mut gui = Gui::on(os, dir.path());
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    gui.click("Strokes");
    let places = |gui: &Gui| {
        let labels = [
            "Steno",
            "Lookup",
            "Settings",
            "Profile",
            "Keyboard display",
            "Dictionaries",
            "Strokes",
            "Paper tape",
            "Save",
        ];
        labels.map(|label| {
            let mut nodes = gui.harness.get_all_by_label(label);
            (label, nodes.next().unwrap().rect())
        })
    };
    let before = places(&gui);
    for event in events {
        gui.events.send(event).unwrap();
        gui.run();
        prop_assert_eq!(places(&gui), before);
    }
}

/// Checks that the suggestions show below the keyboard, and columns have the tabs beside both.
#[proptest(cases = 24)]
fn the_suggestions_are_next_to_the_keyboard(#[strategy(420.0..1400.0f32)] width: f32) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let columns = AppSetting::Layout(WindowLayout::Columns);
    gui.harness.state_mut().set_app(columns);
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    let rect = |label| {
        let mut nodes = gui.harness.get_all_by_label(label);
        nodes.next().unwrap().rect()
    };
    let (keyboard, suggestions) = (rect("Keyboard display"), rect("Suggestions"));
    prop_assert!(keyboard.bottom() < suggestions.top());
    let tabs = rect("Lookup");
    let beside = tabs.left() > suggestions.right() && tabs.top() < suggestions.top();
    prop_assert!(beside);
}

/// Checks that each suggestion takes one row within the card, however long it is.
#[proptest(cases = 24)]
fn a_suggestion_takes_one_row(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(prop::collection::vec(("[a-z]{1,60}", 0..12usize), 1..12))] words: Vec<(
        String,
        usize,
    )>,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, 1100.0));
    let suggestions = words
        .iter()
        .enumerate()
        .map(|(i, (word, outlines))| Suggestion {
            text: format!("{i} {word}"),
            outlines: vec![Outline(vec![format!("K{i}-")]); *outlines],
        });
    let suggestions = suggestions.collect::<Vec<_>>();
    gui.events
        .send(Event::Suggestions(suggestions.clone()))
        .unwrap();
    gui.run();
    let rect = |label: &str| gui.harness.get_all_by_label(label).next().unwrap().rect();
    let card = rect("Suggestions");
    let rows = suggestions
        .iter()
        .take(2)
        .map(|s| rect(&s.text))
        .collect::<Vec<_>>();
    for row in &rows {
        prop_assert!(row.height() < 20.0, "{row:?}");
        prop_assert!(row.left() >= card.left() - 1.0);
    }
    // A long text leaves room for the outlines, and scrolls itself.
    for (i, row) in rows.iter().enumerate().filter(|(i, _)| words[*i].1 > 0) {
        let outlines = gui.harness.get_by_label_contains(&format!("K{i}-")).rect();
        prop_assert!(outlines.left() > row.left() && outlines.left() <= width - 100.0);
    }
    if let [first, second] = rows[..] {
        prop_assert!(
            (19.5..24.0).contains(&(second.top() - first.top())),
            "{first} {second}"
        );
        // Two rows show in full, above the margin of their card. The tabs start at the edge of
        // the next one.
        if rect("Lookup").top() > rect("Suggestions").top() {
            prop_assert!(rect("Lookup").top() - second.bottom() >= 14.0);
        }
    }
}

#[test]
fn a_profile_without_dictionary_files_tells_that_they_are_read_only() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    let app = gui.harness.state_mut();
    app.change_dictionaries(DictionaryAction::Remove(0));
    app.change_dictionaries(DictionaryAction::Remove(0));
    app.add_dictionary("system:words.json");
    app.add_dictionary("builtin:numbers");
    gui.click("Add translation…");
    assert_eq!(gui.dictionaries().len(), 2);
    assert!(gui.shows("Builtin dictionaries and those of the system are read-only"));
}

#[test]
fn a_dictionary_next_to_the_configuration_shows_its_folder() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(1600.0, 1000.0));
    gui.run();
    gui.click("Dictionaries");
    let folder = gui.app().session.config().dir().display().to_string();
    let folders = gui.harness.query_all_by_label(&folder).count();
    let files = gui.dictionaries().len();
    assert_eq!(folders, files);
}

/// Checks that a dictionary of the system shows without its prefix, unless a file has the same
/// name, and tells its path under the pointer.
#[test]
fn a_dictionary_of_the_system_has_a_short_name() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    assert!(gui.harness.state_mut().add_dictionary("system:words.json"));
    gui.run();
    assert!(gui.shows("words.json") && !gui.shows("system:words.json"));
    let at = row(&gui, "words.json").rect();
    let source = &gui.app().session.dictionaries()[0].source;
    let path = gui.app().session.system_path(source).unwrap();
    gui.harness.hover_at(pos2(at.left() + 50.0, at.center().y));
    gui.harness.run_steps(60);
    assert!(gui.shows(&path.display().to_string()));
    fs::write(dir.path().join("words.json"), "{}").unwrap();
    assert!(gui.harness.state_mut().add_dictionary("words.json"));
    gui.run();
    assert!(gui.shows("system:words.json"));
}

/// Checks that the buttons below the profiles stay apart in the card, and leave a name all the
/// width that it needs.
#[proptest(cases = 24)]
fn the_buttons_of_the_profiles_stay_apart(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy("[a-z]{1,60}")] name: String,
) {
    let dir = directory();
    let mut config = Config::load_dir(dir.path()).unwrap();
    let name = format!("z{name}");
    config.rename_profile("default", &name).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    gui.click("Settings");
    let choices = gui.harness.get_all_by_role(Role::RadioButton);
    let mut choices = choices.map(|c| (c.accesskit_node().label(), c.rect()));
    let choice = choices.find(|(label, _)| label.as_ref().is_some_and(|l| l.starts_with(&name)));
    let choice = choice.unwrap().1;
    let buttons = ["New…", "Clone", "Remove…", "Make default"];
    let rects = buttons.map(|b| gui.harness.get_by_label(b).rect());
    for pair in rects.windows(2) {
        prop_assert!(pair[0].right() <= pair[1].left(), "{:?}", pair);
        prop_assert!((pair[0].center().y - pair[1].center().y).abs() < 1.0);
    }
    prop_assert!(choice.bottom() <= rects[0].top());
    prop_assert!(rects[3].right() <= settings_right(width));
    prop_assert!(
        name.len() < 30 || choice.right() > rects[2].left(),
        "{choice}"
    );
}

/// Checks that the list of the systems stays in its card and below that of the devices, however
/// long the name of the system is, and that the button to reset is at its right.
#[proptest(cases = 24)]
fn the_system_stays_apart_from_the_devices_of_the_keymap(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy("[a-z]{1,60}")] name: String,
    #[strategy(1.0..1.15f32)] scale: f32,
) {
    let dir = directory();
    let systems = dir.path().join("systems");
    let toml = fs::read_to_string(systems.join("english/system.toml")).unwrap();
    let name = format!("z{name}");
    fs::write(systems.join(format!("{name}.toml")), toml).unwrap();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Keymaps);
    let app = gui.harness.state_mut();
    app.show_keymaps_of(&SystemSource(name.clone().into()));
    prop_assert_eq!(app.shown_keymaps().system().to_string(), name);
    // The fonts of the system can be wider.
    gui.harness.ctx.all_styles_mut(|style| {
        for font in style.text_styles.values_mut() {
            font.size *= scale;
        }
    });
    gui.harness.set_size(vec2(width, 2400.0));
    gui.run();
    let list = |name| {
        gui.harness
            .get_by_role_and_label(Role::ComboBox, name)
            .rect()
    };
    let (system, device) = (list("System"), list("Protocol"));
    prop_assert!(!system.intersects(device), "{system} {device}");
    let right = settings_right(width);
    for list in [system, device] {
        prop_assert!(list.right() <= right + 0.5, "{list} {right}");
        prop_assert!(list.width() >= 30.0, "{list}");
    }
    prop_assert!(device.bottom() <= system.top(), "{device} {system}");
    prop_assert!(
        (device.left() - system.left()).abs() < 1.0,
        "{device} {system}"
    );
    let reset = gui.harness.get_by_label("Reset keymap…").rect();
    let heading = gui.harness.get_by_label_contains("Keymap of").rect();
    prop_assert!((heading.left() - 37.0).abs() < 1.0, "{heading}");
    // The whole row is the control.
    prop_assert!((device.left() - 34.0).abs() < 1.0, "{device}");
    prop_assert!((width - 37.0 - device.right()).abs() < 1.0, "{device}");
    // The edges of the card and of the button are each rounded to a pixel.
    prop_assert!((width - 37.0 - reset.right()).abs() < 1.0, "{reset}");
    prop_assert!(
        (reset.center().y - system.center().y).abs() < 1.0,
        "{reset} {system}"
    );
    prop_assert!(system.right() < reset.left(), "{reset} {system}");
}

/// Checks that what is selected in a list shows under the pointer only if it is cut.
#[test]
fn a_list_tells_what_is_selected_only_if_it_is_cut() {
    for (length, is_cut) in [(1, false), (90, true)] {
        let dir = directory();
        let name = format!("{}.json", "z".repeat(length));
        fs::write(dir.path().join(&name), "{}").unwrap();
        let mut gui = Gui::new(dir.path());
        gui.harness.set_size(vec2(420.0, 960.0));
        let app = gui.harness.state_mut();
        assert!(app.add_dictionary(&name));
        app.ask_add_translation();
        gui.run();
        let labels = |gui: &Gui| gui.harness.query_all_by_label(&name).count();
        let before = labels(&gui);
        let list = gui
            .harness
            .get_by_role_and_label(Role::ComboBox, "Add to")
            .rect();
        gui.harness.hover_at(list.center());
        gui.harness.run_steps(64);
        assert_eq!(labels(&gui) - before, usize::from(is_cut), "{name}");
    }
}

/// Checks that a list opens on its current item, from which the arrow keys go to the others.
#[proptest(cases = 24)]
fn a_list_opens_on_its_current_item(
    #[strategy(0..BoardShape::ALL.len())] from: usize,
    #[strategy(0..BoardShape::ALL.len())] to: usize,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let board = |i: usize| Setting::Board(BoardShape::ALL[i]);
    gui.harness.state_mut().set(board(from));
    // The second time, the list was open before.
    for (from, to) in [(from, to), (to, from)] {
        gui.harness
            .get_by_role_and_label(Role::ComboBox, "Keyboard display")
            .click();
        gui.run();
        let current = board(from).to_string();
        let focused = gui
            .harness
            .get_all_by_label(&current)
            .any(|item| item.is_focused());
        prop_assert!(focused, "{} lacks the focus", current);
        let key = if to > from {
            Key::ArrowDown
        } else {
            Key::ArrowUp
        };
        for _ in 0..from.abs_diff(to) {
            gui.press(key);
        }
        gui.press(Key::Enter);
        prop_assert_eq!(gui.app().session.board_shape(), BoardShape::ALL[to]);
    }
}

/// Checks that all keyboards to display show at once in a window of the default size, and that
/// their list stays in a smaller one.
#[proptest(cases = 24)]
fn the_list_of_keyboards_is_as_tall_as_the_window_allows(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(320.0..1400.0f32)] height: f32,
    #[strategy(0..BoardShape::ALL.len())] current: usize,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let app = gui.harness.state_mut();
    app.set(Setting::Board(BoardShape::ALL[current]));
    gui.harness.set_size(vec2(width, height));
    gui.run();
    let field = gui
        .harness
        .get_by_role_and_label(Role::ComboBox, "Keyboard display");
    field.click();
    gui.run();
    let window = eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, vec2(width, height));
    let list = gui.harness.ctx.memory(|m| {
        let mut layers = m.areas().visible_layer_ids().into_iter();
        let list = layers.find(|layer| layer.order == eframe::egui::Order::Foreground);
        m.area_rect(list.unwrap().id).unwrap()
    });
    prop_assert!(window.contains_rect(list), "{list} leaves {window}");
    let shown = BoardShape::ALL.iter().filter(|shape| {
        let mut items = gui.harness.query_all_by_label(shape.label());
        items.any(|item| list.contains_rect(item.rect()))
    });
    let shown = shown.count();
    prop_assert!(shown > 0);
    if height >= 800.0 {
        prop_assert_eq!(shown, BoardShape::ALL.len());
    }
}

/// Checks that a click anywhere in a list picks the item of the row there, and that a click
/// anywhere in the row of a list with its name opens it.
#[proptest(cases = 24)]
fn the_whole_row_of_an_item_is_clickable(
    #[strategy(0.02..0.98f32)] x: f32,
    #[strategy(0.02..0.98f32)] y: f32,
    #[strategy(0.0..1.0f32)] across: f32,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Keymaps);
    let field = gui
        .harness
        .get_by_role_and_label(Role::ComboBox, "Protocol")
        .rect();
    // Reset is at the end of the other row only.
    gui.click_at(pos2(37.0 + across * 900.0, field.center().y));
    let rows = Machine::ALL.map(|machine| {
        let items = gui.harness.get_all_by_label(machine.label());
        let mut rows = items.map(|item| item.rect());
        rows.find(|row| row.top() >= field.bottom()).unwrap()
    });
    for (row, next) in rows.iter().zip(&rows[1..]) {
        prop_assert!((next.top() - row.bottom()).abs() < 0.5, "{row} {next}");
        prop_assert!(row.height() >= 27.5, "{row}");
        prop_assert_eq!(row.x_range(), next.x_range());
    }
    let list = rows.iter().fold(rows[0], |list, row| list.union(*row));
    let at = list.lerp_inside(vec2(x, y));
    let row = rows.iter().position(|row| row.contains(at)).unwrap();
    gui.click_at(at);
    prop_assert_eq!(gui.app().keymap_machine, Some(Machine::ALL[row]));
}

/// Checks that typing the name of an item moves the focus to it, and that only Enter picks it.
#[proptest(cases = 24)]
fn an_item_of_a_list_is_found_by_typing(
    #[strategy(0..BoardShape::ALL.len())] from: usize,
    #[strategy(0..BoardShape::ALL.len())] to: usize,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let app = gui.harness.state_mut();
    app.set(Setting::Board(BoardShape::ALL[from]));
    gui.harness
        .get_by_role_and_label(Role::ComboBox, "Keyboard display")
        .click();
    gui.run();
    for c in BoardShape::ALL[to].label().chars() {
        if c == ' ' {
            gui.harness.key_press(Key::Space);
        }
        let text = eframe::egui::Event::Text(c.to_string());
        gui.harness.event(text);
    }
    gui.run();
    prop_assert_eq!(gui.app().session.board_shape(), BoardShape::ALL[from]);
    gui.press(Key::Enter);
    prop_assert_eq!(gui.app().session.board_shape(), BoardShape::ALL[to]);
}

/// GUI with five dictionaries, and their names.
fn with_dictionaries(dir: &Path) -> (Gui, Vec<String>) {
    with_dictionaries_on(OperatingSystem::default(), dir)
}

/// GUI as on a system, with five dictionaries, and their names.
fn with_dictionaries_on(os: OperatingSystem, dir: &Path) -> (Gui, Vec<String>) {
    let names = ["a", "b", "c", "user", "main"].map(|name| format!("{name}.json"));
    for name in &names[..3] {
        fs::write(dir.join(name), "{}").unwrap();
    }
    let mut gui = Gui::on(os, dir);
    gui.click("Dictionaries");
    for name in names[..3].iter().rev() {
        assert!(gui.harness.state_mut().add_dictionary(name));
    }
    gui.run();
    (gui, names.to_vec())
}

/// Checks that every dictionary shows without scrolling the list, with much to click.
#[test]
fn the_dictionaries_have_tall_rows_that_all_show() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    let names = (0..12).map(|i| format!("{i}.json")).collect::<Vec<_>>();
    for name in &names {
        fs::write(dir.path().join(name), "{}").unwrap();
        assert!(gui.harness.state_mut().add_dictionary(name));
    }
    gui.run();
    let mut rows = names
        .iter()
        .map(|name| row(&gui, name).rect())
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| a.top().total_cmp(&b.top()));
    for pair in rows.windows(2) {
        assert!(pair[0].height() >= 28.0);
        assert!(pair[0].bottom() <= pair[1].top());
    }
    let last = rows.last().unwrap().bottom();
    assert!(
        last <= gui
            .harness
            .get_by_label("Open dictionary folder")
            .rect()
            .top()
    );
    let add = gui.harness.get_by_label("Add translation…").rect();
    assert!(add.height() >= 24.0);
}

#[test]
fn picked_files_become_dictionaries() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    for name in ["a.json", "b.json"] {
        fs::write(dir.path().join(name), "{}").unwrap();
    }
    // The dialog starts in the configuration directory.
    gui.harness.state_mut().pick_files = |dir| vec![dir.join("a.json"), dir.join("b.json")];
    gui.click("Add");
    gui.click("Open…");
    let expected = ["b.json", "a.json", "user.json", "main.json"];
    assert_eq!(order(&gui), expected);
    assert!(!gui.shows("Open…"));
}

/// Checks that the buttons that add dictionaries stay in the window, and that the list to insert
/// one is only as wide as its names.
#[proptest(cases = 12)]
fn adding_a_dictionary_takes_little_room(#[strategy(420.0..1400.0f32)] width: f32) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    gui.click("Dictionaries");
    for label in ["Add", "New user dictionary", "Open dictionary folder"] {
        let button = gui.harness.get_by_label(label).rect();
        prop_assert!(button.right() <= width - 36.0, "{label}: {button}");
    }
    let folder = gui.harness.get_by_label("Open dictionary folder").rect();
    for label in ["Add translation…", "Undo", "Redo"] {
        let button = gui.harness.get_by_label(label).rect();
        prop_assert!((button.center().y - folder.center().y).abs() < 1.0);
        prop_assert!(button.right() < folder.left(), "{label}: {button}");
    }
    row(&gui, "main.json").click_secondary();
    gui.run();
    gui.harness.get_by_label_contains("Insert below").click();
    gui.run();
    let item = gui.harness.get_by_label("builtin:numbers").rect();
    prop_assert!(item.width() < 180.0, "{item}");
}

/// Checks that the menu of a dictionary inserts another one next to it.
#[proptest(cases = 24)]
fn a_right_click_inserts_above_or_below(
    #[strategy(0..5usize)] index: usize,
    below: bool,
    #[strategy(prop::sample::select(vec!["Open…", "builtin:numbers"]))] item: &'static str,
) {
    let dir = directory();
    let (mut gui, mut names) = with_dictionaries(dir.path());
    fs::write(dir.path().join("z.json"), "{}").unwrap();
    gui.harness.state_mut().pick_file = |dir| Some(dir.join("z.json"));
    row(&gui, &names[index]).click_secondary();
    gui.run();
    prop_assert_eq!(selected(&gui), Some(names[index].clone()));
    let side = if below {
        "Insert below"
    } else {
        "Insert above"
    };
    gui.harness.get_by_label_contains(side).click();
    gui.run();
    gui.click_item(item, None);
    let name = match item {
        "Open…" => "z.json",
        name => name,
    };
    names.insert(index + usize::from(below), name.to_owned());
    prop_assert_eq!(&order(&gui), &names);
    prop_assert_eq!(selected(&gui), Some(name.to_owned()));
    prop_assert_eq!(&order(&Gui::new(dir.path())), &names);
}

#[test]
fn the_menu_of_a_dictionary_takes_the_keys() {
    let dir = directory();
    let (mut gui, mut names) = with_dictionaries(dir.path());
    let open = |gui: &mut Gui, name: &str| {
        row(gui, name).click_secondary();
        gui.run();
        assert!(gui.shows("Move down"));
    };

    open(&mut gui, "b.json");
    for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowRight] {
        gui.press(key);
    }
    gui.type_text("n");
    gui.press(Key::Enter);
    names.insert(2, "builtin:numbers".to_owned());
    assert_eq!(order(&gui), names);
    assert!(!gui.shows("Move down"));

    open(&mut gui, "c.json");
    // The selection goes around from the first item to the last one, which removes the dictionary.
    gui.press(Key::ArrowDown);
    gui.press(Key::ArrowUp);
    assert_eq!(selected(&gui).unwrap(), "c.json");
    gui.press(Key::Enter);
    names.retain(|name| name != "c.json");
    assert_eq!(order(&gui), names);
    assert!(!gui.shows("Move down"));

    open(&mut gui, "b.json");
    gui.press(Key::ArrowDown);
    gui.press(Key::Escape);
    assert!(!gui.shows("Move down"));
    assert_eq!(order(&gui), names);
    gui.press(Key::ArrowUp);
    assert_eq!(selected(&gui).unwrap(), "a.json");
}

#[test]
fn a_right_click_offers_the_commands_of_a_dictionary() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    let both = ["user.json", "main.json"].map(|name| (name.to_owned(), true));
    let [user, main] = both;
    let off = ("main.json".to_owned(), false);
    for (label, expected) in [
        ("Move up", vec![main.clone(), user.clone()]),
        ("Move down", vec![user.clone(), main]),
        ("Disable", vec![user.clone(), off]),
        ("Remove", vec![user]),
    ] {
        row(&gui, "main.json").click_secondary();
        gui.run();
        gui.click(label);
        assert_eq!(gui.dictionaries(), expected, "{label}");
    }
}

/// Checks that undoing and redoing walk through the states of the dictionaries, also on disk.
#[proptest(cases = 24)]
fn changes_of_the_dictionaries_are_undone_and_redone(
    #[strategy(prop::collection::vec((0..7u8, any::<usize>(), any::<usize>()), 1..10))] steps: Vec<
        (u8, usize, usize),
    >,
) {
    let dir = directory();
    let (mut gui, _) = with_dictionaries(dir.path());
    // The dictionaries are in the state at `at`, and those after it are undone.
    let mut states = vec![gui.dictionaries()];
    let mut at = 0;
    for (kind, a, b) in steps {
        let len = gui.dictionaries().len();
        let action = match kind {
            0 | 1 => {
                let key = if kind == 0 {
                    Modifiers::COMMAND
                } else {
                    Modifiers::COMMAND | Modifiers::SHIFT
                };
                gui.harness.key_press_modifiers(key, Key::Z);
                gui.run();
                if kind == 1 {
                    at = (at + 1).min(states.len() - 1);
                } else if at > 0 {
                    at -= 1;
                } else if gui.dictionaries() != states[0] {
                    // Undo also reaches the changes that set up the test.
                    states.insert(0, gui.dictionaries());
                }
                prop_assert_eq!(&gui.dictionaries(), &states[at]);
                continue;
            }
            2 => DictionaryAction::Insert(a % (len + 1), "builtin:numbers".to_owned()),
            _ if len == 0 => continue,
            3 => DictionaryAction::Remove(a % len),
            4 => DictionaryAction::Move(a % len, b % len),
            5 => DictionaryAction::Enable(a % len, b % 2 == 0),
            _ => DictionaryAction::Insert(a % len, "builtin:empty".to_owned()),
        };
        gui.harness.state_mut().change_dictionaries(action);
        gui.run();
        let now = gui.dictionaries();
        if now != states[at] {
            states.truncate(at + 1);
            states.push(now);
            at += 1;
        }
    }
    let now = gui.dictionaries();
    prop_assert_eq!(&Gui::new(dir.path()).dictionaries(), &now);
    let stack = &gui.worker.engine.dictionaries().stack;
    let enabled = stack.iter().map(|d| d.enabled);
    prop_assert!(enabled.eq(now.iter().map(|d| d.1)));
}

#[test]
fn undoing_leaves_text_fields_and_other_profiles_alone() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let action = DictionaryAction::Remove(0);
    gui.harness.state_mut().change_dictionaries(action);
    gui.run();
    assert!(gui.app().next_edit(false).is_some());
    gui.harness.state_mut().ask_new_profile();
    gui.run();
    gui.type_text("a");
    gui.harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    gui.run();
    assert_eq!(gui.dictionaries().len(), 1);
    gui.harness.state_mut().switch_profile("quiet");
    gui.run();
    assert!(!gui.app().next_edit(false).is_some());
}

#[test]
fn a_dictionary_that_cannot_be_read_is_not_inserted() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let before = gui.dictionaries();
    for path in ["none.json", "main.json"] {
        let action = DictionaryAction::Insert(1, path.to_owned());
        gui.harness.state_mut().change_dictionaries(action);
        gui.run();
        assert_eq!(gui.dictionaries(), before);
    }
    assert_eq!(gui.app().unread_errors, 2);
}

/// Returns the row of a dictionary.
fn row<'a>(gui: &'a Gui, name: &'a str) -> egui_kittest::Node<'a> {
    gui.harness.get_by_role_and_label(Role::ListBoxOption, name)
}

/// Returns the names of the dictionaries in their order.
fn order(gui: &Gui) -> Vec<String> {
    gui.dictionaries().into_iter().map(|d| d.0).collect()
}

/// Checks that dragging a row moves its dictionary to where it is dropped, however far outside.
#[proptest(cases = 24)]
fn a_dictionary_is_dragged_to_its_place(
    #[strategy(0..5usize)] from: usize,
    #[strategy(-3..8i32)] to: i32,
) {
    let dir = directory();
    let (mut gui, mut names) = with_dictionaries(dir.path());
    let start = row(&gui, &names[from]).rect().center();
    let pitch = row(&gui, &names[1]).rect().top() - row(&gui, &names[0]).rect().top();
    let end = start + vec2(0.0, pitch * (to - from as i32) as f32);
    let below = |gui: &Gui| gui.harness.get_by_label("Open dictionary folder").rect();
    let place = below(&gui);
    gui.harness.drag_at(start);
    gui.run();
    gui.harness.hover_at(start.lerp(end, 0.5));
    gui.run();
    prop_assert_eq!(&order(&gui), &names);
    prop_assert_eq!(below(&gui), place);
    gui.harness.hover_at(end);
    gui.run();
    prop_assert_eq!(below(&gui), place);
    gui.harness.drop_at(end);
    gui.run();
    let name = names.remove(from);
    names.insert(to.clamp(0, 4) as usize, name.clone());
    prop_assert_eq!(&order(&gui), &names);
    prop_assert_eq!(&order(&Gui::new(dir.path())), &names);
    let tops = names.iter().map(|name| row(&gui, name).rect().top());
    prop_assert!(tops.collect::<Vec<_>>().is_sorted());
    if to != from as i32 {
        prop_assert_eq!(selected(&gui), Some(name));
    }
}

/// Checks that Escape takes a dragged row back to its place, also once the button is released.
#[proptest(cases = 24)]
fn escape_takes_a_dragged_dictionary_back(
    #[strategy(0..5usize)] from: usize,
    #[strategy(0..5usize)] to: usize,
) {
    let dir = directory();
    let (mut gui, names) = with_dictionaries(dir.path());
    let places = |gui: &Gui| {
        let rects = names.iter().map(|name| row(gui, name).rect());
        rects.collect::<Vec<_>>()
    };
    let before = places(&gui);
    let (start, end) = (before[from].center(), before[to].center());
    gui.harness.drag_at(start);
    gui.run();
    gui.harness.hover_at(start.lerp(end, 0.5));
    gui.run();
    gui.harness.hover_at(end);
    gui.run();
    gui.press(Key::Escape);
    gui.run();
    prop_assert_eq!(&order(&gui), &names);
    prop_assert_eq!(&places(&gui), &before);
    gui.harness.drop_at(end);
    gui.run();
    prop_assert_eq!(&order(&gui), &names);
    prop_assert_eq!(&places(&gui), &before);
}

/// Checks that the dictionaries scroll up to their end and no further, if they do not fit in the
/// window.
#[test]
fn the_dictionaries_scroll_to_their_end() {
    let dir = directory();
    let (mut gui, _) = with_dictionaries(dir.path());
    let bottom = |gui: &Gui| {
        let last = gui.harness.get_by_label("Open dictionary folder");
        last.rect().bottom()
    };
    let before = bottom(&gui);
    gui.scroll(5000.0);
    assert_eq!(bottom(&gui), before);
    gui.harness.set_size(vec2(1000.0, 300.0));
    gui.run();
    gui.scroll(5000.0);
    assert!((255.0..295.0).contains(&bottom(&gui)), "{}", bottom(&gui));
}

/// Checks that nothing scrolls when the user grabs a dictionary, even one that shows in part.
#[proptest(cases = 24)]
fn grabbing_a_dictionary_does_not_scroll(
    #[strategy(system())] os: OperatingSystem,
    #[strategy(0..5usize)] index: usize,
    #[strategy(0.0..400.0f32)] scrolled: f32,
    #[strategy(prop::sample::select(vec![420.0, 1000.0]))] width: f32,
    #[strategy(-6.0..6.0f32)] moved: f32,
) {
    let dir = directory();
    let (mut gui, names_of_rows) = with_dictionaries_on(os, dir.path());
    let height = 400.0;
    gui.harness.set_size(vec2(width, height));
    gui.run();
    gui.scroll(scrolled);
    let start = row(&gui, &names_of_rows[index]).rect().center();
    // Dragging out of what shows does scroll. The list starts 14 points below the title, and the
    // pointer moves up by less than 6.
    let title = gui.harness.query_by_label("Dictionaries of default");
    let top = title.map_or(60.0, |title| title.rect().bottom());
    prop_assume!((top + 20.0..height - 30.0).contains(&start.y));
    let end = gui
        .harness
        .get_by_label("Open dictionary folder")
        .rect()
        .top();
    prop_assume!(start.y < end - 50.0);
    let other = names_of_rows[(index + 1) % names_of_rows.len()].clone();
    let below = |gui: &Gui| row(gui, &other).rect();
    let place = below(&gui);
    gui.harness.drag_at(start);
    gui.run();
    prop_assert_eq!(below(&gui), place);
    gui.harness.hover_at(start + vec2(9.0, moved));
    gui.run();
    prop_assert_eq!(below(&gui), place);
    gui.harness.drop_at(start + vec2(9.0, moved));
    gui.run();
    prop_assert_eq!(below(&gui), place);
}

/// Returns the name of the selected dictionary.
fn selected(gui: &Gui) -> Option<String> {
    let source = gui.app().selected_dictionary.as_ref()?;
    Some(gui.app().session.config().source_name(source))
}

/// Checks that a dictionary is renamed in its row, in every profile, and back by Undo, and that a
/// taken name can be corrected.
#[proptest(cases = 24)]
fn a_dictionary_is_renamed_in_its_row(
    #[strategy(0..3usize)] way: usize,
    #[strategy("[a-z]{1,20}")] new: String,
    extension: bool,
    #[strategy(prop::sample::select(vec![Key::Enter, Key::Tab, Key::Escape]))] end: Key,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    match way {
        0 => gui.click("Rename user.json"),
        1 => {
            row(&gui, "user.json").click_secondary();
            gui.run();
            gui.click("Rename…");
        }
        _ => {
            row(&gui, "user.json").focus();
            gui.run();
            gui.press(Key::F2);
        }
    }
    gui.type_text("main");
    gui.press(Key::Enter);
    prop_assert_eq!(gui.app().unread_errors, 1);
    let why = "failed to rename user.json to main.json: ";
    let mut messages = gui.app().messages.iter();
    prop_assert!(messages.any(|m| matches!(&m.1, Entry::Error(e) if e.starts_with(why))));
    gui.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    gui.type_text(&if extension {
        format!("{new}.json")
    } else {
        new.clone()
    });
    gui.press(end);
    prop_assert!(gui.app().named_dictionary.is_none());
    let taken = new == "main";
    let expected = if end == Key::Escape || taken {
        "user.json".to_owned()
    } else {
        format!("{new}.json")
    };
    let check = |gui: &Gui, name: &str| {
        prop_assert_eq!(order(gui), [name, "main.json"]);
        prop_assert!(dir.path().join(name).exists());
        for profile in ["default", "quiet"] {
            let config = Config::load_dir(dir.path()).unwrap();
            for config in [&config, gui.app().session.config()] {
                let first = &config.profile(profile).unwrap().dictionaries.unwrap()[0];
                prop_assert_eq!(config.source_name(&first.source), name);
            }
        }
        Ok(())
    };
    prop_assume!(!(taken && end == Key::Enter));
    check(&gui, &expected)?;
    if expected != "user.json" {
        gui.click("Undo");
        check(&gui, "user.json")?;
        gui.click("Redo");
        check(&gui, &expected)?;
    }
}

/// Checks that a change of an entry is still undone and redone after its dictionary was renamed.
#[test]
fn a_renamed_dictionary_keeps_the_history_of_its_entries() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let entries = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
    let before = entries("user.json");
    let session = &mut gui.harness.state_mut().session;
    session.add_entry(0, "SKWR", "x").unwrap();
    let after = entries("user.json");
    assert_ne!(before, after);
    let source = session.dictionaries()[0].source.clone();
    session.rename_dictionary(&source, "b.json").unwrap();
    session.undo_entry().unwrap();
    assert!(!entries("b.json").contains("SKWR"));
    session.redo_entry().unwrap();
    assert_eq!(entries("b.json"), after);
}

/// Checks that a click on a row turns its dictionary on or off, and Undo takes it back, but not a
/// drag that ends where it started or a click that closes a menu.
#[proptest(cases = 24)]
fn a_click_on_a_dictionary_turns_it_on_or_off(
    #[strategy(0..5usize)] index: usize,
    // Right of the checkbox, which takes clicks itself.
    #[strategy(40.0..500.0f32)] x: f32,
    #[strategy(0..5usize)] other: usize,
    adds: bool,
) {
    let dir = directory();
    let (mut gui, names) = with_dictionaries(dir.path());
    let before = gui.dictionaries();
    let at = row(&gui, &names[index]).rect().left_center() + vec2(x, 0.0);
    let click = |gui: &mut Gui| {
        gui.harness.hover_at(at);
        gui.run();
        gui.harness.drag_at(at);
        gui.harness.drop_at(at);
        gui.run();
    };
    click(&mut gui);
    let mut after = before.clone();
    after[index].1 = !after[index].1;
    prop_assert_eq!(&gui.dictionaries(), &after);
    prop_assert_eq!(selected(&gui), None);
    gui.click("Undo");
    prop_assert_eq!(&gui.dictionaries(), &before);

    gui.harness.drag_at(at);
    gui.run();
    gui.harness.hover_at(at + vec2(0.0, 20.0));
    gui.run();
    gui.harness.hover_at(at);
    gui.run();
    gui.harness.drop_at(at);
    gui.run();
    prop_assert_eq!(&gui.dictionaries(), &before);

    if adds {
        gui.click("Add");
    } else {
        row(&gui, &names[other]).click_secondary();
        gui.run();
    }
    let layer = gui.harness.ctx.layer_id_at(at);
    prop_assume!(layer.is_some_and(|l| l.order == eframe::egui::Order::Background));
    prop_assert!(eframe::egui::Popup::is_any_open(&gui.harness.ctx));
    click(&mut gui);
    prop_assert!(!eframe::egui::Popup::is_any_open(&gui.harness.ctx));
    prop_assert_eq!(&gui.dictionaries(), &before);
}

/// Checks the keys of the selected dictionary against a list with a cursor.
#[proptest(cases = 24)]
fn the_selected_dictionary_follows_the_keys(
    #[strategy(0..5usize)] start: usize,
    #[strategy(prop::collection::vec((any::<bool>(), any::<bool>()), 0..12))] keys: Vec<(
        bool,
        bool,
    )>,
) {
    let dir = directory();
    let (mut gui, mut names) = with_dictionaries(dir.path());
    // Twice, as a click turns it off.
    for _ in 0..2 {
        row(&gui, &names[start]).click();
        gui.run();
    }
    prop_assert_eq!(selected(&gui), None);
    row(&gui, &names[start]).focus();
    gui.run();
    let mut at = start;
    for (down, moves) in keys {
        let next = if down {
            (at + 1).min(4)
        } else {
            at.saturating_sub(1)
        };
        let key = if down { Key::ArrowDown } else { Key::ArrowUp };
        let modifiers = if moves {
            Modifiers::ALT
        } else {
            Modifiers::NONE
        };
        gui.harness.key_press_modifiers(modifiers, key);
        gui.run();
        if moves {
            names.swap(at, next);
        }
        at = next;
        prop_assert_eq!(&order(&gui), &names);
        prop_assert_eq!(selected(&gui), Some(names[at].clone()));
    }
    gui.press(Key::Space);
    let enabled = gui.dictionaries().into_iter().map(|d| d.1);
    prop_assert!(enabled.enumerate().all(|(i, on)| on == (i != at)));
    gui.press(Key::Delete);
    names.remove(at);
    prop_assert_eq!(&order(&gui), &names);
}

#[test]
fn a_field_ignored_by_a_reload_shows() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let path = dir.path().join("config.toml");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("typo = 1\n{text}")).unwrap();
    let app = gui.harness.state_mut();
    let update = app.session.reload().map_err(Into::into);
    app.reloaded(update, "configuration");
    let is_told = |e: &Entry| matches!(e, Entry::Error(e) if e.contains("line 1 of "));
    assert_eq!(app.messages.iter().filter(|m| is_told(&m.1)).count(), 1);
}

/// Checks that the button next to the lookup takes back each change of an entry and of the list of
/// the dictionaries, the last one first, and does them again.
#[proptest(cases = 24)]
fn entries_and_dictionaries_are_undone_in_order(
    #[strategy(prop::collection::vec(0..3usize, 1..6))] changes: Vec<usize>,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Lookup");
    let state = |gui: &Gui| (main_entries(gui), gui.dictionaries());
    let mut states = vec![state(&gui)];
    for (i, change) in changes.iter().enumerate() {
        let index = |gui: &Gui, name: &str| {
            let names = gui.dictionaries();
            names.iter().position(|(n, _)| n == name).unwrap()
        };
        let main = index(&gui, "main.json");
        let app = gui.harness.state_mut();
        match change {
            0 => app.save_entry(Some(main), "TKOG", &format!("dog {i}")),
            1 => app.save_entry(Some(main), "PWAT", &format!("bat {i}")),
            _ => app.change_dictionaries(DictionaryAction::Move(0, 1)),
        }
        gui.run();
        states.push(state(&gui));
    }
    for expected in states.iter().rev().skip(1) {
        gui.click("Undo");
        prop_assert_eq!(&state(&gui), expected);
    }
    prop_assert!(gui.app().next_edit(false).is_none());
    prop_assert!(gui.shows("No dictionary edits to undo"));
    for expected in &states[1..] {
        gui.click("Redo");
        prop_assert_eq!(&state(&gui), expected);
    }
    prop_assert!(gui.app().next_edit(true).is_none());
}

/// Checks that the changes of entries cannot be undone once the session was read again.
#[test]
fn reading_the_configuration_again_forgets_the_changes_of_entries() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness
        .state_mut()
        .change_dictionaries(DictionaryAction::Move(0, 1));
    let message = gui.app().next_edit(false).map(str::to_owned);
    gui.harness.state_mut().save_entry(Some(0), "PWAT", "bat");
    gui.run();
    assert_ne!(gui.app().next_edit(false), message.as_deref());
    gui.harness.state_mut().reload_plugins();
    gui.run();
    assert!(!gui.app().session.can_undo_entry());
    let kept = gui.app().next_edit(false).map(str::to_owned);
    assert!(kept.is_none() || kept == message, "{kept:?}");
}

/// Checks that whatever can be clicked or typed into has a name in words, in each tab and page.
#[test]
fn every_control_has_a_name() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let check = |gui: &Gui| {
        let roles = [
            Role::Button,
            Role::CheckBox,
            Role::ComboBox,
            Role::RadioButton,
            Role::SpinButton,
            Role::TextInput,
        ];
        for role in roles {
            for control in gui.harness.query_all_by_role(role) {
                let name = control.accesskit_node().label().unwrap_or_default();
                assert!(name.chars().any(char::is_alphanumeric), "{role:?} {name:?}");
            }
        }
    };
    gui.type_text("cat");
    for tab in ["Lookup", "Dictionaries", "Strokes", "Messages"] {
        gui.click(tab);
        check(&gui);
    }
    gui.click("Settings");
    check(&gui);
    for page in [
        "Dictionaries",
        "Devices",
        "Output",
        "Log files",
        "Keymaps",
        "Plugins",
        "Application",
    ] {
        gui.click(page);
        check(&gui);
    }
}

/// Checks that the window of a new translation stays in a narrow window, however long the name of
/// its dictionary is.
#[proptest(cases = 16)]
fn a_long_dictionary_stays_in_the_window_of_a_translation(
    #[strategy(420.0..1000.0f32)] width: f32,
    #[strategy("[a-z]{1,120}")] name: String,
) {
    let dir = directory();
    let name = format!("z{name}.json");
    fs::write(dir.path().join(&name), "{}").unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, 1000.0));
    let app = gui.harness.state_mut();
    prop_assert!(app.add_dictionary(&name));
    app.ask_add_translation();
    let index = app.session.writable().iter().map(|w| w.0).min();
    if let Some(Window::AddTranslation { target, .. }) = &mut app.window {
        *target = index;
    }
    gui.run();
    let list = gui
        .harness
        .get_by_role_and_label(Role::ComboBox, "Add to")
        .rect();
    prop_assert!(list.left() >= 0.0 && list.right() <= width, "{list}");
}

/// Checks that the dialogs that ask for a confirmation have the button that acts last, at their
/// right, and close by the cross.
#[test]
fn dialogs_have_the_button_that_acts_last() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let check = |gui: &Gui, acts: &str| {
        let [cancel, act, close] =
            ["Cancel", acts, "Close window"].map(|label| gui.harness.get_by_label(label).rect());
        assert!(cancel.right() < act.left(), "{acts}");
        assert!((act.right() - close.right()).abs() < 1.0, "{acts}");
    };
    gui.harness.state_mut().removing_profile = true;
    gui.run();
    check(&gui, "Remove");
    gui.click("Close window");
    assert!(!gui.app().removing_profile);
    gui.harness.state_mut().resetting_keymap = Some(Machine::Keyboard);
    gui.run();
    check(&gui, "Reset");
    gui.click("Close window");
    assert!(gui.app().resetting_keymap.is_none());
    gui.click("Dictionaries");
    gui.click("Add translation…");
    let add = gui.harness.get_all_by_label("Add").map(|b| b.rect());
    let cancel = gui.harness.get_by_label("Cancel").rect();
    let add = add.min_by(|a, b| {
        (a.top() - cancel.top())
            .abs()
            .total_cmp(&(b.top() - cancel.top()).abs())
    });
    assert!(cancel.right() < add.unwrap().left());
}

/// Checks that the controls of the bar can be clicked from its top to its bottom, too.
#[proptest(cases = 24)]
fn the_controls_of_the_bar_fill_it(
    #[strategy(system())] os: OperatingSystem,
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(0.02..0.98f32)] at: f32,
) {
    let dir = directory();
    let mut gui = Gui::on(os, dir.path());
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    let bar = 52.0;
    let click = |gui: &mut Gui, label: &str| {
        let control = gui.harness.get_by_label(label).rect();
        // The harness has a margin around the window.
        let pos = pos2(control.center().x, 8.0 + bar * at);
        gui.harness.hover_at(pos);
        gui.harness.step();
        for pressed in [true, false] {
            gui.harness.event(eframe::egui::Event::PointerButton {
                pos,
                button: eframe::egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            gui.harness.step();
        }
        gui.run();
    };
    click(&mut gui, "Steno");
    prop_assert!(!gui.worker.engine.output_enabled());
    click(&mut gui, "Settings");
    prop_assert!(gui.app().show_settings);
    click(&mut gui, "Settings");
    prop_assert!(!gui.app().show_settings);
    click(&mut gui, "Profile");
    prop_assert!(gui.shows("Edit profile"));
    click(&mut gui, "Profile");
    prop_assert!(!gui.shows("Edit profile"));
    let status = view::widgets::capitalized(&gui.app().connection().0);
    click(&mut gui, &status);
    prop_assert!(gui.shows("Looking for devices"));
}

/// Checks that the steno keys to pick from are about as large as the keys of the keymap and stay in
/// the window.
#[proptest(cases = 12)]
fn the_steno_keys_to_pick_are_as_large_as_those_of_the_keymap(
    #[strategy(420.0..1400.0f32)] width: f32,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Keymaps);
    gui.harness.set_size(vec2(width, 640.0));
    gui.run();
    gui.pick("Protocol", "Keyboard");
    let mapped = gui.harness.get_by_label("w presses T-").rect().height();
    gui.click("space presses nothing");
    for key in ["#", "S-", "*", "-Z", "Nothing (default)"] {
        let key = gui.harness.get_by_role_and_label(Role::Button, key).rect();
        prop_assert!(key.height() >= mapped - 2.0, "{key}");
        prop_assert!(key.left() >= 0.0 && key.right() <= width, "{key}");
        prop_assert!(key.top() >= 0.0 && key.bottom() <= 640.0, "{key}");
    }
}

/// Checks that each dictionary whose entries cannot change is marked in its row, however long its
/// name is.
#[proptest(cases = 16)]
fn read_only_dictionaries_are_marked(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy("[a-z]{1,80}")] name: String,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    gui.click("Dictionaries");
    prop_assert!(!gui.shows("Read-only"));
    let name = format!("z{name}.json");
    fs::write(dir.path().join(&name), "{}").unwrap();
    for path in [&name, "builtin:numbers", "system:words.json"] {
        prop_assert!(gui.harness.state_mut().add_dictionary(path));
    }
    gui.run();
    let marks = gui.harness.query_all_by_label("Read-only");
    let marks = marks.map(|m| m.rect()).collect::<Vec<_>>();
    prop_assert_eq!(marks.len(), 2);
    let sources = gui.app().session.dictionaries().iter().map(|d| &d.source);
    for source in sources {
        let name = gui.app().session.short_name(source);
        let row = row(&gui, &name).rect();
        let is_marked = marks.iter().any(|m| row.contains_rect(*m));
        prop_assert_eq!(is_marked, source.writable().is_none(), "{}", name);
    }
}

/// Starts the GUI with the problems of a configuration, as the application does.
fn start_with_problems(dir: &Path) -> Gui {
    let (setup, problems) = Setup::start(Config::load_dir(dir).unwrap(), None).unwrap();
    let mut gui = Gui::of(OperatingSystem::default(), setup);
    gui.harness.state_mut().report(problems);
    gui.run();
    gui
}

/// Checks that the rows of just the dictionaries that cannot be read tell so, in windows of any
/// width, from the start or once they are read again, and until they can be read.
#[proptest(cases = 16)]
fn dictionaries_that_cannot_be_read_are_marked(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy([prop::option::of(any::<bool>()), prop::option::of(any::<bool>())])] states: [Option<bool>;
        2],
    restarts: bool,
) {
    let dir = directory();
    let names = ["user.json", "main.json"];
    let mut gui = Gui::new(dir.path());
    for (name, state) in names.iter().zip(states) {
        match state {
            Some(true) => fs::write(dir.path().join(name), "{").unwrap(),
            Some(false) => fs::remove_file(dir.path().join(name)).unwrap(),
            None => {}
        }
    }
    if restarts {
        gui = start_with_problems(dir.path());
    } else {
        gui.harness.state_mut().reload_config();
    }
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    gui.click("Dictionaries");
    for (name, state) in names.iter().zip(states) {
        let row = row(&gui, name).rect();
        for (label, marked) in [("not loaded", true), ("not found", false)] {
            let mut marks = gui.harness.query_all_by_label(label);
            let is_marked = marks.any(|m| row.contains_rect(m.rect()));
            prop_assert_eq!(is_marked, state == Some(marked), "{} {}", name, label);
        }
    }
    for name in names {
        fs::write(dir.path().join(name), "{}").unwrap();
    }
    gui.harness.state_mut().reload_config();
    gui.run();
    prop_assert!(!gui.shows("not loaded") && !gui.shows("not found"));
}

/// Checks that the row of a dictionary counts the entries that do not fit the keys of the system,
/// from the start, once it is read again and once it is added, and forgets them once they fit.
#[proptest(cases = 16)]
fn skipped_entries_are_counted(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(0..3usize)] valid: usize,
    #[strategy(0..200usize)] invalid: usize,
    #[strategy(0..3usize)] way: usize,
) {
    let dir = directory();
    let valid_entries = ["KAT", "TKOG", "HRUP"][..valid]
        .iter()
        .map(ToString::to_string);
    let entries = valid_entries.chain((0..invalid).map(|i| format!("Q{i}")));
    let entries = entries.map(|outline| format!("\"{outline}\": \"x\""));
    let text = format!("{{{}}}", entries.collect::<Vec<_>>().join(", "));
    let write = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
    let mut gui = Gui::new(dir.path());
    let name = if way == 2 { "z.json" } else { "main.json" };
    write(name, &text);
    match way {
        0 => gui = Gui::new(dir.path()),
        1 => gui.harness.state_mut().reload_dictionaries(),
        _ => prop_assert!(gui.harness.state_mut().add_dictionary(name)),
    }
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    gui.click("Dictionaries");
    let marks = |gui: &Gui| {
        let marks = gui.harness.query_all_by_label_contains(" skipped");
        marks.map(|m| m.rect()).collect::<Vec<_>>()
    };
    let shown = marks(&gui);
    prop_assert_eq!(shown.len(), usize::from(invalid > 0));
    if invalid > 0 {
        let row = row(&gui, name).rect();
        prop_assert!(row.contains_rect(shown[0]));
        let total = valid + invalid;
        let full = if valid == 0 {
            format!("all {total} skipped")
        } else {
            format!("{invalid} of {total} skipped")
        };
        let short = format!("{invalid} skipped");
        prop_assert!(gui.shows(&full) || gui.harness.query_by_label(&short).is_some());
    }
    write(name, "{}");
    gui.harness.state_mut().reload_dictionaries();
    gui.run();
    prop_assert!(marks(&gui).is_empty());
}

#[test]
fn a_system_that_cannot_be_read_is_marked() {
    for (text, status) in [(None, "not found"), (Some("keys = 1"), "not loaded")] {
        let dir = directory();
        let config = "[profiles.default]\nsystem = \"mine\"\ndictionaries = [\"main.json\"]\n";
        fs::write(dir.path().join("config.toml"), config).unwrap();
        let system = dir.path().join("systems/mine");
        if let Some(text) = text {
            fs::create_dir(&system).unwrap();
            fs::write(system.join("system.toml"), text).unwrap();
        }
        let mut gui = start_with_problems(dir.path());
        assert!(gui.shows(&format!("mine ({status})")));
        gui.click("Dictionaries");
        assert!(gui.harness.query_by_label(status).is_some());
        gui.open_settings();
        assert!(gui.harness.query_all_by_label(status).next().is_some());
        gui.click_page(SettingsPage::Keymaps);
        gui.harness
            .get_by_role_and_label(Role::ComboBox, "System")
            .click();
        gui.run();
        assert!(gui.shows(&format!("mine (in use, {status})")));
        gui.press(Key::Escape);

        let _ = fs::remove_dir_all(&system);
        fs::rename(dir.path().join("systems/english"), &system).unwrap();
        gui.harness.state_mut().reload_config();
        gui.run();
        assert!(!gui.shows(status));
    }
}

/// Returns the texts that are underlined, with their colors.
fn underlined(harness: &Harness<'_>) -> Vec<(String, eframe::egui::Color32)> {
    let shapes = harness.output().shapes.iter();
    let texts = shapes.filter_map(|s| match &s.shape {
        eframe::egui::Shape::Text(text) => Some(text),
        _ => None,
    });
    texts
        .filter_map(|text| {
            let format = &text.galley.job.sections.first()?.format;
            let line = format.underline;
            (line.width > 0.0 && line.color == format.color)
                .then(|| (text.galley.text().to_owned(), format.color))
        })
        .collect()
}

/// Checks that the name of a plugin with a page is told from the others without the pointer.
#[test]
fn links_look_like_links() {
    let dir = tempfile::tempdir().unwrap();
    let plugins = ["linked", "plain"].map(|name| {
        let dir = dir.path().join(name);
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join("plugin.toml"), "").unwrap();
        if name == "linked" {
            let config = "[remote \"origin\"]\n\turl = git@example.com:me/mine.git\n";
            fs::write(dir.join(".git/config"), config).unwrap();
        }
        Arc::new(Plugin::read(name.to_owned(), dir).unwrap())
    });
    let harness = Harness::new_ui(|ui| {
        let list = PluginList {
            plugins: &plugins,
            errors: &[],
            dirs: &[],
            basics: &[],
            installing: false,
            changing: None,
            installed: None,
            failure: None,
        };
        view::plugins::draw_plugins(ui, &list);
    });
    let color = harness.ctx.global_style().visuals.hyperlink_color;
    assert_eq!(underlined(&harness), [("linked".to_owned(), color)]);
}

/// Checks that all that is in the bar is equally high.
#[test]
fn the_controls_of_the_bar_are_equally_high() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    let shapes = gui.harness.output().shapes.iter();
    let heights = shapes.filter_map(|s| match &s.shape {
        eframe::egui::Shape::Rect(r) if r.rect.top() < 40.0 && r.rect.height() > 20.0 => {
            Some(r.rect)
        }
        _ => None,
    });
    // The window and the bar are wider than any control.
    let controls = heights.filter(|r| r.width() < 400.0).collect::<Vec<_>>();
    // These are at least the list, the switch, the connection and the button.
    assert!(controls.len() >= 4, "{controls:?}");
    for control in &controls {
        // The tab of the open settings goes down into their card.
        let height = control.bottom().min(52.0) - control.top();
        assert!((height - 36.0).abs() <= 1.5, "{controls:?}");
    }
}

/// Checks that the lookup leaves the keyboard focus alone unless a stroke asks for it.
#[test]
fn the_lookup_takes_the_focus_only_when_asked() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let focused = |gui: &Gui| {
        let field = gui
            .harness
            .get_by_role_and_label(Role::TextInput, "Text starts with");
        field.is_focused()
    };
    assert!(!focused(&gui));
    gui.click("Dictionaries");
    gui.click("Lookup");
    assert!(!focused(&gui));
    gui.events
        .send(Event::Request(EngineRequest::Lookup))
        .unwrap();
    gui.run();
    assert!(focused(&gui));
}

#[test]
fn escape_closes_the_settings_after_what_is_over_them() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    gui.press(Key::Escape);
    assert!(!gui.app().show_settings);

    gui.open_page(SettingsPage::Application);
    gui.harness.get_by_role(Role::TextInput).click();
    gui.run();
    gui.press(Key::Escape);
    assert!(gui.app().show_settings);
    gui.press(Key::Escape);
    assert!(!gui.app().show_settings);

    gui.open_page(SettingsPage::Keymaps);
    gui.harness
        .get_by_role_and_label(Role::ComboBox, "System")
        .click();
    gui.run();
    gui.press(Key::Escape);
    assert!(gui.app().show_settings);

    gui.click_page(SettingsPage::Profiles);
    gui.click("quiet");
    gui.click("Remove…");
    gui.press(Key::Escape);
    assert!(gui.app().show_settings);
    assert!(!gui.shows("Cancel"));
    gui.press(Key::Escape);
    assert!(!gui.app().show_settings);
}

/// Checks that the board is beside the tabs in a window wider than high, or as the user picks.
#[proptest(cases = 24)]
fn the_layout_follows_the_shape_of_the_window_or_the_setting(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(320.0..1400.0f32)] height: f32,
    #[strategy(prop::sample::select(&WindowLayout::ALL))] layout: WindowLayout,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().set_app(AppSetting::Layout(layout));
    gui.harness.set_size(vec2(width, height));
    gui.run();
    let board = gui
        .harness
        .get_by_role_and_label(Role::ComboBox, "Keyboard display")
        .rect();
    let tab = gui.harness.get_by_label("Lookup").rect();
    let is_beside = tab.left() > board.right();
    prop_assert_eq!(is_beside, tab.top() < board.bottom());
    match layout {
        WindowLayout::Rows => prop_assert!(!is_beside),
        WindowLayout::Columns => prop_assert!(is_beside),
        WindowLayout::Auto if width < 750.0 => prop_assert!(!is_beside),
        WindowLayout::Auto if height > width + 100.0 => prop_assert!(!is_beside),
        WindowLayout::Auto if width > 850.0 && width > height => prop_assert!(is_beside),
        _ => {}
    }
}

/// Checks that Qlover starts at login if the user says so, and that a failure leaves it as it was.
#[test]
fn starting_at_login_is_a_setting() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    assert!(!gui.shows("Start at login"));
    let start = |gui: &mut Gui, entry: PathBuf| {
        let place = Place::DesktopEntry(entry);
        let startup = Startup::new(place, Path::new("/qlover"), &Args::default());
        gui.harness.state_mut().set_startup(Some(startup));
        gui.run();
    };
    let entry = dir.path().join("autostart/qlover.desktop");
    start(&mut gui, entry.clone());
    for on in [true, false] {
        gui.click("Start at login");
        assert_eq!(entry.exists(), on);
        assert_eq!(gui.app().startup.as_ref().unwrap().1, on);
    }
    assert_eq!(gui.app().unread_errors, 0);
    fs::write(dir.path().join("file"), "").unwrap();
    start(&mut gui, dir.path().join("file/entry"));
    gui.click("Start at login");
    assert_eq!(gui.app().unread_errors, 1);
    assert!(!gui.app().startup.as_ref().unwrap().1);
}

/// Checks that the row of a dictionary lights up under its buttons as elsewhere, but that they do
/// not move or select it.
#[proptest(cases = 24)]
fn the_buttons_of_a_dictionary_do_not_grab_its_row(
    #[strategy(prop::sample::select(vec!["View", "Rename user.json", "Remove user.json"]))]
    button: &'static str,
    #[strategy(-60.0..60.0f32)] moved: f32,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Dictionaries");
    gui.run();
    let before = gui.dictionaries();
    let area = row(&gui, "user.json").rect();
    // The list may cut a fraction of a point off the row, where the pointer is not on it.
    let lit = |gui: &Gui| {
        let mut shapes = gui.harness.output().shapes.iter();
        shapes.find_map(|s| match &s.shape {
            eframe::egui::Shape::Rect(rect) if rect.rect == area => {
                Some(area.intersect(s.clip_rect))
            }
            _ => None,
        })
    };
    let is_lit = |gui: &Gui| lit(gui).is_some();
    gui.harness.hover_at(area.left_center() + vec2(200.0, 0.0));
    gui.run();
    let visible = lit(&gui);
    prop_assert!(visible.is_some());
    let visible = visible.unwrap();
    let at = gui
        .harness
        .get_all_by_label(button)
        .next()
        .unwrap()
        .rect()
        .center();
    gui.harness.hover_at(at);
    gui.run();
    prop_assert!(is_lit(&gui));
    gui.harness.drag_at(at);
    gui.run();
    prop_assert!(is_lit(&gui));
    gui.harness.hover_at(at + vec2(0.0, moved));
    gui.run();
    prop_assert_eq!(is_lit(&gui), visible.contains(at + vec2(0.0, moved)));
    gui.harness.hover_at(at + vec2(0.0, 100.0));
    gui.run();
    gui.harness.drop_at(at + vec2(0.0, 100.0));
    gui.run();
    prop_assert_eq!(gui.dictionaries(), before);
    prop_assert_eq!(selected(&gui), None);

    row(&gui, "user.json").click_secondary();
    gui.run();
    prop_assert!(selected(&gui).is_some());
    gui.click("View entries");
    prop_assert!(gui.app().window.is_some());
    prop_assert_eq!(selected(&gui), None);
}

/// Checks that the window is widened for columns, and that the tabs fit beside the board then.
#[test]
fn the_window_is_wide_enough_for_columns() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(420.0, 640.0));
    gui.run();
    let mut least = None;
    let mut size = None;
    let columns = AppSetting::Layout(WindowLayout::Columns);
    gui.harness.state_mut().set_app(columns);
    for _ in 0..3 {
        gui.harness.step();
        let output = &gui.harness.output().viewport_output[&ViewportId::ROOT];
        for command in &output.commands {
            match command {
                ViewportCommand::MinInnerSize(to) => least = Some(*to),
                ViewportCommand::InnerSize(to) => size = Some(*to),
                _ => {}
            }
        }
    }
    let least = least.unwrap();
    assert!(least.x > 420.0 && least.x <= 640.0, "{least}");
    assert_eq!(size, Some(vec2(least.x, 640.0)));
    gui.harness.set_size(vec2(least.x, 640.0));
    gui.run();
    gui.click("Dictionaries");
    let left = gui.harness.get_by_label("Lookup").rect().left();
    for button in [
        "Add",
        "Add translation…",
        "Open dictionary folder",
        "Remove user.json",
    ] {
        let button = gui.harness.get_by_label(button).rect();
        assert!(button.left() > left && button.right() < least.x, "{button}");
    }
}

/// Checks that a profile is picked anywhere in its row, up to the line beside the list.
#[proptest(cases = 16)]
fn the_whole_row_of_a_profile_is_clickable(#[strategy(0.0..1.0f32)] across: f32) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Profiles);
    let name = gui
        .harness
        .get_by_role_and_label(Role::RadioButton, "quiet")
        .rect();
    let left = gui.harness.get_by_label("New…").rect().left() - 10.0;
    let at = pos2(left + across * 330.0, name.center().y);
    gui.harness.hover_at(at);
    gui.run();
    gui.harness.drag_at(at);
    gui.harness.drop_at(at);
    gui.run();
    prop_assert_eq!(gui.app().session.profile_name(), "quiet");
}

#[test]
fn the_profile_in_use_is_renamed_by_its_button() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Profiles);
    gui.click("quiet");
    let height = |label| gui.harness.get_by_label(label).rect().height();
    assert_eq!(height("Rename…"), height("New…"));
    gui.click("Rename…");
    gui.type_text("work");
    gui.press(Key::Enter);
    assert_eq!(gui.app().session.profile_name(), "work");
    assert!(gui.shows("Rename…"));
}

/// Checks that a checkbox of the settings is clicked at the end of its row.
#[test]
fn the_whole_row_of_a_checkbox_is_clickable() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    let check = gui.harness.get_by_label("Start minimized").rect();
    let at = pos2(900.0, check.center().y);
    for on in [true, false] {
        gui.harness.hover_at(at);
        gui.run();
        gui.harness.drag_at(at);
        gui.harness.drop_at(at);
        gui.run();
        assert_eq!(gui.app().session.config().app().start_minimized, on);
    }
}

#[test]
fn the_whole_row_of_a_protocol_is_clickable_in_the_settings() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let devices = vec![status(DeviceInfo::keyboard(), DeviceState::Off)];
    gui.events.send(Event::Devices(devices)).unwrap();
    gui.open_page(SettingsPage::Profiles);
    gui.click("Devices");
    let check = gui
        .harness
        .get_by_role_and_label(Role::CheckBox, "Keyboard")
        .rect();
    let at = pos2(900.0, check.center().y);
    for on in [true, false] {
        gui.harness.hover_at(at);
        gui.run();
        gui.harness.drag_at(at);
        gui.harness.drop_at(at);
        gui.run();
        assert_eq!(gui.worker.engine.inputs().keyboard, on);
    }
}

#[test]
fn the_empty_logs_tell_what_shows_there() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Strokes");
    assert!(gui.shows("Your strokes show here"));
    gui.stroke("KAT");
    assert!(!gui.shows("Your strokes show here"));
}

#[test]
fn the_settings_link_to_the_source_code() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    let link = gui.harness.get_by_label("GitHub");
    assert_eq!(link.accesskit_node().role(), Role::Link);
}

/// Checks that the button beside that of the settings lists the layouts to pick from, also in a
/// narrow window.
#[proptest(cases = 24)]
fn a_button_of_the_bar_picks_the_layout(
    #[strategy(system())] os: OperatingSystem,
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(400.0..1400.0f32)] height: f32,
) {
    let dir = directory();
    let mut gui = Gui::on(os, dir.path());
    gui.harness.set_size(vec2(width, height));
    gui.run();
    prop_assume!(!(750.0..800.0).contains(&width));
    let is_wide = width >= 800.0;
    let is_beside = |gui: &Gui| {
        let board = gui
            .harness
            .get_by_role_and_label(Role::ComboBox, "Keyboard display");
        gui.harness.get_by_label("Lookup").rect().left() > board.rect().right()
    };
    prop_assume!((width - height).abs() > 100.0);
    let by_shape = is_wide && width > height;
    prop_assert!(!is_beside(&gui));
    for (label, layout, beside) in [
        ("Columns", WindowLayout::Columns, true),
        ("Rows (default)", WindowLayout::Rows, false),
        ("Auto", WindowLayout::Auto, by_shape),
    ] {
        let button = gui.harness.get_by_label("Layout").rect();
        let settings = gui.harness.get_by_label("Settings").rect();
        prop_assert!(button.right() <= settings.left());
        prop_assert!(gui.harness.get_by_label("Plover HID").rect().right() <= button.left());
        gui.click("Layout");
        gui.click(label);
        prop_assert_eq!(gui.app().session.config().app().layout, layout);
        prop_assert_eq!(is_beside(&gui), beside);
        prop_assert!(!gui.shows(label));
    }
}

/// Checks that each choice of a setting has a row of its own that can be clicked at its end.
#[test]
fn the_whole_row_of_a_choice_is_clickable() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    for (label, layout) in [
        ("Rows (default)", WindowLayout::Rows),
        ("Columns", WindowLayout::Columns),
    ] {
        let choice = gui
            .harness
            .get_by_role_and_label(Role::RadioButton, label)
            .rect();
        let at = pos2(900.0, choice.center().y);
        gui.harness.hover_at(at);
        gui.run();
        gui.harness.drag_at(at);
        gui.harness.drop_at(at);
        gui.run();
        assert_eq!(gui.app().session.config().app().layout, layout);
    }
}

/// Checks that the shortcut switches the layout on every system, also in a narrow window.
#[proptest(cases = 12)]
fn a_shortcut_switches_the_layout(
    #[strategy(system())] os: OperatingSystem,
    #[strategy(prop::sample::select(vec![420.0, 1000.0]))] width: f32,
) {
    let dir = directory();
    let mut gui = Gui::on(os, dir.path());
    gui.harness.set_size(vec2(width, 640.0));
    gui.run();
    let layout = |gui: &Gui| gui.app().session.config().app().layout;
    for expected in [WindowLayout::Columns, WindowLayout::Rows] {
        gui.harness
            .key_press_modifiers(Modifiers::COMMAND, Key::Slash);
        gui.run();
        prop_assert_eq!(layout(&gui), expected);
    }
}

/// Checks that a line shows between the profiles while one is dragged, where it goes once dropped.
#[proptest(cases = 24)]
fn a_line_shows_where_a_dragged_profile_goes(
    #[strategy(0..4usize)] from: usize,
    #[strategy(0..4usize)] to: usize,
) {
    let dir = directory();
    let mut config = Config::load_dir(dir.path()).unwrap();
    for name in ["third", "fourth"] {
        config.add_profile(name, None).unwrap();
    }
    let mut names = config.profile_names();
    let names = names.drain(..).map(str::to_owned).collect::<Vec<_>>();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    let rows = names.iter().map(|name| {
        gui.harness
            .get_by_role_and_label(Role::RadioButton, &profile_choice(name))
            .rect()
    });
    let centers = rows.map(|row| row.center()).collect::<Vec<_>>();
    gui.harness.drag_at(centers[from]);
    gui.run();
    gui.harness.hover_at(centers[to]);
    gui.run();
    let accent = gui.harness.ctx.global_style().visuals.hyperlink_color;
    let shapes = gui.harness.output().shapes.iter();
    let lines = shapes.filter_map(|s| match &s.shape {
        eframe::egui::Shape::LineSegment { points, stroke }
            if stroke.width == 2.0 && stroke.color == accent && points[0].y == points[1].y =>
        {
            Some(points[0].y)
        }
        _ => None,
    });
    let lines = lines.collect::<Vec<_>>();
    gui.harness.drop_at(centers[to]);
    gui.run();
    let mut expected = names.clone();
    let name = expected.remove(from);
    expected.insert(to, name);
    let config = Config::load_dir(dir.path()).unwrap();
    prop_assert_eq!(config.profile_names(), expected);
    if from == to {
        prop_assert!(lines.is_empty(), "{lines:?}");
        return Ok(());
    }
    prop_assert_eq!(lines.len(), 1, "{:?}", lines);
    let before = centers.iter().filter(|c| c.y < lines[0]).count();
    prop_assert_eq!(before, if to > from { to + 1 } else { to });
}

/// Checks that a click at the end of the row of a number starts to type it in place of the old one.
#[test]
fn the_whole_row_of_a_number_is_clickable() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Profiles);
    gui.click("Output");
    let field = |gui: &Gui| {
        gui.harness
            .get_by_role_and_label(Role::SpinButton, "Strokes to undo")
            .rect()
    };
    let at = field(&gui);
    assert!(at.width() >= 80.0 && at.height() >= 27.5, "{at}");
    let end = pos2(940.0, at.center().y);
    gui.harness.hover_at(end);
    gui.run();
    gui.harness.drag_at(end);
    gui.harness.drop_at(end);
    gui.run();
    gui.type_text("42");
    gui.press(Key::Enter);
    let saved = gui.app().session.settings();
    let expected = Setting::UndoLevels(42.try_into().unwrap());
    assert!(saved.contains(&expected), "{saved:?}");
}

/// Checks that a changed number has a button that sets it back to the default, and no other has.
#[proptest(cases = 12)]
fn a_changed_number_is_set_back(#[strategy(1..1000usize)] levels: usize) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let default = gui.app().session.settings();
    let levels = Setting::UndoLevels(levels.try_into().unwrap());
    gui.harness.state_mut().set(levels.clone());
    gui.open_page(SettingsPage::Profiles);
    gui.click("Output");
    prop_assert!(!gui.shows("Reset Delay between keys (ms)"));
    prop_assert_eq!(
        gui.shows("Reset Strokes to undo"),
        !default.contains(&levels)
    );
    if gui.shows("Reset Strokes to undo") {
        gui.click("Reset Strokes to undo");
        prop_assert!(!gui.shows("Reset Strokes to undo"));
    }
    prop_assert_eq!(gui.app().session.settings(), default);
}

/// Checks that the window does not scroll by itself as another tab below the keyboard opens.
#[proptest(cases = 12)]
fn the_tabs_are_as_high_whichever_is_open(
    #[strategy(420.0..1000.0f32)] width: f32,
    #[strategy(420.0..1000.0f32)] height: f32,
    #[strategy(0..30usize)] count: usize,
) {
    let dir = directory();
    for i in 0..count {
        fs::write(dir.path().join(format!("more{i}.json")), "{}").unwrap();
    }
    let mut gui = Gui::new(dir.path());
    for i in 0..count {
        let path = dir.path().join(format!("more{i}.json"));
        gui.harness
            .state_mut()
            .add_dictionary(path.to_str().unwrap());
    }
    gui.harness
        .state_mut()
        .set_app(AppSetting::Layout(WindowLayout::Rows));
    gui.harness.set_size(vec2(width, height));
    gui.click("Dictionaries");
    gui.scroll(5000.0);
    let top = |gui: &Gui| gui.harness.get_by_label("Lookup").rect().top();
    let before = top(&gui);
    for tab in ["Lookup", "Strokes", "Messages", "Dictionaries"] {
        gui.click(tab);
        prop_assert_eq!(top(&gui), before, "{}", tab);
    }
}

/// Checks that the controls below the lists are in the window before it scrolls to the end of the
/// tab, and at that end once it does.
#[proptest(cases = 12)]
fn the_controls_below_the_lists_stay_in_sight(
    #[strategy(420.0..740.0f32)] width: f32,
    #[strategy(720.0..1000.0f32)] height: f32,
    #[strategy(0.0..400.0f32)] scrolled: f32,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness
        .state_mut()
        .set_app(AppSetting::Layout(WindowLayout::Rows));
    gui.harness.set_size(vec2(width, height));
    for tab in ["Lookup", "Dictionaries"] {
        gui.click(tab);
        let bottom = |gui: &Gui| gui.harness.get_by_label("Undo").rect().bottom();
        gui.scroll(-5000.0);
        let first = bottom(&gui);
        prop_assert!(first <= height - 14.0, "{tab} {first}");
        gui.scroll(scrolled);
        prop_assert!((bottom(&gui) - first).abs() < 4.0, "{tab} {first}");
        gui.scroll(5000.0);
        prop_assert!((bottom(&gui) - first).abs() < 4.0, "{tab} {first}");
    }
}

/// Checks that the settings of a profile scroll under their tabs without the list of the profiles.
#[test]
fn each_column_of_the_settings_scrolls_by_itself() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Profiles);
    gui.harness.set_size(vec2(1000.0, 360.0));
    gui.run();
    let top = |gui: &Gui, label: &str| gui.harness.get_by_label(label).rect().top();
    let still = |gui: &Gui| ["New…", "Output"].map(|label| top(gui, label));
    let (before, first) = (still(&gui), top(&gui, "affixes"));
    gui.scroll(40.0);
    assert_eq!(still(&gui), before);
    assert_eq!(top(&gui, "affixes"), first - 40.0);
    gui.scroll(5000.0);
    assert_eq!(still(&gui), before);
    assert!(gui.shows("Time between repeats (ms)"));
}

/// Checks that the card of the settings fills the window on every page.
#[proptest(cases = 12)]
fn the_settings_fill_the_window(
    #[strategy(420.0..2400.0f32)] width: f32,
    #[strategy(320.0..1600.0f32)] height: f32,
) {
    // The harness adds 8 points to the margin of the window.
    const MARGIN: f32 = 14.0 + 8.0;
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Profiles);
    gui.harness.set_size(vec2(width, height));
    for page in SettingsPage::ALL {
        gui.harness.state_mut().settings_page = page;
        gui.run();
        let window = gui.harness.ctx.content_rect();
        let shapes = gui.harness.output().shapes.iter();
        let mut cards = shapes.filter_map(|s| match &s.shape {
            // The window has no round corners.
            eframe::egui::Shape::Rect(r) if r.corner_radius.sw > 0 => Some(r.rect),
            _ => None,
        });
        let fills = |card: Rect| {
            (card.left() - window.left() - MARGIN).abs() < 1.5
                && (window.right() - card.right() - MARGIN).abs() < 1.5
                && (window.bottom() - card.bottom() - MARGIN).abs() < 1.5
        };
        prop_assert!(cards.any(fills), "{page:?}");
    }
}

/// Checks that the buttons beside the folders in the settings read what is in them again.
#[test]
fn the_folders_in_the_settings_reload() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    let path = dir.path().join("config.toml");
    let config = fs::read_to_string(&path).unwrap();
    let changed = config.replace(
        "[profiles.default]\n",
        "[profiles.default]\nundo_levels = 7\n",
    );
    fs::write(&path, changed).unwrap();
    gui.click("Reload the configuration");
    let expected = Setting::UndoLevels(7.try_into().unwrap());
    assert!(gui.app().session.settings().contains(&expected));

    let system = dir.path().join("systems/english/system.toml");
    fs::write(&system, "not a system").unwrap();
    gui.open_plugins();
    gui.click("Reload");
    assert!(gui.app().unread_errors > 0);
}

/// Checks that the settings and what they cover never show together, and that neither moves.
#[test]
fn the_settings_take_the_place_of_the_rest_at_once() {
    let dir = directory();
    // The usual frames of the tests are longer than most transitions.
    let setup = Setup::load(Config::load_dir(dir.path()).unwrap(), None).unwrap();
    let mut gui = Gui::with_steps(OperatingSystem::default(), setup, 0.02);
    for (label, open) in [("Profiles", true), ("Lookup", false), ("Profiles", true)] {
        gui.harness.state_mut().show_settings = open;
        let mut places = Vec::new();
        for _ in 0..15 {
            gui.harness.step();
            assert_ne!(gui.shows("Profiles"), gui.shows("Lookup"));
            places.push(gui.harness.get_by_label(label).rect());
        }
        assert!(places.iter().all(|place| *place == places[0]), "{places:?}");
    }
}

/// File that the user drops on the window.
#[derive(Debug)]
struct Dropped(PathBuf);

impl eframe::egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// Checks that the window tells where files dragged from another application go, whatever it shows,
/// and that they come before the other dictionaries once dropped.
#[proptest(cases = 12)]
fn files_dragged_from_another_application_become_dictionaries(
    #[strategy(1..4usize)] count: usize,
    settings: bool,
    drops: bool,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    if settings {
        gui.click("Settings");
    }
    let target = "Drop to add to the dictionaries of default";
    prop_assert!(!gui.shows(target));
    let before = order(&gui);
    let elsewhere = tempfile::tempdir().unwrap();
    let files = (0..count).map(|i| elsewhere.path().join(format!("{i}.json")));
    let files = files.collect::<Vec<_>>();
    let hovered = files.iter().map(|path| {
        fs::write(path, "{}").unwrap();
        eframe::egui::HoveredFile {
            path: Some(path.clone()),
            ..Default::default()
        }
    });
    gui.harness.input_mut().hovered_files = hovered.collect();
    // The window draws again for as long as files are over it.
    gui.harness.run_steps(2);
    prop_assert!(gui.shows(target));
    prop_assert_eq!(&order(&gui), &before);
    gui.harness.input_mut().hovered_files.clear();
    if drops {
        let dropped = files
            .iter()
            .map(|path| Arc::new(Dropped(path.clone())) as _);
        gui.harness.input_mut().dropped_files = dropped.collect();
    }
    gui.run();
    prop_assert!(!gui.shows(target));
    let added = if drops { count } else { 0 };
    let after = order(&gui);
    prop_assert_eq!(after.len(), before.len() + added);
    prop_assert_eq!(&after[added..], &before[..]);
    for (name, path) in after.iter().zip(files[..added].iter().rev()) {
        prop_assert!(name.ends_with(path.file_name().unwrap().to_str().unwrap()));
    }
}

/// Checks that the settings of a profile tell how many dictionaries it has and lead to their tab,
/// as files dropped on the settings do.
#[test]
fn the_settings_of_a_profile_lead_to_its_dictionaries() {
    let dir = directory();
    let dropped = dir.path().join("dropped.json");
    fs::write(&dropped, "{}").unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness
        .state_mut()
        .change_dictionaries(DictionaryAction::Enable(0, false));
    let shows_tab = |gui: &Gui| !gui.app().show_settings && gui.shows("Dictionaries of default");
    gui.open_settings();
    gui.click("Dictionaries");
    assert!(gui.shows("2 dictionaries, 1 off"));
    gui.click("Edit dictionaries");
    assert!(shows_tab(&gui));
    gui.click("Lookup");
    gui.click("Settings");
    gui.harness.input_mut().dropped_files = vec![Arc::new(Dropped(dropped))];
    gui.run();
    assert!(shows_tab(&gui));
    assert_eq!(gui.app().session.dictionaries().len(), 3);
}

/// Checks that the names of the sections of a profile are in order, on one line also in the
/// narrowest window, and that the first one is open.
#[proptest(cases = 16)]
fn the_sections_of_a_profile_fit_on_one_line(#[strategy(420.0..1400.0f32)] width: f32) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, 900.0));
    gui.open_settings();
    prop_assert!(gui.shows("Chord mode"));
    let names = ["System", "Dictionaries", "Devices", "Output", "Log files"];
    let names = names.map(|name| {
        let mut labels = gui.harness.get_all_by_label(name);
        labels.next().unwrap().rect()
    });
    prop_assert!(
        names.iter().all(|name| name.top() == names[0].top()),
        "{names:?}"
    );
    prop_assert!(
        names.is_sorted_by(|a, b| a.right() <= b.left()),
        "{names:?}"
    );
}

/// Checks that the window of entries goes to another dictionary with the same filter, and stays
/// where it is.
#[test]
fn the_window_of_entries_goes_to_another_dictionary() {
    let dir = directory();
    fs::write(
        dir.path().join("user.json"),
        r#"{"KAT": "dog", "TKOG": "cow"}"#,
    )
    .unwrap();
    let mut gui = Gui::new(dir.path());
    gui.harness
        .state_mut()
        .change_dictionaries(DictionaryAction::View(0));
    gui.run();
    let title = title_of_entries(&gui, "user.json");
    gui.type_text("dog");
    assert!(gui.shows("1 entry") && gui.shows("KAT"));
    gui.pick("Entries of user.json", "main.json");
    assert_eq!(title_of_entries(&gui, "main.json"), title);
    assert!(gui.shows("1 entry") && gui.shows("TKOG") && !gui.shows("KAT"));
}

/// Checks that the lookup marks the entries of read-only dictionaries, and only those.
#[test]
fn the_lookup_marks_read_only_entries() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    assert!(gui.harness.state_mut().add_dictionary("system:words.json"));
    gui.run();
    let locks = |text: &str| {
        gui.harness.state_mut().lookup.text = text.to_owned();
        gui.harness.state_mut().find_entries();
        gui.run();
        let found = gui.app().found_entries.0.iter();
        let dictionaries = gui.app().session.dictionaries();
        let read_only = found
            .filter(|e| dictionaries[e.dictionary].source.writable().is_none())
            .count();
        (
            gui.harness.query_all_by_label("Read-only").count(),
            read_only,
        )
    };
    let all = ["a", "c", "d", "s", "w"].map(locks);
    assert!(
        all.iter().all(|(shown, expected)| shown == expected),
        "{all:?}"
    );
    assert!(all.iter().any(|(shown, _)| *shown > 0), "{all:?}");
}

/// Checks that a line tells that a profile is read, over each page and dialog, until it is done.
#[test]
fn reading_files_shows_everywhere() {
    let dir = directory();
    for page in ["tabs", "settings", "dialog"] {
        let mut gui = Gui::new(dir.path());
        gui.click("Dictionaries");
        match page {
            "settings" => gui.open_settings(),
            "dialog" => gui
                .harness
                .state_mut()
                .change_dictionaries(DictionaryAction::View(0)),
            _ => {}
        }
        let (go, wait) = mpsc::channel::<()>();
        let what = Reading::Profile("quiet".to_owned());
        let read = move |_: &mut Session| wait.recv().unwrap();
        gui.harness.state_mut().load(what, read, |_, ()| ());
        gui.harness.run_steps(4);
        assert!(gui.shows("Loading profile quiet"), "{page}");
        if page == "tabs" {
            assert!(gui.shows("Loading the dictionaries of quiet…"));
        }
        go.send(()).unwrap();
        gui.run();
        assert!(!gui.shows("Loading profile quiet"), "{page}");
    }
}

/// Checks that the default choice of a setting says so, whichever is picked, and no other does.
#[test]
fn the_default_choice_says_so() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.click("Settings");
    gui.click("Output");
    for picked in ["After words", "Before words (default)"] {
        gui.click(picked);
        assert!(gui.shows("Before words (default)"));
        assert!(gui.shows("After words"));
    }
    gui.click("Application");
    for name in [
        "System (default)",
        "Light",
        "Dark",
        "Rows (default)",
        "Columns",
    ] {
        assert!(gui.shows(name), "{name}");
    }
}

/// Checks that the list of the profiles in the bar notes the default, and the bar itself does not.
#[test]
fn only_the_open_list_of_profiles_notes_the_default() {
    let dir = directory();
    let path = dir.path().join("config.toml");
    let config = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("default_profile = \"quiet\"\n{config}")).unwrap();
    let mut gui = Gui::new(dir.path());
    assert!(!gui.shows("quiet (default)"));
    gui.pick("Profile", "quiet (default)");
    assert_eq!(gui.app().session.profile_name(), "quiet");
    assert!(!gui.shows("quiet (default)"));
}

/// Checks that the lookup tells that there is nothing to look in.
#[test]
fn the_lookup_tells_that_there_are_no_dictionaries() {
    let dir = directory();
    let config = "[profiles.default]\ndictionaries = []\n";
    fs::write(dir.path().join("config.toml"), config).unwrap();
    let mut gui = Gui::new(dir.path());
    let note = "This profile has no dictionaries to look in";
    assert!(!gui.shows(note));
    gui.harness.state_mut().lookup.text = "cat".to_owned();
    gui.run();
    assert!(gui.shows(note));
}

/// Checks that the bar shows as much of the names of the devices as there is room for, and that
/// its hint tells them only if they are cut.
#[proptest(cases = 16)]
fn the_bar_cuts_the_names_of_the_devices(#[strategy(420.0..1000.0f32)] width: f32) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    for setting in [
        Setting::Machine(Machine::GeminiPr, true),
        Setting::Machine(Machine::Keyboard, true),
    ] {
        gui.harness.state_mut().set(setting);
    }
    gui.harness.set_size(vec2(width, 900.0));
    gui.run();
    let name = view::widgets::capitalized(&gui.app().connection().0);
    let rect = |label: &str| gui.harness.get_by_label(label).rect();
    let (devices, layout) = (rect(&name), rect("Layout"));
    prop_assert!(devices.right() <= layout.left() + 0.5);
    // The names show in full or take all of the room, unless that is too little for any of them.
    let left = layout.left() - rect("Steno").right() - 16.0;
    prop_assert!(
        devices.width() >= left.min(190.0) - 14.0 || left < 72.0,
        "{devices} {left}"
    );
    gui.harness.hover_at(devices.center());
    gui.harness.run_steps(60);
    let whole = gui.harness.query_by_label("Show the devices").is_some();
    let cut = gui
        .harness
        .query_by_label_contains("\nShow the devices")
        .is_some();
    prop_assert!(whole != cut);
    prop_assert!(!whole || devices.width() > 190.0, "{devices}");
}

/// Checks that the controls below the dictionaries stay where they are in the tab, however many
/// there are to scroll.
#[proptest(cases = 12)]
fn the_controls_of_the_dictionaries_stay(
    #[strategy(420.0..1400.0f32)] width: f32,
    #[strategy(900.0..1300.0f32)] height: f32,
    #[strategy(1..30usize)] count: usize,
) {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.set_size(vec2(width, height));
    gui.run();
    gui.click("Dictionaries");
    let places = |gui: &Gui| {
        ["Open dictionary folder", "Add", "Add translation…"]
            .map(|label| gui.harness.get_by_label(label).rect())
    };
    let before = places(&gui);
    for i in 0..count {
        let path = dir.path().join(format!("more{i}.json"));
        fs::write(&path, "{}").unwrap();
        prop_assert!(
            gui.harness
                .state_mut()
                .add_dictionary(path.to_str().unwrap())
        );
    }
    gui.run();
    prop_assert_eq!(places(&gui), before);
}

/// Checks that the keyboard under the pointer or with the keyboard focus shows while the list is
/// open, without being picked and without moving what is below.
#[proptest(cases = 24)]
fn the_list_of_keyboards_previews_them(
    #[strategy(0..BoardShape::ALL.len())] from: usize,
    #[strategy(0..BoardShape::ALL.len())] to: usize,
    by_key: bool,
    #[strategy(420.0..1400.0f32)] width: f32,
) {
    prop_assume!(from != to);
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    let app = gui.harness.state_mut();
    app.set(Setting::Board(BoardShape::ALL[from]));
    gui.harness.set_size(vec2(width, 1100.0));
    gui.run();
    let count = |gui: &Gui| {
        let shapes = gui.harness.output().shapes.iter();
        shapes
            .filter(|s| matches!(s.shape, eframe::egui::Shape::Text(_)))
            .count()
    };
    let suggestions = |gui: &Gui| gui.harness.get_by_label("Suggestions").rect();
    let below = suggestions(&gui);
    gui.harness
        .get_by_role_and_label(Role::ComboBox, "Keyboard display")
        .click();
    gui.run();
    let before = count(&gui);
    if by_key {
        let key = if to > from {
            Key::ArrowDown
        } else {
            Key::ArrowUp
        };
        for _ in 0..from.abs_diff(to) {
            gui.press(key);
        }
    } else {
        let item = gui.harness.query_all_by_label(BoardShape::ALL[to].label());
        let place = item.last().unwrap().rect().center();
        gui.harness.hover_at(place);
        gui.run();
    }
    let labels = |shape| {
        let board = gui.app().session.board_as(shape);
        board
            .keys
            .iter()
            .filter(|k| !k.letter.to_string().is_empty())
            .count()
    };
    let (old, new) = (labels(BoardShape::ALL[from]), labels(BoardShape::ALL[to]));
    prop_assert_eq!(count(&gui) + old, before + new);
    prop_assert_eq!(gui.app().session.board_shape(), BoardShape::ALL[from]);
    prop_assert_eq!(suggestions(&gui), below);
    gui.press(Key::Escape);
    if !by_key {
        prop_assert_eq!(gui.app().session.board_shape(), BoardShape::ALL[from]);
    }
}

/// Checks that the settings show in full in their first frame, as does what they covered once they
/// close, as a fade would flash.
#[test]
fn the_settings_open_and_close_at_once() {
    let dir = directory();
    let setup = Setup::load(Config::load_dir(dir.path()).unwrap(), None).unwrap();
    let mut gui = Gui::with_steps(OperatingSystem::default(), setup, 0.02);
    let texts = |gui: &Gui| {
        let shapes = gui.harness.output().shapes.iter();
        let texts = shapes.filter_map(|s| match &s.shape {
            eframe::egui::Shape::Text(text) => Some(text),
            _ => None,
        });
        let texts = texts.map(|text| {
            let sections = text.galley.job.sections.iter();
            let colors = sections.map(|s| s.format.color).collect::<Vec<_>>();
            let color = text.override_text_color.unwrap_or(text.fallback_color);
            (text.galley.text().to_owned(), color, colors)
        });
        texts.collect::<Vec<_>>()
    };
    for open in [true, false] {
        gui.harness
            .key_press_modifiers(Modifiers::COMMAND, Key::Comma);
        // The first may only take the key.
        let frames = [(); 4].map(|()| {
            gui.harness.step();
            texts(&gui)
        });
        assert_eq!(gui.app().show_settings, open);
        gui.harness.run_steps(30);
        let settled = texts(&gui);
        assert!(frames[1..].iter().all(|frame| *frame == settled));
    }
}

/// Checks that the card of the keyboard tells the system in use, and the open list of the profiles
/// that of each profile whose name does not, once they differ.
#[test]
fn the_system_shows_outside_the_settings() {
    let dir = directory();
    let path = dir.path().join("config.toml");
    let config = fs::read_to_string(&path).unwrap();
    let mut gui = Gui::new(dir.path());
    let notes = |gui: &mut Gui| {
        gui.click("Profile");
        let notes = gui.shows("quiet other") && gui.shows("default english");
        gui.press(Key::Escape);
        notes
    };
    assert!(gui.shows("english") && !notes(&mut gui));
    let config = config.replace("[profiles.quiet]", "[profiles.quiet]\nsystem = \"other\"");
    let config = format!("{config}\n[profiles.my-Other]\nsystem = \"other\"\n");
    fs::write(&path, config).unwrap();
    let mut gui = Gui::new(dir.path());
    assert!(gui.shows("english") && notes(&mut gui));
    gui.pick("Profile", "my-Other");
    assert!(gui.shows("other") && !gui.shows("english"));
}

/// Checks that a hint shows while the pointer still moves over what it is about, and goes with it.
#[test]
fn a_hint_shows_as_the_pointer_comes() {
    let dir = directory();
    let setup = Setup::load(Config::load_dir(dir.path()).unwrap(), None).unwrap();
    let mut gui = Gui::with_steps(OperatingSystem::default(), setup, 1.0 / 60.0);
    let button = gui.harness.get_by_label("Settings").rect();
    let hint = |gui: &Gui| {
        gui.harness
            .query_by_label_contains("Show the settings")
            .is_some()
    };
    for i in 0..4 {
        let at = button.left_center() + vec2(4.0 + 2.0 * i as f32, 0.0);
        gui.harness.hover_at(at);
        gui.harness.step();
    }
    assert!(hint(&gui));
    gui.harness.hover_at(eframe::egui::pos2(500.0, 1000.0));
    gui.harness.run_steps(8);
    assert!(!hint(&gui));
}

#[test]
fn the_speed_of_serial_ports_is_picked_among_the_devices() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_settings();
    gui.click("Devices");
    let speed = |gui: &Gui| {
        gui.worker
            .engine
            .inputs()
            .baud_rate
            .map(|speed| speed.get())
    };
    for (picked, expected) in [("19200", Some(19200)), ("Of the protocol", None)] {
        gui.harness
            .get_by_role_and_label(Role::ComboBox, "Serial port speed (baud)")
            .click();
        gui.run();
        gui.click(picked);
        assert_eq!(speed(&gui), expected);
        let read = Config::load_dir(dir.path()).unwrap();
        let profile = read.profile(read.profile_name(None)).unwrap();
        assert_eq!(profile.baud_rate.map(|speed| speed.get()), expected);
    }
}

#[test]
fn the_title_of_the_dictionaries_tells_the_profile_from_the_sentence() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().switch_profile("quiet");
    gui.click("Dictionaries");
    gui.run();
    // What is not selected has the color of the text.
    let color = gui.harness.ctx.global_style().visuals.text_color();
    let shapes = gui.harness.output().shapes.iter();
    let mut titles = shapes.filter_map(|shape| match &shape.shape {
        eframe::egui::Shape::Text(text) if text.galley.text() == "Dictionaries of quiet" => {
            Some(&text.galley.job)
        }
        _ => None,
    });
    let job = titles.next().unwrap();
    let colored = job.sections.iter().filter(|s| s.format.color != color);
    let colored = colored.map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0]);
    assert_eq!(colored.collect::<Vec<_>>(), ["quiet"]);
}
