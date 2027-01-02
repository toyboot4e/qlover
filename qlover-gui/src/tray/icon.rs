//! What the icon looks like on every platform.

use std::sync::LazyLock;

use eframe::icon_data::from_png_bytes;

use crate::i18n::fl;

/// Width and height of the icon in pixels.
pub(super) const SIZE: u32 = 36;

/// Color of the icon where the platform does not pick one, as red, green and blue.
pub(super) const GREEN: [u8; 3] = [0x2f, 0xa8, 0x66];

/// Alpha of each pixel of the icon.
static SHAPE: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let icon = from_png_bytes(include_bytes!("../../icons/tray.png")).expect("the icon is a PNG");
    assert_eq!([icon.width, icon.height], [SIZE; 2]);
    icon.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[3])
        .collect()
});

/// Returns the text that shows over the icon.
pub(super) fn tooltip(typing: bool) -> String {
    if typing {
        fl!("tray-typing")
    } else {
        fl!("tray-disabled")
    }
}

/// Returns the bird on its key, faint if the engine does not type, as the red, green, blue and
/// alpha of each pixel.
pub(super) fn pixels([r, g, b]: [u8; 3], typing: bool) -> impl Iterator<Item = u8> {
    let opacity = if typing { 255 } else { 100 };
    SHAPE.iter().flat_map(move |&covered| {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the quotient is at most the opacity"
        )]
        let alpha = (u16::from(covered) * opacity / 255) as u8;
        // Some hosts, such as swaybar, add the color of a pixel even if it is transparent.
        if alpha == 0 { [0; 4] } else { [r, g, b, alpha] }
    })
}
