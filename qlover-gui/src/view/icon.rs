//! Icon of the application as a decoration.

use eframe::{
    egui::{self, Align2, Color32, Id, Rect, TextureHandle, TextureOptions, Ui},
    icon_data::from_png_bytes,
};

use super::widgets::{CARD_MARGIN, palette};

/// Bird of the icon in one color, without its shield.
const MARK: &[u8] = include_bytes!("../../icons/mark.png");

/// Icon in its colors, at twice the size that it is drawn at.
const ABOUT: &[u8] = include_bytes!("../../icons/about.png");

/// Size of the mark next to the shorter side of the window.
const MARK_SIZE: f32 = 0.28;

/// Largest that the mark gets, at which it is still sharp.
const MAX_MARK: f32 = 320.0;

/// Opacity of the mark, which is not to draw attention.
const MARK_OPACITY: f32 = 0.04;

/// Returns the texture of a PNG, which is read once.
fn texture(ui: &Ui, name: &'static str, png: &[u8]) -> TextureHandle {
    let id = Id::unique(("icon", name));
    if let Some(texture) = ui.data(|d| d.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let icon = from_png_bytes(png).expect("the icon is a PNG");
    let size = [icon.width as usize, icon.height as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
    let texture = ui.ctx().load_texture(name, image, TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// Returns the mark as it shows faintly in the bottom right of an area, behind its contents.
pub(super) fn mark(ui: &Ui, area: Rect) -> egui::Shape {
    let window = ui.ctx().content_rect();
    let size = (window.size().min_elem() * MARK_SIZE).min(MAX_MARK);
    let inside = area.shrink(CARD_MARGIN);
    let place = Align2::RIGHT_BOTTOM.anchor_size(inside.right_bottom(), egui::Vec2::splat(size));
    let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    let color = palette(ui).accent.gamma_multiply(MARK_OPACITY);
    egui::Shape::image(texture(ui, "mark", MARK).id(), place, whole, color)
}

/// Draws the icon in its colors.
pub(super) fn draw_icon(ui: &mut Ui) {
    let icon = texture(ui, "about", ABOUT);
    let image = egui::Image::new(&icon).tint(Color32::WHITE);
    ui.add(image.fit_to_exact_size(egui::Vec2::splat(icon.resolution_vec2().x / 2.0)));
}
