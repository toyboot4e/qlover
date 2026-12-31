//! What macOS needs to run an application without a window.

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSToolbar, NSWindowStyleMask,
    NSWindowToolbarStyle,
};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};

/// Shows the application in the Dock and the application switcher, or only in the menu bar.
pub(crate) fn show_in_dock(shown: bool) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let policy = if shown {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    NSApplication::sharedApplication(main_thread).setActivationPolicy(policy);
}

/// Makes room for a bar of 52 points at the top of the window, whose buttons to close, minimize and
/// zoom it then center on that bar.
///
/// macOS places them so for a toolbar, which stays empty and passes clicks on.
pub(crate) fn make_room_for_bar() {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(main_thread).windows() {
        // The tray icon has a window too.
        if window
            .styleMask()
            .contains(NSWindowStyleMask::FullSizeContentView)
        {
            window.setToolbar(Some(&NSToolbar::new(main_thread)));
            window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        }
    }
}

/// Shows or hides the empty toolbar, which would cover the bar in full screen.
pub(crate) fn show_toolbar(shown: bool) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(main_thread).windows() {
        if let Some(toolbar) = window.toolbar() {
            toolbar.setVisible(shown);
        }
    }
}

/// Returns what makes the application start in the menu bar only, leaving the focus where it is.
pub(crate) fn start_in_menu_bar() -> eframe::EventLoopBuilderHook {
    Box::new(|builder| {
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(false);
    })
}

/// Keeps App Nap from slowing down the engine thread while no window shows.
pub(crate) fn stay_awake() {
    let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep
        | NSActivityOptions::LatencyCritical;
    let reason = NSString::from_str("translating strokes");
    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &reason);
    // The activity ends once dropped, and is to last as long as the program.
    std::mem::forget(activity);
}
