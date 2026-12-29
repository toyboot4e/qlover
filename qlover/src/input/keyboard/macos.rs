//! Captures the keyboard with a Quartz event tap.

#![expect(unsafe_code, reason = "the run loop modes are foreign statics")]

use std::{
    process,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes, kCFRunLoopDefaultMode};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventType, CallbackResult, EventField,
};

use super::{CaptureError, KeyFilter, Modes, index_of_char};
use crate::{
    input::{DeviceInfo, DeviceLink, link::EventSender},
    output::macos::ansi_char,
    permission,
};

/// Time between checks for whether the [`DeviceLink`] is gone.
const CHECK_INTERVAL: Duration = Duration::from_millis(200);

/// Modifiers that make a key a shortcut or plain typing.
const MODIFIERS: CGEventFlags = CGEventFlags::CGEventFlagShift
    .union(CGEventFlags::CGEventFlagControl)
    .union(CGEventFlags::CGEventFlagAlternate)
    .union(CGEventFlags::CGEventFlagCommand);

/// Starts the event tap on a thread of its own.
pub(super) fn capture(modes: Arc<Modes>) -> Result<DeviceLink, CaptureError> {
    let (ready, started) = mpsc::channel();
    let link = DeviceLink::spawn(DeviceInfo::keyboard(), move |events| {
        run(events, modes, &ready);
        Ok::<_, CaptureError>(())
    });
    match started.recv() {
        Ok(true) => Ok(link),
        _ => Err(permission::missing_for_keyboard().map_or_else(
            || CaptureError::Refused("macOS created no event tap".to_owned()),
            CaptureError::Denied,
        )),
    }
}

/// Runs the event tap until the [`DeviceLink`] is gone, telling first whether it could start.
fn run(events: &EventSender, modes: Arc<Modes>, ready: &mpsc::Sender<bool>) {
    let disabled = Arc::new(AtomicBool::new(false));
    let callback = {
        let events = events.clone();
        let disabled = Arc::clone(&disabled);
        let filter = Mutex::new(KeyFilter::default());
        move |event_type, event: &CGEvent| {
            if matches!(
                event_type,
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
            ) {
                disabled.store(true, Ordering::Relaxed);
                CFRunLoop::get_current().stop();
                return CallbackResult::Keep;
            }
            let mut filter = filter.lock().expect("the tap runs on one thread");
            handle(event_type, event, &mut filter, &modes, &events)
        }
    };
    let tap = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![CGEventType::KeyDown, CGEventType::KeyUp],
        move |_, event_type, event| callback(event_type, event),
    );
    let source = tap
        .as_ref()
        .ok()
        .and_then(|tap| tap.mach_port().create_runloop_source(0).ok());
    let _ = ready.send(source.is_some());
    let (Ok(tap), Some(source)) = (tap, source) else {
        return;
    };
    let run_loop = CFRunLoop::get_current();
    // SAFETY: the constants are statics of Core Foundation.
    let (common, default) = unsafe { (kCFRunLoopCommonModes, kCFRunLoopDefaultMode) };
    run_loop.add_source(&source, common);
    tap.enable();
    while events.is_alive() {
        CFRunLoop::run_in_mode(default, CHECK_INTERVAL, false);
        // macOS turns off a tap that was slow once, such as when the computer sleeps.
        if disabled.swap(false, Ordering::Relaxed) {
            tap.enable();
        }
    }
    run_loop.remove_source(&source, common);
}

/// Decides what becomes of a key event, and sends the steno keys that it changes.
fn handle(
    event_type: CGEventType,
    event: &CGEvent,
    filter: &mut KeyFilter,
    modes: &Modes,
    events: &EventSender,
) -> CallbackResult {
    // Keys that qlover types come through here too.
    let sender = event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID);
    if sender == i64::from(process::id()) {
        return CallbackResult::Keep;
    }
    let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
    let index = u16::try_from(keycode)
        .ok()
        .and_then(ansi_char)
        .and_then(index_of_char);
    let Some(index) = index else {
        return CallbackResult::Keep;
    };
    let press = matches!(event_type, CGEventType::KeyDown);
    let modified = event.get_flags().intersects(MODIFIERS);
    let filtered = filter.key_in(modes, index, press, modified);
    if let Some(event) = filtered.event() {
        events.send(event);
    }
    if filtered.pass {
        CallbackResult::Keep
    } else {
        CallbackResult::Drop
    }
}
