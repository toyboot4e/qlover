//! Captures the keyboards by grabbing their evdev devices, and passes other keys on through a
//! uinput device.

use std::{
    io,
    os::fd::AsRawFd,
    sync::Arc,
    time::{Duration, Instant},
};

use evdev::{
    AttributeSet, Device, EventSummary, EventType, InputEvent, KeyCode, uinput::VirtualDevice,
};

use super::{CaptureError, KeyFilter, Modes, index_of_scan_code};
use crate::{
    input::{DeviceInfo, DeviceLink, link::EventSender},
    output::uinput::DEVICE_NAME,
    permission::{self, Permission},
};

/// Name of the device that other keys pass through.
const PASS_NAME: &str = "qlover passthrough keyboard";

/// Milliseconds between checks for whether the [`DeviceLink`] is gone.
const CHECK_INTERVAL_MS: i32 = 200;

/// Longest wait for the keys held at the start to be released.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(2);

/// Modifiers that make a key a shortcut or plain typing.
const MODIFIERS: [KeyCode; 8] = [
    KeyCode::KEY_LEFTSHIFT,
    KeyCode::KEY_RIGHTSHIFT,
    KeyCode::KEY_LEFTCTRL,
    KeyCode::KEY_RIGHTCTRL,
    KeyCode::KEY_LEFTALT,
    KeyCode::KEY_RIGHTALT,
    KeyCode::KEY_LEFTMETA,
    KeyCode::KEY_RIGHTMETA,
];

/// Returns whether a device is a keyboard with letters that qlover did not make.
fn is_keyboard(device: &Device) -> bool {
    let has_letters = device.supported_keys().is_some_and(|keys| {
        [KeyCode::KEY_A, KeyCode::KEY_P]
            .iter()
            .all(|&k| keys.contains(k))
    });
    has_letters && !matches!(device.name(), Some(DEVICE_NAME | PASS_NAME))
}

/// Returns whether there is a device that qlover may not read, which [`evdev::enumerate`] skips.
fn has_denied_device() -> bool {
    let entries = std::fs::read_dir("/dev/input").into_iter().flatten();
    entries
        .flatten()
        .filter(|entry| entry.file_name().as_encoded_bytes().starts_with(b"event"))
        .any(|entry| permission::is_denied(entry.path(), true, false))
}

/// Grabs the keyboards and starts to read them on a thread.
pub(super) fn capture(modes: Arc<Modes>) -> Result<DeviceLink, CaptureError> {
    let mut keyboards = evdev::enumerate()
        .map(|(_, device)| device)
        .filter(is_keyboard)
        .collect::<Vec<_>>();
    if keyboards.is_empty() {
        return Err(if has_denied_device() {
            CaptureError::Denied(Permission::InputDevices)
        } else {
            CaptureError::Refused("no keyboard in /dev/input".to_owned())
        });
    }
    let refused = |e: io::Error| CaptureError::Refused(e.to_string());
    let pass = passthrough(&keyboards).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            CaptureError::Denied(Permission::Uinput)
        } else {
            CaptureError::Refused(format!("cannot create a device with /dev/uinput: {e}"))
        }
    })?;
    wait_for_release(&keyboards);
    for keyboard in &mut keyboards {
        keyboard.set_nonblocking(true).map_err(refused)?;
        // Dropping a device ends its grab, if a later one fails.
        keyboard.grab().map_err(refused)?;
    }
    Ok(DeviceLink::spawn(DeviceInfo::keyboard(), move |events| {
        run(keyboards, pass, &modes, events)
    }))
}

/// Creates the device that passes on every key of the keyboards.
fn passthrough(keyboards: &[Device]) -> io::Result<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for keyboard in keyboards {
        for key in keyboard.supported_keys().into_iter().flatten() {
            keys.insert(key);
        }
    }
    VirtualDevice::builder()?
        .name(PASS_NAME)
        .with_keys(&keys)?
        .build()
}

/// Waits until no key is held, as the session would miss the release of a key grabbed while held.
fn wait_for_release(keyboards: &[Device]) {
    let start = Instant::now();
    let held = |k: &Device| {
        k.get_key_state()
            .is_ok_and(|keys| keys.iter().next().is_some())
    };
    while keyboards.iter().any(held) && start.elapsed() < RELEASE_TIMEOUT {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Waits until a keyboard has events or [`CHECK_INTERVAL_MS`] passed.
fn wait(keyboards: &[Device]) -> io::Result<()> {
    let mut fds = keyboards
        .iter()
        .map(|k| libc::pollfd {
            fd: k.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        })
        .collect::<Vec<_>>();
    let len = libc::nfds_t::try_from(fds.len()).expect("few keyboards");
    // SAFETY: the pointer and length describe the descriptors, which stay open.
    if unsafe { libc::poll(fds.as_mut_ptr(), len, CHECK_INTERVAL_MS) } < 0 {
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
    Ok(())
}

/// Reads the keyboards until the [`DeviceLink`] is gone or one of them fails.
fn run(
    mut keyboards: Vec<Device>,
    mut pass: VirtualDevice,
    modes: &Modes,
    events: &EventSender,
) -> io::Result<()> {
    let mut filter = KeyFilter::default();
    let mut modifiers = [false; MODIFIERS.len()];
    while events.is_alive() {
        wait(&keyboards)?;
        for keyboard in &mut keyboards {
            let read = match keyboard.fetch_events() {
                Ok(read) => read.collect::<Vec<_>>(),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                Err(e) => return Err(e),
            };
            for event in read {
                let EventSummary::Key(_, key, value) = event.destructure() else {
                    continue;
                };
                let press = value != 0;
                if let Some(i) = MODIFIERS.iter().position(|&m| m == key) {
                    modifiers[i] = press;
                }
                let passes = match index_of_scan_code(key.code()) {
                    None => true,
                    Some(index) => {
                        let modified = modifiers.contains(&true);
                        let filtered = filter.key_in(modes, index, press, modified);
                        if let Some(event) = filtered.event() {
                            events.send(event);
                        }
                        filtered.pass
                    }
                };
                if passes {
                    pass.emit(&[InputEvent::new(EventType::KEY.0, key.code(), value)])?;
                }
            }
        }
    }
    Ok(())
}
