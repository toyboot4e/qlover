use std::{path::Path, sync::Mutex};

use egui_kittest::kittest::Queryable;
use proptest::prelude::*;
use qlover::config::app::AppSetting;
use test_strategy::proptest;

use super::{super::test::Gui, *};
use crate::app::{SettingsPage, test::directory};

/// Returns a release whose installation ends with a result.
fn release(version: &str, error: Option<&'static str>) -> Release {
    Release {
        version: version.to_owned(),
        page: "https://example.com".to_owned(),
        install: Ok(Arc::new(move |progress| {
            progress(0.5);
            error.map_or(Ok(()), |e| Err(anyhow::anyhow!(e)))
        })),
    }
}

/// Starts the GUI with the releases that it finds one after the other, which fail as `None`. The
/// flag tells whether the new version is to start.
fn start(dir: &Path, checks: bool, found: Vec<Option<Option<Release>>>) -> (Gui, Arc<AtomicBool>) {
    let mut gui = Gui::new(dir);
    let restarts = Arc::new(AtomicBool::new(false));
    let found = Mutex::new(found.into_iter());
    let find = Arc::new(move || {
        let found = found.lock().unwrap().next();
        found
            .expect("no more looks")
            .ok_or_else(|| anyhow::anyhow!("offline"))
    });
    let app = gui.harness.state_mut();
    app.set_app(AppSetting::CheckUpdates(checks));
    app.updates = Some(Updates::new(find, restarts.clone()));
    wait(&mut gui);
    (gui, restarts)
}

fn updates(gui: &Gui) -> &Updates {
    gui.app().updates.as_ref().unwrap()
}

/// Draws until no thread looks for a version or installs it.
fn wait(gui: &mut Gui) {
    gui.harness.step();
    while updates(gui).look == Look::Running
        || (updates(gui).is_installing() && !updates(gui).restart.load(Ordering::Relaxed))
    {
        thread::sleep(Duration::from_millis(1));
        gui.harness.step();
    }
    gui.run();
}

/// Checks that a new version shows at the start if the setting is on, and otherwise only once the
/// user looks for it.
#[proptest(cases = 8)]
fn a_new_version_shows_once_it_is_looked_for(checks: bool, is_new: bool) {
    let dir = directory();
    let found = is_new.then(|| release("9.0.0", None));
    let (mut gui, _) = start(dir.path(), checks, vec![Some(found)]);
    prop_assert_eq!(gui.shows("Qlover 9.0.0 is available"), checks && is_new);
    if !checks {
        prop_assert_eq!(&updates(&gui).look, &Look::Never);
        gui.open_page(SettingsPage::Application);
        gui.click("Check now");
        wait(&mut gui);
        prop_assert_eq!(gui.shows("Qlover 9.0.0 is available"), is_new);
        prop_assert_eq!(gui.shows("This is the latest version"), !is_new);
    }
}

/// Checks that only the button installs a version, after which the window closes for the new one,
/// or tells why not.
#[proptest(cases = 8)]
fn a_version_is_installed_once_the_user_asks(fails: bool) {
    let dir = directory();
    let found = release("9.0.0", fails.then_some("no space"));
    let (mut gui, restarts) = start(dir.path(), true, vec![Some(Some(found))]);
    prop_assert_eq!(&updates(&gui).step, &Step::Offered);
    gui.click("Update and restart");
    wait(&mut gui);
    prop_assert_eq!(restarts.load(Ordering::Relaxed), !fails);
    prop_assert_eq!(gui.app().quitting, !fails);
    prop_assert_eq!(gui.shows("Not updated: no space"), fails);
    prop_assert_eq!(gui.shows("Try again"), fails);
}

#[test]
fn a_version_that_is_put_off_stays_in_the_settings_until_a_newer_one() {
    let dir = directory();
    let found = ["9.0.0", "9.0.0", "9.1.0"].map(|version| Some(Some(release(version, None))));
    let (mut gui, _) = start(dir.path(), true, found.into());
    gui.click("Later");
    assert!(!gui.shows("is available"));
    gui.open_page(SettingsPage::Application);
    assert!(gui.shows("Qlover 9.0.0 is available"));
    gui.click("Settings");
    for (version, shows) in [("9.0.0", false), ("9.1.0", true)] {
        gui.harness.state_mut().updates.as_mut().unwrap().next = None;
        wait(&mut gui);
        assert_eq!(updates(&gui).release.as_ref().unwrap().version, version);
        assert_eq!(gui.shows("is available"), shows);
    }
}

/// Checks that a program of a package manager tells of a new version and who has to install it,
/// without a button that would.
#[test]
fn a_version_that_something_else_installs_is_only_told() {
    let dir = directory();
    let found = Release {
        install: Err("installed by Nix".to_owned()),
        ..release("9.0.0", None)
    };
    let (mut gui, _) = start(dir.path(), true, vec![Some(Some(found))]);
    for _ in 0..2 {
        assert!(gui.shows("Qlover 9.0.0 is available"));
        assert!(gui.shows("installed by Nix"));
        assert!(!gui.shows("Update and restart"));
        if gui.shows("Later") {
            gui.click("Later");
            gui.open_page(SettingsPage::Application);
        }
    }
}

#[test]
fn a_look_that_fails_is_told_in_the_settings_only() {
    let dir = directory();
    let (mut gui, _) = start(dir.path(), true, vec![None]);
    assert_eq!(gui.app().unread_errors, 0);
    gui.open_page(SettingsPage::Application);
    assert!(gui.shows("Not checked: offline"));
}

#[test]
fn a_program_that_cannot_replace_itself_has_no_settings_for_it() {
    let dir = directory();
    let mut gui = Gui::new(dir.path());
    gui.open_page(SettingsPage::Application);
    assert!(!gui.shows("Updates"));
    assert!(!gui.shows("Look for new versions"));
}

/// Checks that the notice stays in the narrowest window, whatever it tells.
#[test]
fn the_notice_stays_in_the_window() {
    let dir = directory();
    let reason = "Qlover cannot write to its folder /a/very/long/path/that/goes/on/and/on/and/on";
    let found = release("9.0.0-rc.10", Some(reason));
    let (mut gui, _) = start(dir.path(), true, vec![Some(Some(found))]);
    gui.harness.set_size(crate::view::MIN_WINDOW);
    gui.run();
    gui.click("Update and restart");
    wait(&mut gui);
    let window = gui.harness.ctx.content_rect();
    for label in ["Try again", "Later", "What is new"] {
        let area = gui.harness.get_by_label(label).rect();
        assert!(window.contains_rect(area), "{label}: {area:?}");
    }
}
