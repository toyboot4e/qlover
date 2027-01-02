//! The GUI frontend of qlover.

mod app;
#[cfg(windows)]
mod console;
#[cfg(target_os = "linux")]
mod desktop_entry;
mod i18n;
#[cfg(target_os = "macos")]
mod macos;
mod startup;
mod theme;
#[cfg_attr(target_os = "linux", path = "tray/linux.rs")]
#[cfg_attr(
    not(any(target_os = "macos", windows, target_os = "linux")),
    path = "tray/none.rs"
)]
mod tray;
mod type_ahead;
mod view;
mod worker;

use std::{
    env, io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui::{self, os::OperatingSystem};
use egui_system_font_provider::SystemFontProvider;
use qlover::{
    cli::Args,
    config::{Config, Setup, app::Language, portable},
    remote::{self, Remote},
    session::Session,
    state::AppState,
};
#[cfg(all(feature = "dynamic", debug_assertions, not(windows)))]
use qlover_gui_dylib as _;

pub use crate::app::{
    feedback::{Diagnose, Feedback, SendError, SendFeedback},
    update::{FindRelease, InstallRelease, Release},
};
use crate::{
    app::{App, feedback::FeedbackForm, update::Updates},
    startup::Startup,
    tray::Tray,
};

/// Icon of the application, as a PNG.
///
/// macOS expects a rounded square with a margin, and puts other shapes of bundles on a gray one.
const ICON: &[u8] = if cfg!(target_os = "macos") {
    include_bytes!("../icons/app-macos.png")
} else {
    include_bytes!("../icons/app.png")
};

/// Name of the listener that a second GUI of the same configuration directory finds.
const LISTENER: &str = "qlover-gui";

/// Environment variable that makes the window of debug builds look as on another system.
const FAKE_OS: &str = "QLOVER_FAKE_OS";

/// Environment variable of a GUI that starts while the one that it takes the place of ends.
pub const RESTARTED: &str = "QLOVER_RESTARTED";

/// Time that such a GUI waits for the other one to end.
const RESTART_TIME: Duration = Duration::from_secs(10);

/// What replaces the program with a new version.
pub struct Updater {
    /// Looks for a new version.
    pub find: FindRelease,
    /// Starts the new version, with [`RESTARTED`] set, as this one ends.
    pub restart: Box<dyn Fn() -> io::Result<()>>,
}

/// The [`App`] with its tray icon.
struct Frontend {
    /// State of the GUI.
    app: App,
    /// Tray icon, if the platform has one.
    tray: Option<Tray>,
    /// Language that the fonts and the tray icon are for.
    language: Language,
    /// Whether the Dock was last told that the window is hidden.
    #[cfg(target_os = "macos")]
    hidden: bool,
    /// Whether the window was last in full screen.
    #[cfg(target_os = "macos")]
    fullscreen: bool,
}

impl eframe::App for Frontend {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        for action in self.tray.iter().flat_map(Tray::actions) {
            self.app.tray_action(action, ctx);
        }
        self.app.receive(ctx);
        if let Some(tray) = &mut self.tray {
            tray.show_output(self.app.output_enabled);
            self.app.tray_shows_window(tray.shows_window(), ctx);
        }
        let language = self.app.session.config().app().language;
        if self.language != language {
            self.language = language;
            use_fonts(ctx, language);
            if let Some(tray) = &self.tray {
                tray.translate();
            }
        }
        #[cfg(target_os = "macos")]
        if self.hidden != self.app.hidden {
            self.hidden = self.app.hidden;
            macos::show_in_dock(!self.hidden);
        }
        #[cfg(target_os = "macos")]
        {
            let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            if self.fullscreen != fullscreen {
                self.fullscreen = fullscreen;
                macos::show_toolbar(!fullscreen);
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        view::draw(&mut self.app, ui);
    }
}

/// Finds the characters that egui has no font for in the fonts that the system has for a
/// [`Language`], as Chinese and Japanese share characters that they draw differently.
fn use_fonts(ctx: &egui::Context, language: Language) {
    let fonts = SystemFontProvider::new();
    let fonts = match language {
        // The system tells which of them the user reads.
        Language::English => fonts,
        Language::Japanese => fonts.with_locale(Some(language.name())),
    };
    ctx.set_font_providers(vec![Arc::new(fonts)]);
}

/// Listens for another GUI that starts with the same configuration directory.
///
/// Returns `None` if one runs already, whose window then shows instead. One that is to end is
/// waited for until an [`Instant`].
fn listen_or_show(dir: &Path, wait: Instant) -> io::Result<Option<Remote>> {
    let is_taken = |remote: &io::Result<Remote>| {
        let error = remote.as_ref().err();
        error.is_some_and(|e| e.kind() == io::ErrorKind::AddrInUse)
    };
    let mut remote = Remote::listen_as(dir, LISTENER);
    while is_taken(&remote) && Instant::now() < wait {
        thread::sleep(Duration::from_millis(50));
        remote = Remote::listen_as(dir, LISTENER);
    }
    match remote {
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            remote::send_to(dir, LISTENER, "focus")?;
            Ok(None)
        }
        result => result.map(Some),
    }
}

/// Returns the system that the window is to look as on, which is the actual one in release builds.
fn look() -> anyhow::Result<OperatingSystem> {
    match env::var(FAKE_OS).as_deref() {
        Ok(name) if cfg!(debug_assertions) => Ok(match name {
            "macos" => OperatingSystem::Mac,
            "windows" => OperatingSystem::Windows,
            "linux" => OperatingSystem::Nix,
            _ => anyhow::bail!("{FAKE_OS} is {name:?}, not macos, windows or linux"),
        }),
        _ => Ok(OperatingSystem::default()),
    }
}

/// Shows the window with the configuration that [`Args`] pick until the user quits.
///
/// If a GUI with the same configuration directory runs already, its window shows instead. The
/// [`Updater`] is for programs that no package manager updates. Without [`Feedback`], the settings
/// have no page for it.
///
/// # Errors
///
/// Returns an error if the configuration cannot be read or the window cannot open.
pub fn run(
    args: &Args,
    updater: Option<Updater>,
    feedback: Option<Feedback>,
) -> anyhow::Result<()> {
    #[cfg(windows)]
    console::close_own();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let os = look()?;
    let config = args.start_config()?;
    let mut wait = Instant::now();
    if env::var_os(RESTARTED).is_some() {
        wait += RESTART_TIME;
    }
    let other_guis = match listen_or_show(config.dir(), wait) {
        Ok(None) => {
            log::info!("Qlover runs already, and shows its window");
            return Ok(());
        }
        Ok(remote) => remote,
        Err(e) => {
            log::warn!("another Qlover may start next to this one: {e}");
            None
        }
    };
    let (setup, problems) = Setup::start(config, args.profile.as_deref())?;
    #[cfg(target_os = "macos")]
    let starts_hidden = {
        let app = setup.config.app();
        app.start_minimized && app.keep_running && problems.is_empty()
    };

    #[cfg(target_os = "macos")]
    macos::stay_awake();
    let viewport = egui::ViewportBuilder::default()
        .with_title("Qlover")
        .with_icon(eframe::icon_data::from_png_bytes(ICON)?)
        .with_inner_size([640.0, 800.0])
        .with_min_inner_size(view::MIN_WINDOW);
    // The bar of the window takes the place of the title bar.
    let viewport = if os == OperatingSystem::Mac {
        viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
    } else {
        viewport
    };
    #[cfg(target_os = "linux")]
    if tray::is_wayland()
        && portable::dir().is_none()
        && let Err(e) = desktop_entry::add_for_user()
    {
        log::warn!("taskbars may show no icon for the window: {e}");
    }
    let startup = Startup::of_user(args);
    let restarts = Arc::new(AtomicBool::new(false));
    let updates = updater
        .as_ref()
        .map(|updater| Updates::new(updater.find.clone(), restarts.clone()));
    let options = eframe::NativeOptions {
        viewport,
        // `use_fonts` does this by the language of the window.
        system_font_fallback: false,
        #[cfg(target_os = "macos")]
        event_loop_builder: starts_hidden.then(macos::start_in_menu_bar),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "qlover",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_os(os);
            theme::apply(&cc.egui_ctx);
            #[cfg(target_os = "macos")]
            if os == OperatingSystem::Mac {
                macos::make_room_for_bar();
            }
            let language = setup.config.app().language;
            i18n::show(language);
            use_fonts(&cc.egui_ctx, language);
            let (session, start) = Session::new(setup);
            let commands = Remote::listen_or_log(session.config().dir());
            let remotes = commands.into_iter().chain(other_guis).collect();
            let (events, controls) = worker::spawn(cc.egui_ctx.clone(), start, remotes);
            let tray = Tray::new(&cc.egui_ctx);
            let mut app = App::new(session, events, controls);
            app.set_startup(startup);
            app.updates = updates;
            app.feedback = feedback.map(FeedbackForm::new);
            app.has_tray = tray.as_ref().is_some_and(Tray::shows_window);
            app.greet();
            if let Some(path) = Config::default_state_path() {
                app.restore(AppState::load(&path));
            }
            if app.shows_welcome() {
                app.portable = portable::choice(app.session.config());
            }
            app.report(problems);
            Ok(Box::new(Frontend {
                app,
                tray,
                language,
                #[cfg(target_os = "macos")]
                hidden: false,
                #[cfg(target_os = "macos")]
                fullscreen: false,
            }))
        }),
    )?;
    if let Some(updater) = updater.filter(|_| restarts.load(Ordering::Relaxed)) {
        (updater.restart)()?;
    }
    Ok(())
}
