//! The terminal frontend of qlover.

mod app;
mod view;

use std::{io, time::Duration};

use anyhow::Context as _;
use qlover::{
    cli::Args,
    config::{Config, Setup},
    hidapi::HidApi,
    remote::Remote,
    state::AppState,
};
use ratatui::{
    DefaultTerminal,
    crossterm::{
        event::{self, DisableMouseCapture, EnableMouseCapture},
        execute,
    },
};

use crate::app::App;

/// Longest wait for terminal input before the engine is polled again.
const FRAME_TIME: Duration = Duration::from_millis(16);

/// Has the terminal report the mouse for as long as it lives, even if qlover panics.
struct MouseCapture;

impl MouseCapture {
    /// Starts to report the mouse.
    fn start() -> io::Result<Self> {
        execute!(io::stdout(), EnableMouseCapture)?;
        Ok(Self)
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        // The terminal is gone if this fails.
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
}

/// Draws and updates until the user quits.
fn run_app(app: &mut App, hid: &mut HidApi, terminal: &mut DefaultTerminal) -> io::Result<()> {
    while !app.quit {
        app.update(hid);
        let mut targets = Vec::new();
        terminal.draw(|frame| targets = view::draw(app, frame))?;
        app.targets = targets;
        // Moves of the mouse change nothing, and come too fast to draw after each.
        let mut wait = FRAME_TIME;
        while event::poll(wait)? && !app.event(&event::read()?) {
            wait = Duration::ZERO;
        }
        app.save_state();
    }
    Ok(())
}

/// Runs in the terminal with the configuration that [`Args`] pick until the user quits.
///
/// # Errors
///
/// Returns an error if the configuration cannot be read, or devices or the terminal cannot be used.
pub fn run(args: &Args) -> anyhow::Result<()> {
    let (setup, problems) = Setup::start(args.start_config()?, args.profile.as_deref())?;
    let mut hid = HidApi::new().context("unable to initialize HID")?;

    let remote = Remote::listen_or_log(setup.config.dir());
    let mut app = App::new(setup);
    app.remote = remote;
    app.greet();
    if let Some(path) = Config::default_state_path() {
        app.restore(AppState::load(&path));
    }
    app.report(problems);
    app.welcome();
    app.check_permission();
    if let Some(permission) = app.permissions.missing() {
        permission.prompt();
    }
    if app.output.is_none() {
        app.start_output();
    }
    ratatui::run(|terminal| {
        let _mouse = MouseCapture::start()?;
        run_app(&mut app, &mut hid, terminal)
    })?;
    Ok(())
}
