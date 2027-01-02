//! Icon in the menu bar of macOS or the system tray of Windows.

mod icon;

use std::sync::{Arc, mpsc};

use eframe::egui;
use tray_icon::{
    Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

use crate::{app::TrayAction, i18n::fl};
use icon::tooltip;

/// Icon with its menu.
pub(crate) struct Tray {
    /// Icon, which goes away once dropped.
    icon: TrayIcon,
    /// Item that shows the window.
    show: MenuItem,
    /// Item that tells whether the engine types.
    typing: CheckMenuItem,
    /// Item that connects to the devices again.
    reconnect: MenuItem,
    /// Item that ends the application.
    quit: MenuItem,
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
        let show = MenuItem::new(fl!("tray-show"), true, None);
        let typing = CheckMenuItem::new(fl!("tray-steno"), true, true, None);
        let reconnect = MenuItem::new(fl!("tray-reconnect"), true, None);
        let quit = MenuItem::new(fl!("tray-quit"), true, None);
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
                // This fails only once the application ends.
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
            show,
            typing,
            reconnect,
            quit,
            shows_typing: true,
            actions,
        })
    }

    /// Returns whether the icon can show the window again once it is hidden.
    #[expect(clippy::unused_self, reason = "the icon of Linux may go away")]
    pub(crate) fn shows_window(&self) -> bool {
        true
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

    /// Shows the text again, which may be in another language now.
    pub(crate) fn translate(&self) {
        self.show.set_text(fl!("tray-show"));
        self.typing.set_text(fl!("tray-steno"));
        self.reconnect.set_text(fl!("tray-reconnect"));
        self.quit.set_text(fl!("tray-quit"));
        if let Err(e) = self.icon.set_tooltip(Some(tooltip(self.shows_typing))) {
            log::error!("the tooltip of the tray icon does not change: {e}");
        }
    }
}

/// Draws the icon, faint if the engine does not type.
fn draw_icon(typing: bool) -> anyhow::Result<Icon> {
    // macOS colors a template icon as its menu bar, and Windows leaves it as it is.
    let color = if cfg!(target_os = "macos") {
        [0, 0, 0]
    } else {
        icon::GREEN
    };
    let pixels = icon::pixels(color, typing);
    Ok(Icon::from_rgba(pixels.collect(), icon::SIZE, icon::SIZE)?)
}
