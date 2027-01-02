use std::{path::Path, sync::Mutex, time::Duration};

use egui_kittest::kittest::Queryable;
use proptest::prelude::*;
use serde_json::Value;
use test_strategy::proptest;

use super::{super::test::Gui, *};
use crate::app::{SettingsPage, test::directory};

/// Bodies that were sent.
type Sent = Arc<Mutex<Vec<Value>>>;

/// Opens the page with the results of sending one after the other, and returns what is sent.
fn start(dir: &Path, results: Vec<Result<(), SendError>>) -> (Gui, Sent) {
    let mut gui = Gui::new(dir);
    let sent = Sent::default();
    let (bodies, results) = (sent.clone(), Mutex::new(results.into_iter()));
    gui.harness.state_mut().feedback = Some(FeedbackForm::new(Feedback {
        send: Arc::new(move |body| {
            let body = serde_json::from_str(body).unwrap();
            bodies.lock().unwrap().push(body);
            results.lock().unwrap().next().expect("sent too often")
        }),
        diagnose: Arc::new(|_, profile| Ok(format!("profile {profile}"))),
    }));
    gui.open_page(SettingsPage::Feedback);
    wait(&mut gui);
    (gui, sent)
}

fn form(gui: &mut Gui) -> &mut FeedbackForm {
    gui.harness.state_mut().feedback.as_mut().unwrap()
}

/// Draws until no thread runs.
fn wait(gui: &mut Gui) {
    gui.harness.step();
    while form(gui).diagnostics == Diagnostics::Reading || form(gui).sending == Sending::Running {
        thread::sleep(Duration::from_millis(1));
        gui.harness.step();
    }
    gui.run();
}

fn fill(gui: &mut Gui, name: &str, message: &str) {
    name.clone_into(&mut form(gui).name);
    message.clone_into(&mut form(gui).message);
    gui.run();
}

/// Clicks the button, which has a heading of the same name above it.
fn send(gui: &mut Gui) {
    let role = egui::accesskit::Role::Button;
    gui.harness.get_by_role_and_label(role, "Send").click();
    wait(gui);
}

#[test]
fn feedback_is_sent_as_it_shows() {
    let dir = directory();
    let (mut gui, sent) = start(dir.path(), vec![Ok(())]);
    fill(&mut gui, " Ada ", "It \"broke\"\n");
    send(&mut gui);
    let expected = json!({
        "kind": "bug", "name": "Ada", "message": "It \"broke\"", "email": "",
        "version": Args::VERSION, "doctor": "profile default",
    });
    assert_eq!(*sent.lock().unwrap(), [expected]);
    assert!(gui.shows("It has arrived"));
    assert_eq!(form(&mut gui).name, " Ada ");
    assert_eq!(form(&mut gui).message, "");
}

/// Checks that nothing is sent without a name and a message.
#[proptest(cases = 8)]
fn a_name_and_a_message_are_needed(#[strategy("[ a]{0,2}")] name: String, has_message: bool) {
    let dir = directory();
    let possible = has_message && name.contains('a');
    let (mut gui, sent) = start(dir.path(), vec![Ok(())]);
    fill(&mut gui, &name, if has_message { "b" } else { " \n" });
    send(&mut gui);
    prop_assert_eq!(sent.lock().unwrap().len(), usize::from(possible));
}

#[test]
fn a_failure_keeps_the_message_and_can_be_tried_again() {
    let dir = directory();
    let errors = [
        (SendError::TooMany, "Try again in a minute"),
        (SendError::Full, "Try again tomorrow"),
        (SendError::Failed("offline".to_owned()), "Not sent: offline"),
    ];
    let results = errors.iter().map(|(e, _)| Err(e.clone()));
    let (mut gui, sent) = start(dir.path(), results.chain([Ok(())]).collect());
    fill(&mut gui, "Ada", "broken");
    assert!(!gui.shows("Copy message"));
    for (_, text) in &errors {
        send(&mut gui);
        assert!(gui.shows(text), "{text}");
        assert!(gui.shows("Copy message"));
        assert_eq!(form(&mut gui).message, "broken");
    }
    send(&mut gui);
    assert!(gui.shows("It has arrived") && !gui.shows("Copy message"));
    assert_eq!(sent.lock().unwrap().len(), 4);
}

/// Checks that the diagnostics go with a bug and not with an idea, unless the user picks.
#[proptest(cases = 8)]
fn diagnostics_are_for_bugs_unless_the_user_picks(is_idea: bool, toggles: bool) {
    let dir = directory();
    let (mut gui, sent) = start(dir.path(), vec![Ok(())]);
    fill(&mut gui, "Ada", "text");
    if is_idea {
        gui.click("An idea");
    }
    if toggles {
        gui.click("Send what Qlover knows of this computer, its devices and your configuration");
    }
    wait(&mut gui);
    send(&mut gui);
    let doctor = sent.lock().unwrap()[0]["doctor"].clone();
    prop_assert_eq!(doctor.is_string(), is_idea == toggles);
}

#[test]
fn diagnostics_that_the_user_removes_are_not_sent() {
    let dir = directory();
    let (mut gui, sent) = start(dir.path(), vec![Ok(())]);
    fill(&mut gui, "Ada", "text");
    form(&mut gui).diagnostics = Diagnostics::Read("changed".to_owned());
    send(&mut gui);
    assert_eq!(sent.lock().unwrap()[0]["doctor"], "changed");
}

#[test]
fn feedback_goes_without_diagnostics_that_cannot_be_read() {
    let dir = directory();
    let (mut gui, sent) = start(dir.path(), vec![Ok(())]);
    fill(&mut gui, "Ada", "text");
    form(&mut gui).diagnostics = Diagnostics::Failed("gone".to_owned());
    send(&mut gui);
    assert!(sent.lock().unwrap()[0]["doctor"].is_null());
}

#[test]
fn feedback_that_the_server_would_refuse_is_not_sent() {
    let dir = directory();
    let (mut gui, sent) = start(dir.path(), vec![Ok(())]);
    fill(&mut gui, "Ada", "x");
    let rest = MAX_BODY - form(&mut gui).body().len();
    // Each of these takes three bytes.
    let longest = "x".repeat(rest % 3 + 1) + &"あ".repeat(rest / 3);
    fill(&mut gui, "Ada", &(longest.clone() + "x"));
    assert!(form(&mut gui).obstacle().unwrap().contains("1 byte"));
    send(&mut gui);
    assert!(sent.lock().unwrap().is_empty());
    fill(&mut gui, "Ada", &longest);
    send(&mut gui);
    assert_eq!(sent.lock().unwrap().len(), 1);
}

#[test]
fn the_name_is_remembered() {
    let dir = directory();
    let (mut gui, _) = start(dir.path(), vec![Ok(())]);
    let path = dir.path().join("state.toml");
    gui.harness.state_mut().restore(AppState::load(&path));
    fill(&mut gui, "Ada ", "text");
    send(&mut gui);
    let (mut gui, _) = start(dir.path(), Vec::new());
    gui.harness.state_mut().restore(AppState::load(&path));
    assert_eq!(form(&mut gui).name, "Ada");
}

#[test]
fn the_page_needs_a_server() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.harness.state_mut().feedback = None;
    gui.open_page(SettingsPage::Application);
    assert!(!gui.shows("Feedback"));
}

/// Checks that the user sees how sending ended in a window that does not show the whole page.
#[proptest(cases = 8)]
fn the_result_scrolls_into_view(
    #[strategy(420.0..1000.0f32)] width: f32,
    #[strategy(400.0..900.0f32)] height: f32,
    arrives: bool,
) {
    let dir = directory();
    let result = if arrives {
        Ok(())
    } else {
        Err(SendError::Full)
    };
    let (mut gui, _) = start(dir.path(), vec![result]);
    fill(&mut gui, "Ada", "text");
    gui.harness.set_size(egui::vec2(width, height));
    gui.run();
    let ctx = gui.harness.ctx.clone();
    gui.harness.state_mut().send_feedback(&ctx);
    wait(&mut gui);
    let text = if arrives {
        "It has arrived"
    } else {
        "Not sent"
    };
    let shown = gui.harness.get_by_label_contains(text).rect();
    prop_assert!(shown.bottom() <= height && shown.top() >= 0.0, "{shown:?}");
}
