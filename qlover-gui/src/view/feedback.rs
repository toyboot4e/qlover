//! Page of the settings that sends feedback.

use eframe::egui::{self, ScrollArea, TextEdit, Ui};

use super::{
    settings::REPOSITORY,
    widgets::{
        ActionButton, check_row, choice_row, draw_error, draw_field_row, draw_group, draw_link,
        from_right, set_label,
    },
};
use crate::{
    app::{
        App,
        feedback::{
            Diagnostics, FeedbackForm, FeedbackKind, MAX_EMAIL, MAX_NAME, SendError, Sending,
        },
    },
    i18n::fl,
};

/// Rows of the message that show without scrolling.
const MESSAGE_ROWS: usize = 6;

/// Height of the diagnostics, which scroll in it.
const DIAGNOSTICS_HEIGHT: f32 = 160.0;

/// Draws the form.
pub(super) fn draw_feedback_page(app: &mut App, ui: &mut Ui) {
    let config = app.session.config().path().to_owned();
    let profile = app.session.profile_name().to_owned();
    let Some(form) = &mut app.feedback else {
        return;
    };
    form.diagnose(&config, &profile, ui.ctx());
    let is_sending = form.sending == Sending::Running;
    ui.add_enabled_ui(!is_sending, |ui| draw_fields(form, ui));
    draw_group(ui, &fl!("feedback-send-title"), "");
    ui.horizontal_wrapped(|ui| {
        ui.weak(fl!("feedback-privacy"));
        draw_link(ui, fl!("feedback-public"), &format!("{REPOSITORY}/issues"));
    });
    let obstacle = form.obstacle();
    let text = if is_sending {
        fl!("feedback-sending")
    } else {
        fl!("feedback-send")
    };
    let failed = matches!(form.sending, Sending::Failed(_));
    let sends = ui
        .horizontal(|ui| {
            from_right(ui, |ui| {
                let send = ActionButton::new(text)
                    .enabled(obstacle.is_none(), obstacle.unwrap_or_default());
                let sends = send.clicked(ui);
                let copy = ActionButton::new(fl!("feedback-copy")).hint(fl!("feedback-copy-hint"));
                if failed && copy.clicked(ui) {
                    ui.ctx().copy_text(form.message.clone());
                }
                sends
            })
        })
        .inner;
    let result = ui.scope(|ui| draw_result(&form.sending, ui)).response;
    if std::mem::take(&mut form.reveals_result) {
        result.scroll_to_me(None);
    }
    if sends {
        app.send_feedback(&ui.ctx().clone());
    }
}

/// Draws what the user fills in.
fn draw_fields(form: &mut FeedbackForm, ui: &mut Ui) {
    draw_group(ui, &fl!("feedback-kind"), "");
    for kind in FeedbackKind::ALL {
        let label = match kind {
            FeedbackKind::Bug => fl!("feedback-bug"),
            FeedbackKind::Idea => fl!("feedback-idea"),
        };
        if choice_row(ui, form.kind == kind, label, String::new()).clicked() {
            form.kind = kind;
        }
    }

    draw_group(ui, &fl!("feedback-name"), &fl!("feedback-name-note"));
    let edit = TextEdit::singleline(&mut form.name).char_limit(MAX_NAME);
    draw_field_row(ui, &fl!("feedback-name"), edit, |_| false);

    draw_group(ui, &fl!("feedback-message"), "");
    let hint = match form.kind {
        FeedbackKind::Bug => fl!("feedback-bug-hint"),
        FeedbackKind::Idea => fl!("feedback-idea-hint"),
    };
    let edit = TextEdit::multiline(&mut form.message)
        .hint_text(hint)
        .desired_rows(MESSAGE_ROWS)
        .desired_width(f32::INFINITY);
    let message = ui.add(edit);
    set_label(ui, &message, &fl!("feedback-message"));
    if message.changed() && form.sending == Sending::Sent {
        form.sending = Sending::Draft;
    }

    draw_group(ui, &fl!("feedback-email"), &fl!("feedback-email-note"));
    let edit = TextEdit::singleline(&mut form.email).char_limit(MAX_EMAIL);
    draw_field_row(ui, &fl!("feedback-email"), edit, |_| false);

    draw_group(ui, &fl!("feedback-diagnostics"), "");
    let mut attaches = form.attaches();
    if check_row(ui, &mut attaches, &fl!("feedback-attach")).changed() {
        form.attach(attaches);
    }
    if attaches {
        draw_diagnostics(&mut form.diagnostics, ui);
    }
}

/// Draws the diagnostics, in as much space while they are read.
fn draw_diagnostics(diagnostics: &mut Diagnostics, ui: &mut Ui) {
    let mut none = String::new();
    let (text, hint) = match diagnostics {
        Diagnostics::Read(text) => (text, String::new()),
        Diagnostics::Unread | Diagnostics::Reading => {
            (&mut none, fl!("feedback-diagnostics-reading"))
        }
        Diagnostics::Failed(reason) => {
            let reason = reason.as_str();
            (
                &mut none,
                fl!("feedback-diagnostics-failed", reason = reason),
            )
        }
    };
    let is_read = hint.is_empty();
    ScrollArea::vertical()
        .id_salt("diagnostics")
        .max_height(DIAGNOSTICS_HEIGHT)
        .show(ui, |ui| {
            let edit = TextEdit::multiline(text)
                .hint_text(hint)
                .font(egui::TextStyle::Monospace)
                .interactive(is_read)
                .min_size(egui::vec2(0.0, DIAGNOSTICS_HEIGHT))
                .desired_width(f32::INFINITY);
            let field = ui.add(edit);
            set_label(ui, &field, &fl!("feedback-diagnostics"));
        });
}

/// Draws how sending ended, below all else so that nothing moves.
fn draw_result(sending: &Sending, ui: &mut Ui) {
    match sending {
        Sending::Draft | Sending::Running => {}
        Sending::Sent => {
            ui.label(fl!("feedback-sent"));
        }
        Sending::Failed(SendError::TooMany) => draw_error(ui, &fl!("feedback-too-many")),
        Sending::Failed(SendError::Full) => draw_error(ui, &fl!("feedback-full")),
        Sending::Failed(SendError::Failed(reason)) => {
            draw_error(ui, &fl!("feedback-failed", reason = reason.as_str()));
        }
    }
}
