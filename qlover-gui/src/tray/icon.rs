//! What the icon looks like on every platform.

/// Width and height of the icon in pixels.
pub(super) const SIZE: u32 = 36;

/// Color of the icon where the platform does not pick one, as red, green and blue.
pub(super) const BLUE: [u8; 3] = [0x4c, 0x9a, 0xff];

/// Returns the text that shows over the icon.
pub(super) fn tooltip(typing: bool) -> &'static str {
    if typing {
        "qlover: typing"
    } else {
        "qlover: steno disabled"
    }
}

/// Draws the letter Q, faint if the engine does not type, as the red, green, blue and alpha of each
/// pixel.
pub(super) fn pixels([r, g, b]: [u8; 3], typing: bool) -> impl Iterator<Item = u8> {
    let opacity = if typing { 255.0 } else { 100.0 };
    (0..SIZE * SIZE).flat_map(move |i| {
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
        [r, g, b, alpha]
    })
}
