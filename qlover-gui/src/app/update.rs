//! New versions of Qlover: looking for them, and installing one once the user asks.

#[cfg(test)]
mod test;

use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use qlover::EngineRequest;

use super::{App, Entry};
use crate::i18n::fl;

/// Time from one look for a new version to the next.
const INTERVAL: Duration = Duration::from_hours(24);

/// Time until the next look after one that failed, as without a network.
const RETRY: Duration = Duration::from_hours(1);

/// Looks for a release that is newer than this version. It may take seconds.
pub type FindRelease = Arc<dyn Fn() -> anyhow::Result<Option<Release>> + Send + Sync>;

/// Puts a release in the place of the program, passing on the part that is downloaded, from 0 to 1.
pub type InstallRelease = Arc<dyn Fn(&dyn Fn(f32)) -> anyhow::Result<()> + Send + Sync>;

/// Version that is newer than this one.
#[derive(Clone)]
pub struct Release {
    /// Its version, without a `v`.
    pub version: String,
    /// Web page that tells what is new.
    pub page: String,
    /// Installs it, or why the program cannot, as a package manager has to.
    pub install: Result<InstallRelease, String>,
}

impl fmt::Debug for Release {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Release")
            .field("version", &self.version)
            .field("page", &self.page)
            .finish_non_exhaustive()
    }
}

/// What a thread tells of a new version.
enum Event {
    /// The look for one ended.
    Looked(anyhow::Result<Option<Release>>),
    /// A part of it is downloaded, from 0 to 1.
    Progress(f32),
    /// The installation ended.
    Installed(anyhow::Result<()>),
}

/// How far the installation of a new version is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    /// The user has not asked for it.
    Offered,
    /// It is downloaded and installed, with the part that is done.
    Installing(f32),
    /// It failed, with the reason.
    Failed(String),
}

/// What is known of new versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Look {
    /// Nobody looked yet.
    Never,
    /// A thread is looking.
    Running,
    /// This was the latest one, or the new one is in [`Updates::release`].
    Done,
    /// It failed, with the reason.
    Failed(String),
}

/// New versions, if the program can replace itself.
pub(crate) struct Updates {
    /// Looks for one.
    find: FindRelease,
    /// Tells the caller of the GUI to start the new version after this one ends.
    restart: Arc<AtomicBool>,
    /// Sends the events of the threads.
    sender: mpsc::Sender<Event>,
    /// Receives them.
    events: mpsc::Receiver<Event>,
    /// When to look again, or `None` for at once.
    next: Option<Instant>,
    /// Result of the last look.
    pub look: Look,
    /// Newest version, if it is newer than this one.
    pub release: Option<Release>,
    /// How far its installation is.
    pub step: Step,
    /// Whether the user put it off, which leaves it in the settings.
    pub put_off: bool,
}

impl Updates {
    /// Returns what finds new versions by a function, and sets a flag once one is to start.
    pub(crate) fn new(find: FindRelease, restart: Arc<AtomicBool>) -> Self {
        let (sender, events) = mpsc::channel();
        Self {
            find,
            restart,
            sender,
            events,
            next: None,
            look: Look::Never,
            release: None,
            step: Step::Offered,
            put_off: false,
        }
    }

    /// Returns whether a new version is being installed.
    pub(crate) fn is_installing(&self) -> bool {
        matches!(self.step, Step::Installing(_))
    }

    /// Runs something on a thread that sends events, each of which wakes the window.
    fn spawn(&self, ctx: &egui::Context, run: impl FnOnce(&dyn Fn(Event)) + Send + 'static) {
        let (sender, ctx) = (self.sender.clone(), ctx.clone());
        thread::spawn(move || {
            run(&|event| {
                // The window may be closed by now.
                let _ = sender.send(event);
                ctx.request_repaint();
            });
        });
    }

    /// Looks for a new version, unless that is under way or one is being installed.
    pub(crate) fn look(&mut self, ctx: &egui::Context) {
        if self.look == Look::Running || self.is_installing() {
            return;
        }
        self.look = Look::Running;
        let find = self.find.clone();
        self.spawn(ctx, move |send| send(Event::Looked(find())));
    }

    /// Installs the new version, if there is one.
    pub(crate) fn install(&mut self, ctx: &egui::Context) {
        let Some(release) = self.release.clone().filter(|_| !self.is_installing()) else {
            return;
        };
        let Ok(install) = release.install else {
            return;
        };
        self.step = Step::Installing(0.0);
        self.spawn(ctx, move |send| {
            let installed = install(&|part| send(Event::Progress(part)));
            send(Event::Installed(installed));
        });
    }

    /// Takes in the result of a look, and returns a message if there is a version that the user
    /// does not know of.
    fn looked(&mut self, found: anyhow::Result<Option<Release>>) -> Option<String> {
        let found = match found {
            Ok(found) => found,
            Err(e) => {
                log::warn!("new versions not found: {e:#}");
                self.next = Some(Instant::now() + RETRY);
                self.look = Look::Failed(format!("{e:#}"));
                return None;
            }
        };
        self.next = Some(Instant::now() + INTERVAL);
        self.look = Look::Done;
        // The user may have asked for the one known so far in the meantime.
        if self.is_installing() {
            return None;
        }
        let version = |release: &Option<Release>| release.as_ref().map(|r| r.version.clone());
        let is_known = version(&self.release) == version(&found);
        self.release = found;
        if is_known {
            return None;
        }
        self.step = Step::Offered;
        self.put_off = false;
        let release = self.release.as_ref()?;
        Some(fl!("update-available", version = release.version.as_str()))
    }
}

impl App {
    /// Looks for a new version if it is time to, and takes in what the threads tell.
    pub(super) fn follow_updates(&mut self, ctx: &egui::Context) {
        let Some(updates) = &mut self.updates else {
            return;
        };
        let mut messages = Vec::new();
        let mut restarts = false;
        while let Ok(event) = updates.events.try_recv() {
            match event {
                Event::Looked(found) => {
                    messages.extend(updates.looked(found).map(Entry::Message));
                }
                Event::Progress(part) => updates.step = Step::Installing(part),
                Event::Installed(Ok(())) => {
                    updates.restart.store(true, Ordering::Relaxed);
                    restarts = true;
                }
                Event::Installed(Err(e)) => {
                    updates.step = Step::Failed(format!("{e:#}"));
                    updates.put_off = false;
                    messages.push(Entry::Error(fl!(
                        "log-not-updated",
                        reason = format!("{e:#}")
                    )));
                }
            }
        }
        if self.session.config().app().check_updates && updates.look != Look::Running {
            let wait = updates
                .next
                .map_or(Duration::ZERO, |at| at.duration_since(Instant::now()));
            if wait.is_zero() {
                updates.look(ctx);
            } else {
                ctx.request_repaint_after(wait);
            }
        }
        for message in messages {
            self.push(message);
        }
        if restarts {
            self.request(EngineRequest::Quit, ctx);
        }
    }
}
