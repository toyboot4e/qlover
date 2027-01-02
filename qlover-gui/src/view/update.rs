//! Drawing of new versions of Qlover.

use eframe::egui::{self, Align2, Frame, Id, Ui, vec2};
use qlover::config::app::AppSetting;

use super::{
    BODY_MARGIN,
    widgets::{
        ActionButton, CARD_CORNER, CARD_MARGIN, CARD_OUTLINE, NOTICE_MARGIN, card_title, check_row,
        draw_group, draw_link, palette,
    },
};
use crate::{
    app::{
        App,
        update::{Look, Step, Updates},
    },
    i18n::{fl, names},
};

/// Draws the new version that the user has not put off, over the bottom of the window.
///
/// Missing permissions are at the same place, and come first.
pub(super) fn draw_update(app: &mut App, ctx: &egui::Context) {
    let has_room = app.shown_permissions().is_empty();
    let Some(updates) = app.updates.as_mut().filter(|_| has_room) else {
        return;
    };
    let Some(release) = updates.release.clone().filter(|_| !updates.put_off) else {
        return;
    };
    let width = ctx.content_rect().width() - 2.0 * BODY_MARGIN;
    egui::Area::new(Id::unique("update"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -BODY_MARGIN))
        .show(ctx, |ui| {
            let colors = palette(ui);
            Frame::new()
                .fill(colors.card)
                .stroke((CARD_OUTLINE, colors.accent))
                .corner_radius(CARD_CORNER)
                .inner_margin(NOTICE_MARGIN)
                .show(ui, |ui| {
                    ui.set_width(width - 2.0 * (CARD_MARGIN + CARD_OUTLINE));
                    let title = fl!("update-available", version = release.version.as_str());
                    ui.label(card_title(ui, &title));
                    draw_step(updates, ui);
                    if let Err(reason) = &release.install {
                        ui.label(reason);
                    }
                    ui.horizontal(|ui| {
                        if release.install.is_ok() {
                            draw_install_button(updates, ui);
                        }
                        let later = ActionButton::new(fl!("update-later"))
                            .hint(fl!("update-later-hint"))
                            .enabled(!updates.is_installing(), fl!("update-busy"));
                        if later.clicked(ui) {
                            updates.put_off = true;
                        }
                        draw_link(ui, fl!("update-news"), &release.page);
                    });
                });
        });
}

/// Draws how far the installation of the new version is.
fn draw_step(updates: &Updates, ui: &mut Ui) {
    match &updates.step {
        Step::Offered => {
            let version = env!("CARGO_PKG_VERSION");
            ui.weak(fl!("update-current-version", version = version));
        }
        Step::Installing(part) => {
            ui.label(fl!("update-downloading", percent = (part * 100.0).round()));
        }
        Step::Failed(reason) => {
            let text = fl!("update-failed", reason = reason.as_str());
            ui.colored_label(palette(ui).bad, text);
        }
    }
}

/// Draws the button that installs the new version.
fn draw_install_button(updates: &mut Updates, ui: &mut Ui) {
    let text = match updates.step {
        Step::Offered => fl!("update-install"),
        Step::Installing(_) => fl!("update-installing"),
        Step::Failed(_) => fl!("update-retry"),
    };
    let install = ActionButton::new(text)
        .hint(fl!("update-install-hint"))
        .enabled(!updates.is_installing(), fl!("update-busy"));
    if install.clicked(ui) {
        updates.install(&ui.ctx().clone());
    }
}

/// Draws the settings of new versions, if the program can replace itself.
pub(super) fn draw_update_settings(app: &mut App, ui: &mut Ui) {
    if app.updates.is_none() {
        return;
    }
    draw_group(ui, &fl!("update-title"), "");
    let mut on = app.session.config().app().check_updates;
    let label = names::app_setting(AppSetting::CheckUpdates(on));
    if check_row(ui, &mut on, &label).changed() {
        app.set_app(AppSetting::CheckUpdates(on));
    }
    let Some(updates) = &mut app.updates else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        if let Some(release) = updates.release.clone() {
            if release.install.is_ok() {
                draw_install_button(updates, ui);
            }
            ui.label(fl!("update-available", version = release.version.as_str()));
            if let Err(reason) = &release.install {
                ui.weak(reason);
            }
            if updates.step != Step::Offered {
                draw_step(updates, ui);
            }
            draw_link(ui, fl!("update-news"), &release.page);
            return;
        }
        let is_running = updates.look == Look::Running;
        let look = ActionButton::new(fl!("update-check"))
            .hint(fl!("update-check-hint"))
            .enabled(!is_running, fl!("update-check-busy"));
        if look.clicked(ui) {
            updates.look(&ui.ctx().clone());
        }
        match &updates.look {
            Look::Never => {}
            Look::Running => {
                ui.weak(fl!("update-checking"));
            }
            Look::Done => {
                ui.weak(fl!("update-is-latest"));
            }
            Look::Failed(reason) => {
                let text = fl!("update-check-failed", reason = reason.as_str());
                ui.colored_label(palette(ui).bad, text);
            }
        }
    });
}
