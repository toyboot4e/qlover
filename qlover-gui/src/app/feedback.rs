//! Feedback that the user writes and sends from the settings.

#[cfg(test)]
mod test;

use std::{
    io,
    path::Path,
    sync::{Arc, mpsc},
    thread,
};

use eframe::egui;
use qlover::{cli::Args, state::AppState};
use serde_json::json;

use super::App;
use crate::i18n::fl;

/// Longest name in characters, which the server takes in any script.
pub(crate) const MAX_NAME: usize = 100;

/// Longest email address, as the server has it.
pub(crate) const MAX_EMAIL: usize = 254;

/// Longest body in bytes that the server takes.
pub(crate) const MAX_BODY: usize = 24 * 1024;

/// Sends a body of JSON to the server. It may take seconds.
pub type SendFeedback = Arc<dyn Fn(&str) -> Result<(), SendError> + Send + Sync>;

/// Returns what `qlover doctor` prints for a profile of a configuration file. It may take seconds.
pub type Diagnose = Arc<dyn Fn(&Path, &str) -> io::Result<String> + Send + Sync>;

/// Why feedback did not arrive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    /// This computer sent too much within a minute.
    TooMany,
    /// The server takes no more today.
    Full,
    /// Anything else, with the reason.
    Failed(String),
}

/// What the page for feedback needs.
#[derive(Clone)]
pub struct Feedback {
    /// Sends feedback.
    pub send: SendFeedback,
    /// Describes the computer and the configuration.
    pub diagnose: Diagnose,
}

/// What feedback is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FeedbackKind {
    /// Something does not work.
    Bug,
    /// Something is missing.
    Idea,
}

impl FeedbackKind {
    /// All kinds in order.
    pub(crate) const ALL: [Self; 2] = [Self::Bug, Self::Idea];

    /// Returns the name of the kind in the body.
    fn name(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Idea => "idea",
        }
    }
}

/// What is known of the computer for a bug report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Diagnostics {
    /// Nobody asked for them yet.
    Unread,
    /// A thread reads them.
    Reading,
    /// Text, which the user may change.
    Read(String),
    /// They cannot be read, with the reason.
    Failed(String),
}

/// How far sending is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sending {
    /// The user has not asked for it.
    Draft,
    /// A thread sends it.
    Running,
    /// It arrived.
    Sent,
    /// It did not arrive.
    Failed(SendError),
}

/// What a thread tells.
enum Event {
    /// The diagnostics, or why there are none.
    Diagnosed(io::Result<String>),
    /// Sending ended.
    Sent(Result<(), SendError>),
}

/// Feedback that the user writes.
pub(crate) struct FeedbackForm {
    /// What sends it and describes the computer.
    feedback: Feedback,
    /// Sends the events of the threads.
    sender: mpsc::Sender<Event>,
    /// Receives them.
    events: mpsc::Receiver<Event>,
    /// What it is about.
    pub kind: FeedbackKind,
    /// How the user wants to be called.
    pub name: String,
    /// What the user has to say.
    pub message: String,
    /// Address for a reply, which may be empty.
    pub email: String,
    /// Whether the user wants the diagnostics in it, or `None` for what fits the kind.
    attaches: Option<bool>,
    /// The diagnostics.
    pub diagnostics: Diagnostics,
    /// How far sending is.
    pub sending: Sending,
    /// Whether its result still has to scroll into view.
    pub reveals_result: bool,
}

impl FeedbackForm {
    /// Creates an empty form.
    pub(crate) fn new(feedback: Feedback) -> Self {
        let (sender, events) = mpsc::channel();
        Self {
            feedback,
            sender,
            events,
            kind: FeedbackKind::Bug,
            name: String::new(),
            message: String::new(),
            email: String::new(),
            attaches: None,
            diagnostics: Diagnostics::Unread,
            sending: Sending::Draft,
            reveals_result: false,
        }
    }

    /// Returns whether the diagnostics are sent too, which a bug report needs.
    pub(crate) fn attaches(&self) -> bool {
        self.attaches.unwrap_or(self.kind == FeedbackKind::Bug)
    }

    /// Sends the diagnostics too or not, whatever the kind.
    pub(crate) fn attach(&mut self, attaches: bool) {
        self.attaches = Some(attaches);
    }

    /// Returns the JSON to send.
    pub(crate) fn body(&self) -> String {
        let doctor = match &self.diagnostics {
            Diagnostics::Read(text) if self.attaches() => Some(text),
            _ => None,
        };
        json!({
            "kind": self.kind.name(),
            "name": self.name.trim(),
            "message": self.message.trim(),
            "email": self.email.trim(),
            "version": Args::VERSION,
            "doctor": doctor,
        })
        .to_string()
    }

    /// Returns why the feedback cannot be sent now, if so.
    pub(crate) fn obstacle(&self) -> Option<String> {
        if self.sending == Sending::Running {
            return Some(fl!("feedback-sending"));
        }
        if self.name.trim().is_empty() {
            return Some(fl!("feedback-name-first"));
        }
        if self.message.trim().is_empty() {
            return Some(fl!("feedback-message-first"));
        }
        if self.attaches() && matches!(self.diagnostics, Diagnostics::Unread | Diagnostics::Reading)
        {
            return Some(fl!("feedback-diagnostics-reading"));
        }
        let over = self.body().len().saturating_sub(MAX_BODY);
        (over > 0).then(|| fl!("feedback-too-long", bytes = over))
    }

    /// Runs something on a thread, whose event wakes the window.
    fn spawn(&self, ctx: &egui::Context, run: impl FnOnce() -> Event + Send + 'static) {
        let (sender, ctx) = (self.sender.clone(), ctx.clone());
        thread::spawn(move || {
            // The window may be closed by now.
            let _ = sender.send(run());
            ctx.request_repaint();
        });
    }

    /// Reads the diagnostics for a profile of a configuration file, if they are to be sent and
    /// nobody did yet.
    pub(crate) fn diagnose(&mut self, config: &Path, profile: &str, ctx: &egui::Context) {
        if !self.attaches() || self.diagnostics != Diagnostics::Unread {
            return;
        }
        self.diagnostics = Diagnostics::Reading;
        let (config, profile) = (config.to_owned(), profile.to_owned());
        let diagnose = self.feedback.diagnose.clone();
        self.spawn(ctx, move || Event::Diagnosed(diagnose(&config, &profile)));
    }

    /// Takes in the result of sending.
    fn sent(&mut self, result: Result<(), SendError>) {
        self.reveals_result = true;
        match result {
            Ok(()) => {
                self.sending = Sending::Sent;
                self.message.clear();
                self.attaches = None;
                // The computer may be another until the next time.
                self.diagnostics = Diagnostics::Unread;
            }
            Err(e) => {
                log::warn!("feedback not sent: {e:?}");
                self.sending = Sending::Failed(e);
            }
        }
    }
}

impl App {
    /// Sends the feedback if nothing is in the way, and remembers the name for the next one.
    pub(crate) fn send_feedback(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.feedback else {
            return;
        };
        if form.obstacle().is_some() {
            return;
        }
        form.sending = Sending::Running;
        let (send, body) = (form.feedback.send.clone(), form.body());
        form.spawn(ctx, move || Event::Sent(send(&body)));
        let name = form.name.trim().to_owned();
        let save = |state: &mut AppState| state.set_feedback_name(&name);
        if let Some(Err(e)) = self.state.as_mut().map(save) {
            self.fail(&fl!("log-state-not-saved"), e);
        }
    }

    /// Takes in what the threads of the feedback tell.
    pub(super) fn follow_feedback(&mut self) {
        let Some(form) = &mut self.feedback else {
            return;
        };
        while let Ok(event) = form.events.try_recv() {
            match event {
                Event::Diagnosed(Ok(text)) => form.diagnostics = Diagnostics::Read(text),
                Event::Diagnosed(Err(e)) => form.diagnostics = Diagnostics::Failed(e.to_string()),
                Event::Sent(result) => form.sent(result),
            }
        }
    }
}
