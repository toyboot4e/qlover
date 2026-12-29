//! Icon in the menu bar of macOS or the system tray of Windows.

use std::sync::{Arc, mpsc};

use eframe::egui;
use tray_icon::{
    Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

use crate::app::TrayAction;

/// Width and height of the icon in pixels.
const SIZE: u32 = 36;

/// Icon with its menu.
pub(crate) struct Tray {
    /// Icon, which goes away once dropped.
    icon: TrayIcon,
    /// Item that tells whether the engine types.
    typing: CheckMenuItem,
    /// Whether the icon shows that the engine types.
    shows_typing: bool,
    /// Receives what the user picks.
    actions: mpsc::Receiver<TrayAction>,
}

impl Tray {
    /// Adds the icon, or logs why it cannot.
    ///
    /// Only the main thread may call this, once the event loop runs.
    pub(crate) fn new(ctx: &egui::Context) -> Option<Self> {
        Self::build(ctx)
            .inspect_err(|e| log::error!("no tray icon: {e}"))
            .ok()
    }

    /// Adds the icon.
    fn build(ctx: &egui::Context) -> anyhow::Result<Self> {
        let show = MenuItem::new("Show qlover", true, None);
        let typing = CheckMenuItem::new("Enable steno", true, true, None);
        let reconnect = MenuItem::new("Reconnect", true, None);
        let quit = MenuItem::new("Quit qlover", true, None);
        let menu = Menu::with_items(&[
            &show,
            &typing,
            &reconnect,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let items = [
            (show.id().clone(), TrayAction::Show),
            (typing.id().clone(), TrayAction::ToggleOutput),
            (reconnect.id().clone(), TrayAction::Reconnect),
            (quit.id().clone(), TrayAction::Quit),
        ];

        let (tx, actions) = mpsc::channel();
        let send = {
            let ctx = ctx.clone();
            move |action| {
                // Fails only once the application ends.
                let _ = tx.send(action);
                ctx.request_repaint();
            }
        };
        let send_click = send.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some((_, action)) = items.iter().find(|(id, _)| *id == event.id) {
                send(*action);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                send_click(TrayAction::Show);
            }
        }));

        let icon = draw_icon(true)?;
        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            // Windows shows the menu on a right click, and the window on a double click.
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .with_tooltip(tooltip(true));
        #[cfg(target_os = "macos")]
        let builder = builder.with_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(icon);
        Ok(Self {
            icon: builder.build()?,
            typing,
            shows_typing: true,
            actions,
        })
    }

    /// Returns what the user picked since the last call.
    pub(crate) fn actions(&self) -> Vec<TrayAction> {
        self.actions.try_iter().collect()
    }

    /// Shows whether the engine types.
    pub(crate) fn show_output(&mut self, enabled: bool) {
        // A click on the item checks it before the engine follows.
        if self.typing.is_checked() != enabled {
            self.typing.set_checked(enabled);
        }
        if self.shows_typing == enabled {
            return;
        }
        self.shows_typing = enabled;
        let changed = draw_icon(enabled).and_then(|icon| {
            #[cfg(target_os = "macos")]
            self.icon.set_icon_templated(Some(icon))?;
            #[cfg(not(target_os = "macos"))]
            self.icon.set_icon(Some(icon))?;
            self.icon.set_tooltip(Some(tooltip(enabled)))?;
            Ok(())
        });
        if let Err(e) = changed {
            log::error!("the tray icon does not change: {e}");
        }
    }
}

/// Returns the text that shows over the icon.
fn tooltip(typing: bool) -> &'static str {
    if typing {
        "qlover: typing"
    } else {
        "qlover: steno disabled"
    }
}

/// Draws the letter Q, faint if the engine does not type.
fn draw_icon(typing: bool) -> anyhow::Result<Icon> {
    // macOS colors a template icon as its menu bar, and Windows leaves it as it is.
    let color = if cfg!(target_os = "macos") {
        [0, 0, 0]
    } else {
        [0x4c, 0x9a, 0xff]
    };
    let opacity = if typing { 255.0 } else { 100.0 };
    let pixels = (0..SIZE * SIZE).flat_map(|i| {
        let at = |i: u32| f64::from(i) + 0.5 - f64::from(SIZE) / 2.0;
        let (x, y) = (at(i % SIZE), at(i / SIZE));
        let ring = (x.hypot(y) - 11.5).abs() - 2.5;
        // Nearest point of the tail, a line from (4, 4) to (13, 13).
        let along = f64::midpoint(x, y).clamp(4.0, 13.0);
        let tail = (x - along).hypot(y - along) - 2.5;
        let covered = (0.5 - ring.min(tail)).clamp(0.0, 1.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the product is between 0 and 255"
        )]
        let alpha = (covered * opacity) as u8;
        let [r, g, b] = color;
        [r, g, b, alpha]
    });
    Ok(Icon::from_rgba(pixels.collect(), SIZE, SIZE)?)
}
