//! Icon in the system tray of Linux desktops that have a `StatusNotifierItem` host.
//!
//! KDE has one, as have most panels, and GNOME with an extension. The icon shows once a host runs,
//! so qlover may start before the desktop does.
//!
//! winit can neither hide a window on Wayland nor bring it to the front, so the menu has no item
//! for the window there, and closing the window quits.

mod icon;
#[cfg(test)]
#[path = "linux/test.rs"]
mod test;

use std::{
    env,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use eframe::egui;
use ksni::{
    MenuItem,
    blocking::{Handle, TrayMethods},
    menu::{CheckmarkItem, StandardItem},
};

use crate::{app::TrayAction, i18n::fl};

/// Icon with its menu.
pub(crate) struct Tray {
    /// Icon, on a thread of its own.
    handle: Handle<Item>,
    /// Whether the desktop shows the icon.
    shown: Arc<AtomicBool>,
    /// Whether the window can be hidden and shown.
    hides_window: bool,
    /// Whether the icon shows that the engine types.
    shows_typing: bool,
    /// Receives what the user picks.
    actions: mpsc::Receiver<TrayAction>,
}

/// What the desktop asks of the icon.
struct Item {
    /// Whether the icon shows that the engine types.
    typing: bool,
    /// Whether the desktop shows the icon.
    shown: Arc<AtomicBool>,
    /// Whether the window can be hidden and shown.
    hides_window: bool,
    /// Sends what the user picks.
    actions: mpsc::Sender<TrayAction>,
    /// Window to wake up.
    ctx: egui::Context,
}

impl Item {
    /// Passes on what the user picked.
    fn send(&mut self, action: TrayAction) {
        // This fails only once the application ends.
        let _ = self.actions.send(action);
        self.ctx.request_repaint();
    }

    /// Tells the window whether the desktop shows the icon.
    fn set_shown(&self, shown: bool) {
        self.shown.store(shown, Ordering::Relaxed);
        self.ctx.request_repaint();
    }
}

/// Returns whether the window is one of Wayland, as winit tells.
pub(crate) fn is_wayland() -> bool {
    let is_set = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    is_set("WAYLAND_DISPLAY") || is_set("WAYLAND_SOCKET")
}

/// Returns a menu item that does an action.
fn item(label: String, action: TrayAction) -> MenuItem<Item> {
    StandardItem {
        label,
        activate: Box::new(move |tray: &mut Item, _| tray.send(action)),
        ..StandardItem::default()
    }
    .into()
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "qlover".to_owned()
    }

    fn title(&self) -> String {
        // ast-grep-ignore
        "Qlover".to_owned()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: icon::tooltip(self.typing),
            ..ksni::ToolTip::default()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let mut data = icon::pixels(icon::GREEN, self.typing).collect::<Vec<_>>();
        // The host takes the alpha first.
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel.rotate_right(1);
        }
        let size = icon::SIZE.cast_signed();
        vec![ksni::Icon {
            width: size,
            height: size,
            data,
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
        self.send(TrayAction::Show);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let show = self
            .hides_window
            .then(|| item(fl!("tray-show"), TrayAction::Show));
        let typing = CheckmarkItem {
            label: fl!("tray-steno"),
            checked: self.typing,
            activate: Box::new(|tray: &mut Self, _| tray.send(TrayAction::ToggleOutput)),
            ..CheckmarkItem::default()
        };
        show.into_iter()
            .chain([
                typing.into(),
                item(fl!("tray-reconnect"), TrayAction::Reconnect),
                MenuItem::Separator,
                item(fl!("tray-quit"), TrayAction::Quit),
            ])
            .collect()
    }

    fn tray_available(&self) {
        self.set_shown(true);
    }

    fn tray_unavailable(&self, reason: ksni::Error) -> bool {
        log::info!("no tray icon for now: {reason}");
        self.set_shown(false);
        true
    }
}

impl Tray {
    /// Adds the icon, or logs why it cannot.
    pub(crate) fn new(ctx: &egui::Context) -> Option<Self> {
        Self::build(ctx, !is_wayland())
            .inspect_err(|e| log::warn!("no tray icon: {e}"))
            .ok()
    }

    /// Adds the icon, given whether the window can be hidden and shown.
    fn build(ctx: &egui::Context, hides_window: bool) -> Result<Self, ksni::Error> {
        let (tx, actions) = mpsc::channel();
        // `tray_unavailable` tells if it is not.
        let shown = Arc::new(AtomicBool::new(true));
        let item = Item {
            typing: true,
            shown: shown.clone(),
            hides_window,
            actions: tx,
            ctx: ctx.clone(),
        };
        Ok(Self {
            handle: item.assume_sni_available(true).spawn()?,
            shown,
            hides_window,
            shows_typing: true,
            actions,
        })
    }

    /// Returns whether the icon can show the window again once it is hidden.
    pub(crate) fn shows_window(&self) -> bool {
        self.hides_window && self.shown.load(Ordering::Relaxed)
    }

    /// Returns what the user picked since the last call.
    pub(crate) fn actions(&self) -> Vec<TrayAction> {
        self.actions.try_iter().collect()
    }

    /// Shows whether the engine types.
    pub(crate) fn show_output(&mut self, enabled: bool) {
        if self.shows_typing != enabled {
            self.shows_typing = enabled;
            self.handle.update(|item| item.typing = enabled);
        }
    }

    /// Shows the text again, which may be in another language now.
    pub(crate) fn translate(&self) {
        self.handle.update(|_| ());
    }
}
