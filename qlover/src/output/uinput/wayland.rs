//! Keymaps that a Wayland compositor tells to its clients.

use std::{env, fs::File, os::fd::OwnedFd, os::unix::fs::FileExt, sync::mpsc, thread};

use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::{wl_keyboard, wl_registry, wl_seat},
};

/// Keymaps of the keyboard in use, which the compositor tells again as they change.
pub(super) struct Keymaps(mpsc::Receiver<String>);

impl Keymaps {
    /// Starts to read the keymaps of the session on a thread, or returns `None` without a
    /// compositor.
    pub(super) fn watch() -> Option<Self> {
        // The socket of this variable is for one connection, which the window needs.
        if env::var_os("WAYLAND_SOCKET").is_some() {
            return None;
        }
        let connection = Connection::connect_to_env().ok()?;
        let mut events = connection.new_event_queue();
        connection.display().get_registry(&events.handle(), ());
        let (keymaps, receiver) = mpsc::channel();
        let mut client = Client {
            keymaps,
            seat: None,
            keyboard: None,
        };
        thread::spawn(move || while events.blocking_dispatch(&mut client).is_ok() {});
        Some(Self(receiver))
    }

    /// Returns the last keymap since the last call, if any came.
    pub(super) fn latest(&self) -> Option<String> {
        self.0.try_iter().last()
    }
}

/// Wayland client that has a keyboard but no window, so that it gets keymaps and no keys.
struct Client {
    /// Where the keymaps go.
    keymaps: mpsc::Sender<String>,
    /// First seat, whose keyboard it is.
    seat: Option<wl_seat::WlSeat>,
    /// Keyboard, while the seat has one.
    keyboard: Option<wl_keyboard::WlKeyboard>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        client: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
            && interface == wl_seat::WlSeat::interface().name
            && client.seat.is_none()
        {
            client.seat = Some(registry.bind(name, 1, queue, ()));
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Client {
    fn event(
        client: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        {
            if !capabilities.contains(wl_seat::Capability::Keyboard) {
                client.keyboard = None;
            } else if client.keyboard.is_none() {
                client.keyboard = Some(seat.get_keyboard(queue, ()));
            }
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
    fn event(
        client: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Keymap {
            format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
            fd,
            size,
        } = event
            && let Some(keymap) = read_keymap(fd, size)
        {
            // An error only tells that the backend is gone.
            let _ = client.keymaps.send(keymap);
        }
    }
}

/// Reads the text of a keymap from its file, which ends in a null byte.
fn read_keymap(file: OwnedFd, size: u32) -> Option<String> {
    let mut text = vec![0; usize::try_from(size).ok()?];
    // Other clients can have the same file, and share its cursor.
    File::from(file).read_exact_at(&mut text, 0).ok()?;
    text.truncate(text.iter().position(|&b| b == 0).unwrap_or(text.len()));
    String::from_utf8(text).ok()
}
